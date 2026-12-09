//! The Assistant Tools, bound (ADR-0071): every domain's `assistant.rs` bound to the load of the
//! stores its ports read and erased into one list, [`AssistantTools`], which a bin hands to
//! `lib-mcp` to serve and to `lib-assistant` as the domains with tools.
//!
//! The write tools are bound to [`LedgerPorts`] instead (ADR-0074): `lib-mcp` sends an approved
//! write to its Client's main thread, which runs it there through the toolbox's `write` as one
//! input with one commit, so the merge, the Interactor and the commit see the same rows.
//!
//! The MCP server's handlers run on tokio workers, while the stores the Clients hold are `Rc` and
//! live on the UI thread, so a call never reaches them (ADR-0068). Instead [`AssistantTools`]
//! keeps one read-only pool on the Ledger file its Client has open, on the server's runtime,
//! opened by the first call on that file and replaced when a call names another (#1782). Each
//! call, inside one `spawn_blocking`, loads from that pool, through each adapter's own `load`, only
//! the stores its domain reads (#1776). The tool reads them through the same Stored repositories
//! and reads the Clients' `Stored<Domain>Ports` are built from, each built through its one
//! `from_source` over a [`StoreSource`] (#1796), so an Assistant and a page read a row alike. The
//! handler runs there and only its JSON leaves the thread; the stores drop with it. Loading afresh
//! per call means an Assistant sees every committed write with no cache to invalidate; it never
//! sees one still in the Client writer's open transaction.
//!
//! A write's dry run (ADR-0073) loads the same way, through the pool, only the stores its domain's
//! `Stored<Domain>Ports` hold, built through that bundle's `from_source` over a [`LoadOnce`], so
//! the parts of the bundle share each store as the Client's do (#1783).
//!
//! Each domain's tools live in `assistant/<domain>.rs`, its reads bound to the `from_source` of
//! what they read and its writes to the `from_source` of its ports for a dry run and to its ports
//! on [`LedgerPorts`] for the write, as one [`DomainTools`]. A new domain joins by its file and a
//! line in [`DOMAINS`], the list [`AssistantTools::bound`] walks.

mod accounts;
mod bills;
mod budgets;
mod categories;
mod payees;
mod tags;
mod transactions;

use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lib_assistant::{AssistantPermission, PermissionReader};
use lib_core::Clock;
use lib_toast::Notify;
use lib_viper::assistant::{
    AssistantTool, AssistantToolbox, AssistantWrite, ToolCall, ToolContext, ToolDescriptor,
    ToolFailure, Wording, WriteAnswer,
};
use serde_json::Value;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::{Error, LedgerPorts, LoadOnce, PendingWrites, Result, StoreSource, Writer};

/// Where a call's reads take their stores from: in the toolbox the Ledger file, each store loaded
/// through the shared read-only pool, or in a test the in-memory Sample Ledger's.
type Source = dyn StoreSource<Error = Error>;

/// How a bound read tool runs: its domain's stores taken from a source, then its handler on them
/// in the call's context.
type ReadRun = Arc<dyn Fn(&Source, Value, ToolContext) -> Result<Value> + Send + Sync>;

/// One read tool bound to its domain's loader.
#[derive(Clone)]
struct ReadTool {
    descriptor: ToolDescriptor,
    run: ReadRun,
}

impl fmt::Debug for ReadTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ReadTool").field(&self.descriptor).finish()
    }
}

impl ReadTool {
    fn name(&self) -> &'static str {
        self.descriptor.name
    }

    /// Runs the tool on `arguments` in `context` over the stores its loader takes from `source`.
    fn run(&self, source: &Source, arguments: Value, context: ToolContext) -> Result<Value> {
        (self.run)(source, arguments, context)
    }
}

/// `tools`, each run over the ports `project` reaches in what `load`, the `from_source` of what
/// they read, builds for the call and nothing else.
fn bind_reads<H: 'static, P: ?Sized + 'static>(
    tools: Vec<AssistantTool<P>>,
    project: fn(&H) -> &P,
    load: fn(&Source) -> Result<H>,
) -> Vec<ReadTool> {
    tools
        .into_iter()
        .map(|tool| {
            let tool = tool.bind(project);
            ReadTool {
                descriptor: tool.descriptor().clone(),
                run: Arc::new(move |source, arguments, context| {
                    let reads = load(source)?;
                    Ok(tool.call(&reads, arguments, context)?)
                }),
            }
        })
        .collect()
}

/// How a bound write tool's dry run runs: its domain's ports built over a source, then its
/// handler on them, the load's failure told as the handler's are.
type PreviewRun = Arc<
    dyn Fn(&Source, Value, ToolContext, Wording<'_>) -> Result<Option<String>, ToolFailure>
        + Send
        + Sync,
>;

/// How a bound write tool runs for real: on its domain's ports out of the Open Ledger's
/// [`LedgerPorts`], on the Client's main thread.
type WriteRun = Arc<
    dyn Fn(&LedgerPorts, Value, ToolContext, Wording<'_>, &mut dyn Notify) -> WriteAnswer
        + Send
        + Sync,
>;

/// One write tool bound to its domain's ports: built over a source for a dry run, or taken from
/// [`LedgerPorts`] for the write.
#[derive(Clone)]
struct WriteTool {
    descriptor: ToolDescriptor,
    preview: PreviewRun,
    write: WriteRun,
}

impl fmt::Debug for WriteTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WriteTool").field(&self.descriptor).finish()
    }
}

impl WriteTool {
    fn name(&self) -> &'static str {
        self.descriptor.name
    }
}

/// `tools`, each run over the ports `project` reaches in its domain's: previewed over what `load`,
/// the `from_source` of those ports, builds for the dry run and nothing else, and written over
/// what `held` takes from [`LedgerPorts`].
fn bind_writes<H: 'static, P: ?Sized + 'static>(
    tools: Vec<AssistantWrite<P>>,
    project: fn(&H) -> &P,
    load: fn(&Source) -> Result<H>,
    held: fn(&LedgerPorts) -> H,
) -> Vec<WriteTool> {
    tools
        .into_iter()
        .map(|tool| {
            let tool = Arc::new(tool.bind(project));
            let previewed = Arc::clone(&tool);
            WriteTool {
                descriptor: tool.descriptor().clone(),
                preview: Arc::new(move |source, arguments, context, wording| {
                    let name = previewed.descriptor().name;
                    let ports = load(source).map_err(|error| failure(name, error))?;
                    previewed.preview(&ports, arguments, context, wording)
                }),
                write: Arc::new(move |ports, arguments, context, wording, notify| {
                    tool.call(&held(ports), arguments, context, wording, notify)
                }),
            }
        })
        .collect()
}

/// The shared ports' own cell, which a domain's write tools take.
fn shared<T: ?Sized>(ports: &Rc<RefCell<T>>) -> &RefCell<T> {
    ports
}

/// One domain's tools, bound: its reads to the load of the stores they read, its writes to its
/// ports.
struct DomainTools {
    reads: Vec<ReadTool>,
    writes: Vec<WriteTool>,
}

/// Every domain with tools, in the order `tools/list` answers them.
const DOMAINS: [fn() -> DomainTools; 7] = [
    accounts::tools,
    categories::tools,
    payees::tools,
    tags::tools,
    transactions::tools,
    budgets::tools,
    bills::tools,
];

/// Every Assistant Tool: the read tools bound to their domains' loaders, with the Clock a call
/// reads its day from, and the write tools bound to their domains' ports. Cheap to clone, and
/// `Send` and `Sync`, so the server holds it across its workers; only the Client's main thread
/// runs a write.
#[derive(Debug, Clone)]
pub struct AssistantTools {
    tools: Arc<[ReadTool]>,
    writes: Arc<[WriteTool]>,
    /// Every tool's descriptor, each domain's writes after its reads.
    descriptors: Arc<[ToolDescriptor]>,
    clock: Clock,
    pool: Arc<SharedPool>,
}

impl AssistantTools {
    /// Every domain's `assistant.rs`, bound, reading Today from `clock`, the one the Client
    /// already builds (ADR-0069).
    pub fn bound(clock: Clock) -> Self {
        let mut tools = Vec::new();
        let mut writes = Vec::new();
        for domain in DOMAINS {
            let DomainTools {
                reads,
                writes: domain_writes,
            } = domain();
            tools.extend(reads);
            writes.extend(domain_writes);
        }
        let mut descriptors: Vec<ToolDescriptor> =
            tools.iter().map(|tool| tool.descriptor.clone()).collect();
        for write in &writes {
            let after = descriptors
                .iter()
                .rposition(|tool| tool.domain == write.descriptor.domain)
                .map_or(descriptors.len(), |at| at + 1);
            descriptors.insert(after, write.descriptor.clone());
        }
        Self {
            tools: tools.into(),
            writes: writes.into(),
            descriptors: descriptors.into(),
            clock,
            pool: Arc::default(),
        }
    }

    /// What a call hands its handler: the day the Clock reads now, read once for the call.
    fn context(&self) -> ToolContext {
        ToolContext {
            today: self.clock.today(),
        }
    }

    /// The bound read tools themselves, for the tests. The descriptors `tools/list` answers come
    /// from [`AssistantToolbox::tools`].
    #[cfg(test)]
    fn tools(&self) -> &[ReadTool] {
        &self.tools
    }
}

/// The read-only pool the calls on the Open Ledger share (ADR-0068), keyed by the file it reads, so
/// the first call after the Client opens or switches Ledger re-points it with no hook of its own.
#[derive(Debug, Default)]
struct SharedPool(Mutex<Option<(PathBuf, SqlitePool)>>);

/// How long a pooled connection may sit idle before it closes, so a Ledger the Client has closed
/// isn't held open for long, while an Assistant paging through a search reuses one connection.
const POOL_IDLE: Duration = Duration::from_secs(60);

impl SharedPool {
    /// The pool on the file at `ledger`, opened if the pool held is on another file or none is.
    /// Call it on the server's runtime, which owns the pool: it connects only when a call first
    /// reads, so a file that won't open fails that read.
    fn pool(&self, ledger: &Path) -> SqlitePool {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((file, pool)) = held.as_ref()
            && file == ledger
        {
            return pool.clone();
        }
        let pool = SqlitePoolOptions::new()
            .idle_timeout(POOL_IDLE)
            .connect_lazy_with(SqliteConnectOptions::new().filename(ledger).read_only(true));
        if let Some((_, replaced)) = held.replace((ledger.to_path_buf(), pool.clone())) {
            tokio::spawn(async move { replaced.close().await });
        }
        pool
    }

    /// A writer over the pool on the file at `ledger`, for a blocking task to load a call's stores
    /// through as a [`PendingWrites`] that is never committed: a write that strays in fails in
    /// SQLite, the pool being read-only. Call it on the server's runtime.
    fn writer(&self, ledger: &Path) -> Writer {
        Writer::over(self.pool(ledger), tokio::runtime::Handle::current())
    }
}

/// How the transport reaches the tools (ADR-0071): each failure becomes the [`ToolFailure`] the
/// Assistant is told, and a failure the Assistant can't correct is logged here, at `error`.
impl AssistantToolbox for AssistantTools {
    fn tools(&self) -> Arc<[ToolDescriptor]> {
        Arc::clone(&self.descriptors)
    }

    /// Runs the tool `name` on an Assistant's `arguments` against the Ledger file at `ledger`, the
    /// one its Client has open, returning the tool's result as JSON. Call it on a tokio runtime:
    /// the load, through the Ledger's shared read-only pool, and the handler run in one blocking
    /// task. It fails as [`ToolFailure::NoLedgerOpen`] with no
    /// Ledger open, [`ToolFailure::UnknownTool`] for a name not on the list,
    /// [`ToolFailure::BadArguments`] for arguments the tool's input refuses, or
    /// [`ToolFailure::Failed`], logged, if the file can't be read or the task stops.
    #[tracing::instrument(name = "Run an Assistant tool", level = "debug", skip_all)]
    fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> ToolCall {
        let Some(ledger) = ledger.map(Path::to_path_buf) else {
            return ToolCall::new(async { Err(ToolFailure::NoLedgerOpen) });
        };
        let Some(at) = self.tools.iter().position(|tool| tool.name() == name) else {
            return ToolCall::new(async { Err(ToolFailure::UnknownTool) });
        };
        // The shared list moves into the task, not a copy of the tool and its schemas.
        let tools = Arc::clone(&self.tools);
        let name = tools[at].name();
        tracing::debug!(tool = name, "Assistant tool called");
        let context = self.context();
        let pool = Arc::clone(&self.pool);
        ToolCall::new(async move {
            let writer = pool.writer(&ledger);
            tokio::task::spawn_blocking(move || {
                tools[at].run(&PendingWrites::new(writer), arguments, context)
            })
            .await
            .map_err(Error::from)
            .flatten()
            .map_err(|error| failure(name, error))
        })
    }

    /// A dry run (ADR-0073): as a read tool's call does, it loads the stores its domain's ports hold
    /// through the Ledger's shared read-only pool in one blocking task, each once, runs the tool's
    /// own handler on them and drops them uncommitted, so it writes nothing. Call it on a tokio
    /// runtime.
    #[tracing::instrument(name = "Preview an Assistant write", level = "debug", skip_all)]
    fn preview(
        &self,
        name: &str,
        arguments: Value,
        ledger: &Path,
        assistant: &str,
    ) -> ToolCall<Option<String>> {
        let Some(at) = self.writes.iter().position(|tool| tool.name() == name) else {
            return ToolCall::new(async { Err(ToolFailure::UnknownTool) });
        };
        let writes = Arc::clone(&self.writes);
        let name = writes[at].name();
        tracing::debug!(tool = name, "Assistant write previewed");
        let ledger = ledger.to_path_buf();
        let assistant = assistant.to_owned();
        let context = self.context();
        let pool = Arc::clone(&self.pool);
        ToolCall::new(async move {
            let writer = pool.writer(&ledger);
            let ran = tokio::task::spawn_blocking(move || {
                (writes[at].preview)(
                    &LoadOnce::new(PendingWrites::new(writer)),
                    arguments,
                    context,
                    Wording {
                        assistant: &assistant,
                        ledger: &lib_shell::explorer::display_name(&ledger),
                    },
                )
            })
            .await;
            ran.map_err(|error| failure(name, Error::from(error)))
                .flatten()
        })
    }
}

/// The Open Ledger's Assistant Permissions as the MCP server reads them (ADR-0076): one read per
/// request through the same read-only pool the tools read through (ADR-0068), so a change the
/// Permissions page commits applies from the server's next request.
impl PermissionReader for AssistantTools {
    #[tracing::instrument(name = "Read an Assistant's Permission", level = "debug", skip_all)]
    fn permission(&self, name: &str, ledger: &Path) -> ToolCall<Option<AssistantPermission>> {
        let name = name.to_owned();
        let ledger = ledger.to_path_buf();
        let pool = Arc::clone(&self.pool);
        ToolCall::new(async move {
            let read = async {
                let mut conn = pool.pool(&ledger).acquire().await?;
                crate::adapter::assistant_permissions::read_permission(&mut conn, &name).await
            };
            read.await.map_err(|error| {
                tracing::error!(%error, "Couldn't read an Assistant's Permission from the Ledger");
                ToolFailure::Failed
            })
        })
    }
}

impl AssistantTools {
    /// Runs the write tool `name` on an Assistant's `arguments` over `ports`, the Open Ledger's
    /// [`LedgerPorts`], whose file is at `ledger`, for the Assistant named `assistant`, raising a
    /// change's `Notice::Changed` and Info Toast on `notify` (ADR-0074). Call it on the Client's
    /// main thread inside one input, whose commit writes the change. Each Client holds these tools
    /// itself, so the ports are typed here rather than carried through the toolbox (#1821).
    #[tracing::instrument(name = "Run an Assistant write", level = "debug", skip_all)]
    pub fn write(
        &self,
        ports: &LedgerPorts,
        name: &str,
        arguments: Value,
        assistant: &str,
        ledger: &Path,
        notify: &mut dyn Notify,
    ) -> WriteAnswer {
        let Some(tool) = self.writes.iter().find(|tool| tool.name() == name) else {
            return Err(ToolFailure::UnknownTool);
        };
        tracing::debug!(tool = tool.name(), "Assistant write called");
        (tool.write)(
            ports,
            arguments,
            self.context(),
            Wording {
                assistant,
                ledger: &lib_shell::explorer::display_name(ledger),
            },
            notify,
        )
    }
}

/// The [`ToolFailure`] an Assistant is told for `error`, from the tool `name`.
fn failure(name: &str, error: Error) -> ToolFailure {
    match error {
        Error::AssistantTool(lib_viper::Error::ToolJson(detail)) => {
            ToolFailure::BadArguments(detail.to_string())
        }
        error => {
            tracing::error!(tool = name, %error, "An Assistant tool couldn't read the Ledger");
            ToolFailure::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{Date, Money, TagId, UnitId};
    use serde_json::json;

    use lib_budgets::BudgetsPorts;
    use lib_transactions::{TransactionCategories, TransactionsPorts};

    use super::*;
    use crate::adapter::store::SharedStores;
    use crate::ports::{StoredBudgetsPorts, StoredTransactionsPorts};
    use crate::{FakeStores, Fallible, seed};

    fn today() -> Date {
        Date::ymd(2026, 3, 15)
    }

    fn on_today() -> ToolContext {
        ToolContext { today: today() }
    }

    fn tool<'a>(tools: &'a AssistantTools, name: &str) -> &'a ReadTool {
        tools
            .tools()
            .iter()
            .find(|tool| tool.name() == name)
            .expect("the tool is bound")
    }

    /// The in-memory Sample Ledger's stores, as the Clients share them.
    fn sample_stores() -> SharedStores {
        crate::Stores::fake(FakeStores::sample(today()))
            .0
            .share()
            .stores
    }

    /// The in-memory Sample Ledger as the source a read tool runs over.
    fn in_memory() -> Fallible {
        Fallible(sample_stores())
    }

    /// The Sample Ledger's tool results for `name`, called with no arguments.
    fn over_the_sample(name: &str) -> Value {
        call_over_the_sample(name, json!({}))
    }

    fn money(value: &Value) -> Money {
        value
            .as_str()
            .and_then(|amount| amount.parse().ok())
            .unwrap_or_else(|| panic!("a decimal string, found {value}"))
    }

    #[test]
    fn ledger_overview_over_the_sample_agrees_with_net_worth() {
        let fakes = FakeStores::sample(today());
        let accounts = fakes.accounts.accounts.accounts.clone();
        let worth = lib_accounts::net_worth(&accounts, Some(UnitId::SEED_AUD));

        let overview = over_the_sample("ledger_overview");

        assert_eq!(overview["today"], json!("2026-03-15"));
        assert_eq!(
            overview["base_unit"]["id"],
            json!(UnitId::SEED_AUD.to_string())
        );
        assert_eq!(
            overview["account_counts"],
            json!({ "transaction": 3, "credit_card": 1, "loan": 1, "investment": 2 })
        );
        assert_eq!(
            money(&overview["net_worth"]["base"]["amount"]),
            worth.base_net
        );
        let held: Vec<Value> = worth
            .held_separately
            .iter()
            .map(|id| json!(id.to_string()))
            .collect();
        let listed: Vec<Value> = overview["net_worth"]["held_separately"]
            .as_array()
            .expect("a list of Units")
            .iter()
            .map(|unit| unit["id"].clone())
            .collect();
        assert_eq!(listed, held);
    }

    #[test]
    fn list_accounts_over_the_sample_adds_up_to_the_net_worth() {
        let overview = over_the_sample("ledger_overview");
        let base = &overview["net_worth"]["base"];

        let listed = over_the_sample("list_accounts");

        let accounts = listed["accounts"].as_array().expect("a list of Accounts");
        assert_eq!(accounts.len(), 7);
        let sum = accounts
            .iter()
            .filter(|account| account["unit"] == base["unit"])
            .map(|account| {
                let amounts: Vec<&Value> = ["balance", "outstanding_principal", "quantity"]
                    .iter()
                    .filter_map(|field| account.get(*field))
                    .collect();
                let [amount] = amounts.as_slice() else {
                    panic!("exactly one amount, found {account}");
                };
                money(amount).0
            })
            .sum::<bigdecimal::BigDecimal>();
        assert_eq!(Money(sum), money(&base["amount"]));
    }

    /// Arguments each tool answers over the whole Sample Ledger with: `spending_totals` must have
    /// a range, the rest take none.
    fn sample_arguments(name: &str) -> Value {
        match name {
            "spending_totals" => json!({
                "from": today().add_months(-24).to_string(),
                "to": today().to_string(),
                "group_by": "category",
            }),
            "search_transactions" => json!({ "limit": 500 }),
            "budget_month" => json!({ "month": today().to_string()[..7] }),
            "bills" => json!({
                "from": today().add_months(-24).to_string(),
                "to": today().add_months(24).to_string(),
            }),
            _ => json!({}),
        }
    }

    fn call_over_the_sample(name: &str, arguments: Value) -> Value {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        tool(&tools, name)
            .run(&in_memory(), arguments, on_today())
            .expect("the arguments decode")
    }

    /// The Sample Ledger's Transactions newest first, with the ports the page reads them through.
    fn sample_transactions() -> (StoredTransactionsPorts, Vec<lib_transactions::Transaction>) {
        let Ok(ports) = StoredTransactionsPorts::from_source(&sample_stores());
        let mut transactions = ports.all_transactions();
        transactions.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
        (ports, transactions)
    }

    #[test]
    fn search_transactions_over_the_sample_agrees_with_the_pages_query() {
        let (ports, transactions) = sample_transactions();
        let food = ports
            .transaction_categories()
            .iter()
            .find(|category| category.name == "Food")
            .expect("the sample has a Food Category")
            .id;
        let filters = lib_transactions::query::TransactionFilters::for_category(today(), food);
        let screen: Vec<(String, String)> =
            lib_transactions::query::query(&ports, &transactions, &filters, "")
                .rows
                .iter()
                .map(|row| (row.transaction.id.to_string(), row.amount.to_string()))
                .collect();
        let from = filters.from.map(|date| date.to_string());

        let mut read = Vec::new();
        let mut arguments = json!({
            "category_id": food.to_string(),
            "from": from,
            "to": today().to_string(),
            "limit": 7,
        });
        loop {
            let page = call_over_the_sample("search_transactions", arguments.clone());
            assert_eq!(page["total_count"], json!(screen.len()));
            for row in page["transactions"].as_array().expect("a page") {
                read.push((
                    row["id"].as_str().unwrap_or_default().to_string(),
                    row["amount"].as_str().unwrap_or_default().to_string(),
                ));
            }
            match page["next_cursor"].as_str() {
                Some(cursor) => arguments["cursor"] = json!(cursor),
                None => break,
            }
        }

        assert!(screen.len() > 7, "more than one page of Food");
        assert_eq!(read, screen);
    }

    #[test]
    fn spending_totals_over_the_sample_add_up_to_the_pages_total() {
        let (ports, transactions) = sample_transactions();
        let from = today().add_months(-3);
        let filters = lib_transactions::query::TransactionFilters {
            from: Some(from),
            to: Some(today()),
            ..lib_transactions::query::TransactionFilters::defaults(today())
        };
        let lib_core::Total::Single { unit, amount } =
            lib_transactions::query::query(&ports, &transactions, &filters, "").total
        else {
            panic!("the sample's Transactions are all in one Unit");
        };

        for group_by in ["category", "payee", "month"] {
            let result = call_over_the_sample(
                "spending_totals",
                json!({ "from": from.to_string(), "to": today().to_string(), "group_by": group_by }),
            );

            let sum = result["groups"]
                .as_array()
                .expect("a list of groups")
                .iter()
                .map(|group| {
                    let [total] = group["totals"].as_array().expect("totals").as_slice() else {
                        panic!("one Unit, found {group}");
                    };
                    assert_eq!(total["unit"]["code"], json!(unit), "{group_by}");
                    money(&total["amount"]).0
                })
                .sum::<bigdecimal::BigDecimal>();
            assert_eq!(Money(sum), amount, "{group_by}");
        }
    }

    #[test]
    fn budget_month_over_the_sample_agrees_with_the_budgets_figures() {
        let Ok(ports) = StoredBudgetsPorts::from_source(&sample_stores());
        let budgets = lib_budgets::Budgets::from_stored(ports.budgets().budgets());
        let default = budgets
            .default_budget()
            .expect("the sample has a default Budget");
        let month = lib_core::Period::of(today());
        let screen = lib_budgets::period_figures(default, ports.reads(), month, today());

        let result = call_over_the_sample(
            "budget_month",
            json!({ "month": format!("{:04}-{:02}", month.year, month.month) }),
        );

        assert_eq!(result["budget"]["id"], json!(default.id.to_string()));
        assert_eq!(result["budget"]["unit"]["code"], json!("AUD"));
        assert!(!screen.rows.is_empty(), "the sample budgets this month");
        let read: Vec<(String, Option<String>, String, Option<String>)> = result["categories"]
            .as_array()
            .expect("a list of Categories")
            .iter()
            .map(|row| {
                (
                    row["category_id"].as_str().unwrap_or_default().to_string(),
                    row["budget"].as_str().map(str::to_string),
                    row["spent"].as_str().unwrap_or_default().to_string(),
                    row["remaining"].as_str().map(str::to_string),
                )
            })
            .collect();
        let expected: Vec<(String, Option<String>, String, Option<String>)> = screen
            .rows
            .iter()
            .map(|row| {
                (
                    row.category_id.to_string(),
                    row.budget.as_ref().map(ToString::to_string),
                    row.spent.to_string(),
                    row.left.as_ref().map(ToString::to_string),
                )
            })
            .collect();
        assert_eq!(read, expected);
        assert_eq!(
            result["totals"]["remaining"],
            json!(screen.left.to_string())
        );
        assert_eq!(result["totals"]["spent"], json!(screen.spent.to_string()));
    }

    #[test]
    fn bills_over_the_sample_agree_with_the_bills_status_and_amount() {
        let fakes = FakeStores::sample(today());
        let result = call_over_the_sample("bills", sample_arguments("bills"));

        let listed = result["entries"].as_array().expect("a list of entries");
        let stored: Vec<_> = fakes
            .bills
            .entries
            .iter()
            .filter(|entry| !entry.superseded)
            .collect();
        assert_eq!(listed.len(), stored.len());
        assert!(listed.len() > 3, "the sample has several entries");
        for read in listed {
            let entry = stored
                .iter()
                .find(|entry| {
                    entry.due.to_string() == read["due"].as_str().unwrap_or_default()
                        && entry.plan_id.to_string()
                            == read["plan"]["id"].as_str().unwrap_or_default()
                })
                .expect("a stored entry");
            let status = match lib_bills::status(entry, today()) {
                lib_bills::BillStatus::Upcoming => "upcoming",
                lib_bills::BillStatus::Due => "due",
                lib_bills::BillStatus::Overdue => "overdue",
                lib_bills::BillStatus::Paid => "paid",
                lib_bills::BillStatus::Skipped => "skipped",
            };
            assert_eq!(read["status"], json!(status), "{read}");
            assert_eq!(read["plan"]["unit"]["code"], json!("AUD"), "{read}");
        }
        let paid = listed
            .iter()
            .filter(|read| read["status"] == json!("paid"))
            .count();
        assert!(paid > 0, "the sample has a paid entry");
        assert!(
            listed
                .iter()
                .filter(|read| read["status"] == json!("paid"))
                .all(|read| read["amount"].is_string() && read["paid_on"].is_string()),
            "a paid entry has the amount and date of the Transaction it is matched to"
        );
    }

    #[tokio::test]
    async fn the_toolbox_tells_a_bad_budget_id_and_a_bills_range_too_long_as_bad_arguments() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");

        let bad_id = toolbox_call(
            "budget_month",
            json!({ "budget_id": "Household", "month": "2026-03" }),
            Some(&path),
        )
        .await;
        let too_long = toolbox_call(
            "bills",
            json!({ "from": "2020-01-01", "to": "2026-01-01" }),
            Some(&path),
        )
        .await;

        assert!(matches!(bad_id, ToolFailure::BadArguments(_)), "{bad_id:?}");
        let ToolFailure::BadArguments(detail) = too_long else {
            panic!("a range too long is bad arguments, found {too_long:?}");
        };
        assert!(detail.contains("5 years"), "{detail}");
    }

    #[tokio::test]
    async fn the_toolbox_tells_a_bad_id_and_a_range_too_long_as_bad_arguments() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");

        let bad_id = toolbox_call(
            "search_transactions",
            json!({ "account_id": "Everyday" }),
            Some(&path),
        )
        .await;
        let too_long = toolbox_call(
            "spending_totals",
            json!({ "from": "2020-01-01", "to": "2026-01-01", "group_by": "month" }),
            Some(&path),
        )
        .await;

        assert!(matches!(bad_id, ToolFailure::BadArguments(_)), "{bad_id:?}");
        let ToolFailure::BadArguments(detail) = too_long else {
            panic!("a range too long is bad arguments, found {too_long:?}");
        };
        assert!(detail.contains("5 years"), "{detail}");
    }

    fn names(result: &Value) -> Vec<String> {
        result["tags"]
            .as_array()
            .expect("a list of Tags")
            .iter()
            .filter_map(|tag| tag["name"].as_str().map(str::to_string))
            .collect()
    }

    #[test]
    fn list_categories_over_the_sample_agrees_with_the_settings_tree() {
        let fakes = FakeStores::sample(today());

        let result = over_the_sample("list_categories");

        let expected: Vec<String> = lib_categories::tree_order(&fakes.categories.categories)
            .iter()
            .map(|category| category.id.to_string())
            .collect();
        let listed: Vec<String> = result["categories"]
            .as_array()
            .expect("an array")
            .iter()
            .map(|category| category["id"].as_str().expect("an id").to_string())
            .collect();
        assert!(!listed.is_empty());
        assert_eq!(listed, expected);
    }

    #[test]
    fn list_payees_over_the_sample_agrees_with_the_settings_page() {
        let fakes = FakeStores::sample(today());

        let result = over_the_sample("list_payees");

        let rows = fakes.payees.payees.payees.clone();
        let expected: Vec<(String, usize)> = lib_payees::sorted_by_name(&rows)
            .iter()
            .map(|payee| (payee.name.clone(), payee.aliases.len()))
            .collect();
        let listed: Vec<(String, usize)> = result["payees"]
            .as_array()
            .expect("an array")
            .iter()
            .map(|payee| {
                (
                    payee["name"].as_str().expect("a name").to_string(),
                    payee["aliases"].as_array().expect("aliases").len(),
                )
            })
            .collect();
        assert!(!listed.is_empty());
        assert_eq!(listed, expected);
    }

    #[test]
    fn list_tags_over_the_sample_lists_every_sample_tag_retired_ones_included() {
        let result = over_the_sample("list_tags");

        assert_eq!(
            names(&result),
            [
                "Bali 2025",
                "gift",
                "Japan Trip 2026",
                "one-off",
                "reimbursable",
                "shared",
                "tax-deductible",
                "Work Trip",
                "work-trip",
            ]
        );
        let bali = &result["tags"][0];
        assert_eq!(bali["is_active"], json!(false), "{bali}");
    }

    #[test]
    fn every_bound_tool_is_a_read_tool_of_a_named_domain() {
        let tools = AssistantTools::bound(Clock::fixed(today()));

        assert!(!tools.tools().is_empty());
        for tool in tools.tools() {
            assert!(!tool.descriptor.domain.is_empty(), "{tool:?}");
            assert!(tool.descriptor.annotations.read_only, "{tool:?}");
        }
    }

    async fn toolbox_call(name: &str, arguments: Value, ledger: Option<&Path>) -> ToolFailure {
        let toolbox: Arc<dyn AssistantToolbox> =
            Arc::new(AssistantTools::bound(Clock::fixed(today())));
        toolbox
            .call(name, arguments, ledger)
            .await
            .expect_err("the call fails")
    }

    #[tokio::test]
    async fn the_toolbox_tells_no_ledger_open_as_such() {
        assert_eq!(
            toolbox_call("list_tags", json!({}), None).await,
            ToolFailure::NoLedgerOpen
        );
    }

    #[tokio::test]
    async fn the_toolbox_tells_a_name_not_on_the_list_as_an_unknown_tool() {
        let dir = tempfile::tempdir().expect("a temporary directory");

        let failure =
            toolbox_call("drop_tables", json!({}), Some(&dir.path().join("x.pldb"))).await;

        assert_eq!(failure, ToolFailure::UnknownTool);
    }

    #[tokio::test]
    async fn the_toolbox_tells_a_ledger_that_wont_read_as_failed() {
        let dir = tempfile::tempdir().expect("a temporary directory");

        let failure =
            toolbox_call("list_tags", json!({}), Some(&dir.path().join("none.pldb"))).await;

        assert_eq!(failure, ToolFailure::Failed);
    }

    #[sqlx::test]
    async fn the_toolbox_tells_arguments_the_input_refuses_as_bad_arguments() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");

        let failure = toolbox_call("list_tags", json!({ "bogus": 1 }), Some(&path)).await;

        assert!(
            matches!(failure, ToolFailure::BadArguments(_)),
            "{failure:?}"
        );
    }

    /// Each tool in `docs/settings.md`'s AI assistants table, as its name and its domain's key.
    fn documented_tools() -> Vec<(String, String)> {
        let settings = include_str!("../../../../docs/settings.md");
        let section = settings
            .split_once("\n## AI assistants\n")
            .expect("docs/settings.md has an AI assistants section")
            .1;
        let section = section.split("\n## ").next().unwrap_or(section);
        section
            .lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                let name = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
                Some((name.to_string(), cells.get(2)?.to_lowercase()))
            })
            .collect()
    }

    #[test]
    fn the_bound_tools_are_the_ones_docs_settings_lists() {
        let bound: Vec<(String, String)> =
            AssistantToolbox::tools(&AssistantTools::bound(Clock::fixed(today())))
                .iter()
                .map(|tool| (tool.name.to_string(), tool.domain.to_string()))
                .collect();

        assert_eq!(
            bound,
            documented_tools(),
            "docs/settings.md's AI assistants table and AssistantTools::bound differ: a new tool \
             goes in both (ADR-0069)"
        );
    }

    #[test]
    fn the_toolbox_lists_every_bound_tool_without_its_handler() {
        let tools = AssistantTools::bound(Clock::fixed(today()));

        let listed = AssistantToolbox::tools(&tools);

        let names: Vec<&str> = listed.iter().map(|tool| tool.name).collect();
        let domains: Vec<&str> = listed.iter().map(|tool| tool.domain).collect();
        assert_eq!(
            names,
            [
                "ledger_overview",
                "list_accounts",
                "list_categories",
                "add_category",
                "rename_category",
                "list_payees",
                "add_payee",
                "edit_payee",
                "list_tags",
                "add_tag",
                "edit_tag",
                "search_transactions",
                "spending_totals",
                "budget_month",
                "set_monthly_limit",
                "bills",
                "match_bill",
                "skip_bill",
                "unskip_bill",
            ]
        );
        assert_eq!(
            domains,
            [
                "accounts",
                "accounts",
                "categories",
                "categories",
                "categories",
                "payees",
                "payees",
                "payees",
                "tags",
                "tags",
                "tags",
                "transactions",
                "transactions",
                "budgets",
                "budgets",
                "bills",
                "bills",
                "bills",
                "bills",
            ]
        );
    }

    #[sqlx::test]
    async fn the_snapshot_over_the_sample_ledger_answers_as_the_in_memory_sample() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));

        for tool in tools.tools() {
            let arguments = sample_arguments(tool.name());
            let from_file = tools
                .call(tool.name(), arguments.clone(), Some(&path))
                .await
                .expect("the file reads");
            let in_memory = tool
                .run(&in_memory(), arguments, on_today())
                .expect("the sample reads");

            assert_eq!(from_file, in_memory, "{}", tool.name());
        }
    }

    /// The day a read tool reads is the toolbox's Clock's, read for the call, not the day the
    /// Ledger was seeded on (#1797).
    #[sqlx::test]
    async fn a_day_reading_tool_answers_on_the_day_the_toolboxs_clock_reads() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(Date::ymd(2026, 7, 1)));

        let bills = tools
            .call("bills", sample_arguments("bills"), Some(&path))
            .await
            .expect("the Bills read");
        let overview = tools
            .call("ledger_overview", json!({}), Some(&path))
            .await
            .expect("the overview reads");

        assert_eq!(bills["today"], json!("2026-07-01"));
        assert_eq!(overview["today"], json!("2026-07-01"));
    }

    /// A read tool loads only the stores its domain's ports read (#1776): with the
    /// `transactions` table gone, the Tags, Categories, Payees and Accounts still answer, and the
    /// Transactions' search fails.
    #[sqlx::test]
    async fn a_read_tool_loads_only_its_domains_stores() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let (writer, _failures) = Writer::open_ledger(&path).expect("the Ledger opens");
        writer
            .run(|pool| async move {
                sqlx::query("PRAGMA foreign_keys = OFF")
                    .execute(&pool)
                    .await?;
                sqlx::query("DROP TABLE transactions")
                    .execute(&pool)
                    .await?;
                Ok(())
            })
            .expect("the Transactions table drops");
        writer.close().expect("the writer closes");
        let tools = AssistantTools::bound(Clock::fixed(today()));

        for name in [
            "list_tags",
            "list_categories",
            "list_payees",
            "list_accounts",
        ] {
            tools
                .call(name, json!({}), Some(&path))
                .await
                .unwrap_or_else(|error| panic!("{name} reads without the Transactions: {error}"));
        }
        let search = tools
            .call("search_transactions", json!({}), Some(&path))
            .await;

        assert!(search.is_err(), "{search:?}");
    }

    /// Read calls and previews share the Ledger's one read-only pool (ADR-0068, #1782): paging
    /// and previewing start no writer thread, and so no runtime, of their own.
    #[sqlx::test]
    async fn read_calls_and_previews_start_no_writer_thread_of_their_own() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        messages();
        let before = crate::writer::spawns::on(&path);

        let mut arguments = json!({ "limit": 2 });
        for _ in 0..3 {
            let page = tools
                .call("search_transactions", arguments.clone(), Some(&path))
                .await
                .expect("a page reads");
            arguments["cursor"] = page["next_cursor"].clone();
        }
        tools
            .preview("add_tag", json!({ "name": "Pooled" }), &path, "Claude Code")
            .await
            .expect("the preview runs");

        assert_eq!(crate::writer::spawns::on(&path), before);
    }

    /// The shared pool follows the file each call names, so switching Ledger and back re-points
    /// the next call (#1782).
    #[sqlx::test]
    async fn the_shared_pool_follows_the_ledger_a_call_names() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let first = dir.path().join("first.pldb");
        let second = dir.path().join("second.pldb");
        seed::sample_ledger(&first, today()).expect("the first Ledger is created");
        seed::sample_ledger(&second, today()).expect("the second Ledger is created");
        let (writer, _failures) = Writer::open_ledger(&second).expect("the second Ledger opens");
        writer
            .run(|pool| async move {
                sqlx::query("INSERT INTO tags (id, name, color, is_active) VALUES (?, ?, NULL, 1)")
                    .bind(TagId::new())
                    .bind("second only")
                    .execute(&pool)
                    .await?;
                Ok(())
            })
            .expect("the tag is added");
        writer.close().expect("the writer closes");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let mut seen = Vec::new();

        for path in [&first, &second, &first] {
            let tags = tools
                .call("list_tags", json!({}), Some(path))
                .await
                .expect("the Ledger reads");
            seen.push(names(&tags).contains(&"second only".to_string()));
        }

        assert_eq!(seen, [false, true, false]);
    }

    #[sqlx::test]
    async fn the_snapshot_reads_while_the_writer_holds_a_write() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let (writer, _failures) = Writer::open_ledger(&path).expect("the Ledger opens");
        let (inserted, wrote) = std::sync::mpsc::channel();
        let (commit, committing) = std::sync::mpsc::channel::<()>();
        // The writer's job blocks its own thread, so it runs from another while the test reads.
        let held = std::thread::spawn(move || {
            writer.run(move |pool| async move {
                let mut transaction = pool.begin().await?;
                sqlx::query("INSERT INTO tags (id, name, color, is_active) VALUES (?, ?, NULL, 1)")
                    .bind(TagId::new())
                    .bind("pending")
                    .execute(&mut *transaction)
                    .await?;
                let _ = inserted.send(());
                let _ = committing.recv();
                transaction.commit().await?;
                Ok(())
            })
        });
        wrote
            .recv()
            .expect("the writer inserts and holds its transaction");
        let tools = AssistantTools::bound(Clock::fixed(today()));

        let during = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the shared pool reads while the write is held");
        commit.send(()).expect("the writer waits to commit");
        held.join()
            .expect("the writer's caller finishes")
            .expect("the held write commits");
        let after = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the shared pool reads the committed write");

        assert!(!names(&during).contains(&"pending".to_string()));
        assert!(names(&after).contains(&"pending".to_string()));
    }

    fn tag_names(ports: &LedgerPorts) -> Vec<String> {
        ports
            .tags()
            .borrow()
            .tags()
            .into_iter()
            .map(|tag| tag.name)
            .collect()
    }

    #[test]
    fn the_write_tools_are_the_four_domains_and_each_is_listed_as_a_write() {
        let tools = AssistantTools::bound(Clock::fixed(today()));

        let writes: Vec<(&str, &str)> = AssistantToolbox::tools(&tools)
            .iter()
            .filter(|tool| tool.access == lib_viper::assistant::ToolAccess::Write)
            .map(|tool| (tool.name, tool.domain))
            .collect();

        assert_eq!(
            writes,
            [
                ("add_category", "categories"),
                ("rename_category", "categories"),
                ("add_payee", "payees"),
                ("edit_payee", "payees"),
                ("add_tag", "tags"),
                ("edit_tag", "tags"),
                ("set_monthly_limit", "budgets"),
                ("match_bill", "bills"),
                ("skip_bill", "bills"),
                ("unskip_bill", "bills"),
            ]
        );
    }

    /// The Ledger file a test's write is for, which its question names.
    fn ledger() -> &'static Path {
        Path::new("/ledgers/home.pldb")
    }

    /// Runs `name` over `ports` as the Shell does, then ends the input with the one commit.
    fn run_write(
        tools: &AssistantTools,
        ports: &LedgerPorts,
        name: &str,
        arguments: Value,
    ) -> (Value, Vec<lib_toast::Notice>) {
        let mut notices = Vec::new();
        let answer = tools.write(
            ports,
            name,
            arguments,
            "Claude Code",
            ledger(),
            &mut notices,
        );
        let Ok(row) = answer else {
            panic!("{name} is written: {answer:?}");
        };
        (row, notices)
    }

    #[test]
    fn the_payees_categories_and_budgets_writes_run_on_the_ledgers_ports_and_commit_their_domain() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        for ports in [
            crate::ports::test_support::fakes(),
            crate::ports::test_support::file(dir.path()),
        ] {
            let (payee, notices) = run_write(
                &tools,
                &ports,
                "add_payee",
                json!({ "name": "Corner Shop" }),
            );
            assert_eq!(payee["changed"], json!(true));
            assert!(
                matches!(
                    notices.as_slice(),
                    [
                        lib_toast::Notice::Changed(_),
                        lib_toast::Notice::Toast(lib_toast::ToastKind::Info, _)
                    ]
                ),
                "{notices:?}"
            );
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Payees]);

            let payee_id = payee["id"].clone();
            run_write(
                &tools,
                &ports,
                "edit_payee",
                json!({ "id": payee_id, "name": "Corner Store" }),
            );
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Payees]);

            let (category, _) = run_write(
                &tools,
                &ports,
                "add_category",
                json!({ "name": "Side income", "category_type": "income" }),
            );
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Categories]);
            run_write(
                &tools,
                &ports,
                "rename_category",
                json!({ "id": category["id"], "name": "Other income" }),
            );
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Categories]);
            assert!(
                ports
                    .categories()
                    .borrow()
                    .categories()
                    .iter()
                    .any(|category| category.name == "Other income")
            );

            let groceries = lib_categories::find_by_name(
                &ports.categories().borrow().categories(),
                "Groceries",
            )
            .expect("seeded");
            let (limit, _) = run_write(
                &tools,
                &ports,
                "set_monthly_limit",
                json!({ "category_id": groceries.to_string(), "amount": "612.50" }),
            );
            assert_eq!(limit["changed"], json!(true));
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Budgets]);
        }
    }

    #[test]
    fn the_bills_writes_run_on_the_ledgers_ports_and_commit_the_bills() {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let ports = crate::ports::test_support::fakes();
        let entry = ports
            .bills()
            .borrow()
            .bills()
            .entries()
            .into_iter()
            .find(|entry| entry.is_unresolved() && !entry.superseded)
            .expect("an open entry");
        let arguments =
            json!({ "plan_id": entry.plan_id.to_string(), "due": entry.due.to_string() });

        let (skipped, _) = run_write(&tools, &ports, "skip_bill", arguments.clone());
        assert_eq!(skipped["status"], json!("skipped"));
        assert_eq!(ports.commit().commit().wrote, [crate::Domain::Bills]);
        let (unskipped, _) = run_write(&tools, &ports, "unskip_bill", arguments);
        assert_eq!(unskipped["changed"], json!(true));
        assert_eq!(ports.commit().commit().wrote, [crate::Domain::Bills]);
    }

    #[test]
    fn a_refused_write_is_a_refusal_the_assistant_can_read_and_writes_nothing() {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let ports = crate::ports::test_support::fakes();

        let answer = tools.write(
            &ports,
            "add_category",
            json!({ "name": "Groceries", "parent_id": lib_categories::find_by_name(&ports.categories().borrow().categories(), "Food").expect("seeded").to_string() }),
            "Claude Code",
            ledger(),
            &mut Vec::new(),
        );

        assert!(matches!(answer, Err(ToolFailure::Refused(_))), "{answer:?}");
        assert!(ports.commit().commit().wrote.is_empty());
    }

    #[test]
    fn an_assistant_write_runs_on_the_ledgers_ports_and_its_commit_writes_the_tags() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        for ports in [
            crate::ports::test_support::fakes(),
            crate::ports::test_support::file(dir.path()),
        ] {
            let mut notices = Vec::new();

            let answer = tools.write(
                &ports,
                "add_tag",
                json!({ "name": "holiday" }),
                "Claude Code",
                ledger(),
                &mut notices,
            );

            let Ok(row) = answer else {
                panic!("the add is written: {answer:?}");
            };
            assert_eq!(
                (row["name"].clone(), row["changed"].clone()),
                (json!("holiday"), json!(true))
            );
            assert!(tag_names(&ports).contains(&"holiday".to_string()));
            assert_eq!(ports.commit().commit().wrote, [crate::Domain::Tags]);
            assert!(
                ports.take_reversal().is_some(),
                "History has the change to undo"
            );
            assert!(
                matches!(
                    notices.as_slice(),
                    [
                        lib_toast::Notice::Changed(_),
                        lib_toast::Notice::Toast(lib_toast::ToastKind::Info, _)
                    ]
                ),
                "{notices:?}"
            );
        }
    }

    #[test]
    fn a_write_not_on_the_list_is_an_unknown_tool_and_a_read_is_not_a_write() {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let ports = crate::ports::test_support::fakes();

        for name in ["drop_tables", "list_tags"] {
            assert_eq!(
                tools.write(&ports, name, json!({}), "Desk", ledger(), &mut Vec::new()),
                Err(ToolFailure::UnknownTool),
                "{name}"
            );
        }
    }

    /// The write tools' Catalogues, so a question reads as the person sees it; every test here that
    /// reads a Message sets the same layers, since the first to set the Locale keeps it.
    fn messages() {
        lib_locale::init_with_layers(
            "en-US",
            &[
                lib_tags::msg::LAYER,
                lib_payees::msg::LAYER,
                lib_categories::msg::LAYER,
                lib_budgets::msg::LAYER,
                lib_bills::msg::LAYER,
            ],
        );
    }

    /// The row named `name` in the list the read tool `tool` answers under `key` from the file at
    /// `path`, as an Assistant would find it before an edit.
    async fn listed(
        tools: &AssistantTools,
        path: &Path,
        tool: &str,
        key: &str,
        name: &str,
    ) -> Value {
        let list = tools
            .call(tool, json!({}), Some(path))
            .await
            .expect("the list reads");
        list[key]
            .as_array()
            .expect("a list")
            .iter()
            .find(|row| row["name"] == json!(name))
            .cloned()
            .unwrap_or_else(|| panic!("the Sample Ledger has {name}"))
    }

    /// A dry run asks the question the change's own handler words, naming the row as it stands
    /// and the Ledger's file (ADR-0073).
    #[sqlx::test]
    async fn a_preview_words_the_question_from_the_row_as_it_stands_and_the_ledgers_file() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        messages();
        let coles = listed(&tools, &path, "list_payees", "payees", "Coles").await;

        let question = tools
            .preview(
                "edit_payee",
                json!({ "id": coles["id"], "name": "Coles Central" }),
                &path,
                "Claude Code",
            )
            .await;

        assert_eq!(
            question,
            Ok(Some(
                "Rename Payee Coles to Coles Central in sample.pldb?".to_string()
            ))
        );
    }

    /// A dry run that the rules refuse answers with the refusal, and one that changes nothing has
    /// no question (ADR-0073).
    #[sqlx::test]
    async fn a_preview_meets_the_refusal_and_a_change_of_nothing_has_no_question() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let food = listed(&tools, &path, "list_categories", "categories", "Food").await;
        let tags = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the Tags read");
        let tag = tags["tags"][0].clone();

        let taken = tools
            .preview(
                "add_category",
                json!({ "name": "Groceries", "parent_id": food["id"] }),
                &path,
                "Claude Code",
            )
            .await;
        let same = tools
            .preview(
                "edit_tag",
                json!({ "id": tag["id"], "name": tag["name"] }),
                &path,
                "Claude Code",
            )
            .await;
        let unknown = tools
            .preview("list_tags", json!({}), &path, "Claude Code")
            .await;

        assert!(matches!(taken, Err(ToolFailure::Refused(_))), "{taken:?}");
        assert_eq!(same, Ok(None));
        assert_eq!(unknown, Err(ToolFailure::UnknownTool));
    }

    /// The dry run writes nothing: its load is read-only and never committed (ADR-0073).
    #[sqlx::test]
    async fn a_preview_of_add_tag_leaves_the_tags_as_they_were() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));
        messages();
        let before = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the Tags read");

        let question = tools
            .preview(
                "add_tag",
                json!({ "name": "holiday" }),
                &path,
                "Claude Code",
            )
            .await;
        let after = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the Tags read");

        assert_eq!(
            question,
            Ok(Some("Add Tag holiday in sample.pldb?".to_string()))
        );
        assert_eq!(after, before);
        assert!(!names(&after).contains(&"holiday".to_string()));
    }

    /// The Sample Ledger as a file in `dir` with `table` dropped, which no store the preview under
    /// test loads should read.
    fn sample_without(dir: &Path, table: &str) -> PathBuf {
        let path = dir.join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let (writer, _failures) = Writer::open_ledger(&path).expect("the Ledger opens");
        let drop = format!("DROP TABLE {table}");
        writer
            .run(|pool| async move {
                sqlx::query("PRAGMA foreign_keys = OFF")
                    .execute(&pool)
                    .await?;
                sqlx::query(&drop).execute(&pool).await?;
                Ok(())
            })
            .expect("the table drops");
        writer.close().expect("the writer closes");
        path
    }

    /// A write's dry run loads only the stores its domain's ports hold (#1783): `add_tag` with
    /// no Bills, `edit_payee` with no Budgets and `add_category` with no Tags each still ask.
    #[sqlx::test]
    async fn a_preview_loads_only_the_stores_its_domains_ports_hold() {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        messages();

        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = sample_without(dir.path(), "bill_plans");
        let add_tag = tools
            .preview(
                "add_tag",
                json!({ "name": "holiday" }),
                &path,
                "Claude Code",
            )
            .await;
        assert_eq!(
            add_tag,
            Ok(Some("Add Tag holiday in sample.pldb?".to_string()))
        );

        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = sample_without(dir.path(), "budgets");
        let coles = listed(&tools, &path, "list_payees", "payees", "Coles").await;
        let edit_payee = tools
            .preview(
                "edit_payee",
                json!({ "id": coles["id"], "name": "Coles Central" }),
                &path,
                "Claude Code",
            )
            .await;
        assert_eq!(
            edit_payee,
            Ok(Some(
                "Rename Payee Coles to Coles Central in sample.pldb?".to_string()
            ))
        );

        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = sample_without(dir.path(), "tags");
        let food = listed(&tools, &path, "list_categories", "categories", "Food").await;
        let add_category = tools
            .preview(
                "add_category",
                json!({ "name": "Takeaway", "parent_id": food["id"] }),
                &path,
                "Claude Code",
            )
            .await;
        assert!(
            matches!(&add_category, Ok(Some(question)) if question.contains("Takeaway")),
            "{add_category:?}"
        );
    }

    /// The server's per-request read of the Open Ledger's Permission (ADR-0076): matched by name
    /// key, none for a name the Ledger gives none, and a change committed between two reads is
    /// what the second reads.
    #[sqlx::test]
    async fn the_permission_read_finds_a_name_by_its_key_and_sees_each_commit() {
        use lib_assistant::{Access, Approval};

        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound(Clock::fixed(today()));

        let claude = tools
            .permission(" claude code ", &path)
            .await
            .expect("the Ledger reads")
            .expect("the Sample Ledger gives Claude Code a Permission");
        assert_eq!(claude.name, "Claude Code");
        assert_eq!(claude.levels.get("tags"), Access::Read);
        assert_eq!(claude.approve, Approval::Ask);
        assert_eq!(
            tools.permission("Stranger", &path).await,
            Ok(None),
            "a name the Ledger gives none"
        );

        let (writer, _failures) = Writer::open_ledger(&path).expect("the Ledger opens");
        writer
            .run(|pool| async move {
                sqlx::query("UPDATE assistant_permissions SET approve = 'auto'")
                    .execute(&pool)
                    .await?;
                Ok(())
            })
            .expect("the Permission changes");
        writer.close().expect("the writer closes");

        let changed = tools
            .permission("Claude Code", &path)
            .await
            .expect("the Ledger reads")
            .expect("still a Permission");
        assert_eq!(changed.approve, Approval::Auto, "the next read sees it");
    }

    #[tokio::test]
    async fn a_permission_read_of_a_ledger_that_wont_read_is_failed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let tools = AssistantTools::bound(Clock::fixed(today()));

        assert_eq!(
            tools
                .permission("Claude Code", &dir.path().join("missing.pldb"))
                .await,
            Err(ToolFailure::Failed)
        );
    }
}
