//! The Assistant Tools, bound (ADR-0071): every domain's `assistant.rs` bound to one read
//! [`Snapshot`] and erased into one list, [`AssistantTools`], which a bin hands to `lib-mcp` to
//! serve and to `lib-assistant` as the domains with tools.
//!
//! The write tools are bound to [`LedgerPorts`] instead (ADR-0074): `lib-mcp` sends an approved
//! write to its Client's main thread, which runs it there through [`AssistantTools::write`] as one
//! input with one commit, so the merge, the Interactor and the commit see the same rows.
//!
//! The MCP server's handlers run on tokio workers, while the stores the Clients hold are `Rc` and
//! live on the UI thread, so a call never reaches them (ADR-0068). Instead each call, inside one
//! `spawn_blocking`, opens a read-only connection on the Ledger file its Client has open, loads the
//! rows of the domains with tools through each adapter's own `read`, holds them in the same
//! in-memory stores the tests use and answers the domain crates' existing read ports from them.
//! The handler runs there and only its JSON leaves the thread. Loading afresh per call means an
//! Assistant sees every committed write with no cache to invalidate; it never sees one still in
//! the writer's open transaction.
//!
//! A new domain's tools join by adding its rows to [`Snapshot`] and its `tools()` to
//! [`AssistantTools::bound`], bound to those rows.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lib_accounts::fake::{InMemoryAccountInstitutions, InMemoryAccountUnits, InMemoryAccounts};
use lib_accounts::{Account, AccountInstitutions, AccountRepository, AccountUnits};
use lib_bills::fake::{InMemoryBillReads, InMemoryBillUnits, InMemoryBills};
use lib_budgets::fake::{InMemoryBudgetReads, InMemoryBudgets};
use lib_categories::fake::InMemoryCategories;
use lib_categories::{Category, CategoryRepository};
use lib_core::{Clock, Date};
use lib_payees::fake::InMemoryPayees;
use lib_payees::{Payee, PayeeRepository};
use lib_tags::fake::InMemoryTags;
use lib_tags::{Tag, TagRepository};
use lib_toast::Notify;
use lib_transactions::TransactionsPorts;
use lib_transactions::fake::{InMemoryPorts, InMemoryTransactionReads, InMemoryTransactions};
use lib_viper::assistant::{
    AssistantTool, AssistantToolbox, AssistantWrite, ToolCall, ToolDescriptor, ToolFailure,
    WriteAnswer,
};
use serde_json::Value;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use crate::adapter::{
    accounts, bills, budgets, categories, institutions, payees, tags, transactions, units,
};
use crate::{Error, LedgerPorts, Result};
use lib_units::UnitRow;

/// The rows of every domain with Assistant Tools, read from a Ledger file for one call, and the
/// Clock's day the call was made on. Its fields are private: only [`AssistantTools::call`] builds
/// one, so a bound tool runs on nothing else.
pub struct Snapshot {
    tags: InMemoryTags,
    categories: InMemoryCategories,
    payees: InMemoryPayees,
    accounts: InMemoryAccounts,
    /// The Institutions as the Accounts read them, through the stores' own conversion.
    institutions: InMemoryAccountInstitutions,
    /// The Units and the base Unit as the Accounts read them.
    units: InMemoryAccountUnits,
    /// The Transactions with the Accounts, Categories, Payees, Tags and Units they name, as the
    /// Transactions page reads them.
    transactions: InMemoryPorts,
    /// The Budgets with the rows their figures read.
    budgets: lib_budgets::fake::InMemoryPorts,
    /// The Bill Plans and Schedule, the Splits paid entries are matched to, and the Units.
    bills: BillRows,
    today: Date,
}

/// The Bills' rows as `lib-bills`' Assistant Tool reads them.
struct BillRows {
    bills: InMemoryBills,
    /// The Splits the Paid entries name.
    reads: InMemoryBillReads,
    units: InMemoryBillUnits,
}

/// The other domains' rows as the Budgets' figures read them, through the stores' own
/// conversions.
fn budget_reads(
    account_rows: &[Account],
    category_rows: &[Category],
    payee_rows: &[Payee],
    transaction_rows: &[lib_transactions::Transaction],
    plans: &[lib_bills::BillPlan],
    entries: &[lib_bills::BillScheduleEntry],
    unit_rows: &[UnitRow],
) -> InMemoryBudgetReads {
    InMemoryBudgetReads {
        categories: categories::category_refs(category_rows),
        accounts: accounts::account_refs(account_rows),
        splits: transactions::budget_splits(transaction_rows, Date::MIN, Date::MAX),
        open_bills: bills::budget_open_bills(plans, entries),
        active_bill_plans: bills::budget_bill_plans(plans),
        unit_codes: unit_rows
            .iter()
            .map(|unit| (unit.id, unit.code.clone()))
            .collect(),
        payee_names: payee_rows
            .iter()
            .map(|payee| (payee.id, payee.name.clone()))
            .collect(),
    }
}

/// The Bills' rows, with the Splits their Paid entries are matched to among `transaction_rows`.
fn bill_rows(
    plans: Vec<lib_bills::BillPlan>,
    entries: Vec<lib_bills::BillScheduleEntry>,
    transaction_rows: &[lib_transactions::Transaction],
    unit_rows: &[UnitRow],
    base_unit: Option<lib_core::UnitId>,
) -> BillRows {
    let splits = entries
        .iter()
        .filter_map(|entry| match entry.resolution {
            lib_bills::Resolution::Paid(split) => transactions::paid_split(transaction_rows, split),
            _ => None,
        })
        .collect();
    BillRows {
        bills: InMemoryBills { plans, entries },
        reads: InMemoryBillReads {
            splits,
            ..InMemoryBillReads::default()
        },
        units: InMemoryBillUnits {
            codes: unit_rows
                .iter()
                .map(|unit| (unit.id, unit.code.clone()))
                .collect(),
            base: base_unit,
        },
    }
}

/// The other domains' rows as the Transactions read them, through the stores' own conversions.
fn transaction_reads(
    account_rows: &[Account],
    category_rows: &[Category],
    payee_rows: &[Payee],
    tag_rows: &[Tag],
    unit_rows: &[UnitRow],
) -> InMemoryTransactionReads {
    InMemoryTransactionReads {
        accounts: accounts::account_refs(account_rows),
        categories: categories::category_refs(category_rows),
        payees: payees::payee_refs(payee_rows),
        tags: tags::transaction_tags(tag_rows),
        units: units::unit_refs(unit_rows),
    }
}

impl Snapshot {
    /// Reads every tool domain's rows from the Ledger file at `path`, through a read-only
    /// connection of its own, beside the writer's (ADR-0068), for a call made on `today`.
    async fn read(path: &Path, today: Date) -> Result<Self> {
        let mut conn = SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            .connect()
            .await?;
        let tag_rows = tags::read(&mut conn).await?;
        let account_rows = accounts::read(&mut conn).await?;
        let institution_rows = institutions::read(&mut conn).await?;
        let unit_rows = units::read(&mut conn).await?;
        let category_rows = categories::read(&mut conn).await?;
        let payee_rows = payees::read(&mut conn).await?;
        let transaction_rows = transactions::read(&mut conn).await?;
        let budget_rows = budgets::read(&mut conn).await?;
        let (plans, entries) = bills::read(&mut conn).await?;
        conn.close().await?;
        let budget_reads = budget_reads(
            &account_rows,
            &category_rows,
            &payee_rows,
            &transaction_rows,
            &plans,
            &entries,
            &unit_rows.units,
        );
        let bills = bill_rows(
            plans,
            entries,
            &transaction_rows,
            &unit_rows.units,
            units::held_base_unit(&unit_rows.units, unit_rows.base_unit),
        );
        Ok(Self {
            budgets: lib_budgets::fake::InMemoryPorts {
                budgets: InMemoryBudgets {
                    budgets: budget_rows,
                },
                reads: budget_reads,
            },
            bills,
            transactions: InMemoryPorts {
                transactions: InMemoryTransactions {
                    transactions: transaction_rows,
                },
                reads: transaction_reads(
                    &account_rows,
                    &category_rows,
                    &payee_rows,
                    &tag_rows,
                    &unit_rows.units,
                ),
            },
            tags: InMemoryTags { tags: tag_rows },
            categories: InMemoryCategories {
                categories: category_rows,
            },
            payees: InMemoryPayees { payees: payee_rows },
            accounts: InMemoryAccounts {
                accounts: account_rows,
            },
            institutions: InMemoryAccountInstitutions {
                institutions: institutions::account_institutions(&institution_rows),
            },
            units: InMemoryAccountUnits {
                units: units::unit_refs(&unit_rows.units),
                base: units::held_base_unit(&unit_rows.units, unit_rows.base_unit),
            },
            today,
        })
    }

    /// The tool domains' rows of `fakes` on `today`, for a test to run a tool on the in-memory
    /// Sample Ledger.
    #[cfg(test)]
    fn of(fakes: &crate::FakeStores, today: Date) -> Self {
        let unit_rows = &fakes.units.units.units;
        let transaction_rows = &fakes.transactions.transactions;
        let (plans, entries) = (&fakes.bills.plans, &fakes.bills.entries);
        Self {
            budgets: lib_budgets::fake::InMemoryPorts {
                budgets: fakes.budgets.clone(),
                reads: budget_reads(
                    &fakes.accounts.accounts.accounts,
                    &fakes.categories.categories,
                    &fakes.payees.payees.payees,
                    transaction_rows,
                    plans,
                    entries,
                    unit_rows,
                ),
            },
            bills: bill_rows(
                plans.clone(),
                entries.clone(),
                transaction_rows,
                unit_rows,
                units::held_base_unit(unit_rows, fakes.units.base_unit.0),
            ),
            transactions: InMemoryPorts {
                transactions: fakes.transactions.clone(),
                reads: transaction_reads(
                    &fakes.accounts.accounts.accounts,
                    &fakes.categories.categories,
                    &fakes.payees.payees.payees,
                    &fakes.tags.tags.tags,
                    unit_rows,
                ),
            },
            tags: fakes.tags.tags.clone(),
            categories: fakes.categories.clone(),
            payees: fakes.payees.payees.clone(),
            accounts: fakes.accounts.accounts.clone(),
            institutions: InMemoryAccountInstitutions {
                institutions: institutions::account_institutions(&fakes.institutions.institutions),
            },
            units: InMemoryAccountUnits {
                units: units::unit_refs(unit_rows),
                base: units::held_base_unit(unit_rows, fakes.units.base_unit.0),
            },
            today,
        }
    }

    fn tags(&self) -> &(dyn TagRepository + 'static) {
        &self.tags
    }

    fn categories(&self) -> &(dyn CategoryRepository + 'static) {
        &self.categories
    }

    fn payees(&self) -> &(dyn PayeeRepository + 'static) {
        &self.payees
    }

    fn accounts(&self) -> &(dyn lib_accounts::assistant::AssistantReads + 'static) {
        self
    }

    fn transactions(&self) -> &(dyn TransactionsPorts + 'static) {
        &self.transactions
    }

    fn budgets(&self) -> &(dyn lib_budgets::assistant::AssistantReads + 'static) {
        self
    }

    fn bills(&self) -> &(dyn lib_bills::assistant::AssistantReads + 'static) {
        self
    }
}

/// The Budgets' tool reads the Budgets with the rows their figures read, and the day.
impl lib_budgets::assistant::AssistantReads for Snapshot {
    fn budgets(&self) -> &dyn lib_budgets::BudgetRepository {
        &self.budgets.budgets
    }

    fn reads(&self) -> &dyn lib_budgets::BudgetReads {
        &self.budgets.reads
    }

    fn today(&self) -> Date {
        self.today
    }
}

/// The Bills' tool reads the Bills with the Splits their paid entries name, the Units, and the day.
impl lib_bills::assistant::AssistantReads for Snapshot {
    fn bills(&self) -> &dyn lib_bills::BillsRepository {
        &self.bills.bills
    }

    fn bill_transactions(&self) -> &dyn lib_bills::BillTransactions {
        &self.bills.reads
    }

    fn bill_units(&self) -> &dyn lib_bills::BillUnits {
        &self.bills.units
    }

    fn today(&self) -> Date {
        self.today
    }
}

/// The Accounts' tools read the Accounts with the Institutions and Units they name, and the day.
impl lib_accounts::assistant::AssistantReads for Snapshot {
    fn accounts(&self) -> &dyn AccountRepository {
        &self.accounts
    }

    fn institutions(&self) -> &dyn AccountInstitutions {
        &self.institutions
    }

    fn units(&self) -> &dyn AccountUnits {
        &self.units
    }

    fn today(&self) -> Date {
        self.today
    }
}

/// What the write tools run over for one call: the Open Ledger's ports they borrow, shared out of
/// [`LedgerPorts`] (so a write lands in the same stores and commit as the Dialogs'), and the day
/// the Clock reads, which no handler may build a Clock to find (ADR-0069). Owned, so a tool bound
/// to it is `'static`.
pub(crate) struct WriteHost {
    pub(crate) tags: lib_tags::SharedPorts,
    pub(crate) payees: lib_payees::SharedPorts,
    pub(crate) categories: lib_categories::SharedCategories,
    pub(crate) category_save: lib_categories::SharedSavePorts,
    pub(crate) budgets: lib_budgets::SharedPorts,
    pub(crate) bills: lib_bills::SharedPorts,
    pub(crate) today: Date,
}

impl WriteHost {
    fn tags(&self) -> &RefCell<dyn lib_tags::TagsPorts> {
        &self.tags
    }

    fn payees(&self) -> &RefCell<dyn lib_payees::PayeesPorts> {
        &self.payees
    }

    fn categories_writes(&self) -> &(dyn lib_categories::assistant::AssistantWrites + 'static) {
        self
    }

    fn budgets_writes(&self) -> &(dyn lib_budgets::assistant::AssistantWrites + 'static) {
        self
    }

    fn bills_writes(&self) -> &(dyn lib_bills::assistant::AssistantWrites + 'static) {
        self
    }
}

impl lib_bills::assistant::AssistantWrites for WriteHost {
    fn ports(&self) -> lib_bills::SharedPorts {
        self.bills.clone()
    }

    fn today(&self) -> Date {
        self.today
    }
}

impl lib_categories::assistant::AssistantWrites for WriteHost {
    fn categories(&self) -> lib_categories::SharedCategories {
        self.categories.clone()
    }

    fn save_ports(&self) -> lib_categories::SharedSavePorts {
        self.category_save.clone()
    }

    fn today(&self) -> Date {
        self.today
    }
}

impl lib_budgets::assistant::AssistantWrites for WriteHost {
    fn ports(&self) -> lib_budgets::SharedPorts {
        self.budgets.clone()
    }

    fn today(&self) -> Date {
        self.today
    }
}

/// Every Assistant Tool: the read tools bound to the read snapshot, with the Clock a call reads its
/// day from, and the write tools bound to `LedgerPorts`. Cheap to clone, and `Send` and `Sync`, so
/// the server holds it across its workers; only the Client's main thread runs a write.
#[derive(Debug, Clone)]
pub struct AssistantTools {
    tools: Arc<[AssistantTool<Snapshot>]>,
    writes: Arc<[AssistantWrite<WriteHost>]>,
    /// Every tool's descriptor, each domain's writes after its reads.
    descriptors: Arc<[ToolDescriptor]>,
    clock: Clock,
}

impl AssistantTools {
    /// Every domain's `assistant.rs`, bound, reading Today from `clock`, the one the Client
    /// already builds (ADR-0069).
    pub fn bound(clock: Clock) -> Self {
        let accounts = lib_accounts::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::accounts));
        let tags = lib_tags::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::tags));
        let categories = lib_categories::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::categories));
        let payees = lib_payees::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::payees));
        let transactions = lib_transactions::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::transactions));
        let budgets = lib_budgets::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::budgets));
        let bills = lib_bills::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::bills));
        let tools: Arc<[AssistantTool<Snapshot>]> = accounts
            .chain(categories)
            .chain(payees)
            .chain(tags)
            .chain(transactions)
            .chain(budgets)
            .chain(bills)
            .collect();
        let writes: Arc<[AssistantWrite<WriteHost>]> = lib_tags::assistant::write_tools()
            .into_iter()
            .map(|tool| tool.bind(WriteHost::tags))
            .chain(
                lib_payees::assistant::write_tools()
                    .into_iter()
                    .map(|tool| tool.bind(WriteHost::payees)),
            )
            .chain(
                lib_categories::assistant::write_tools()
                    .into_iter()
                    .map(|tool| tool.bind(WriteHost::categories_writes)),
            )
            .chain(
                lib_budgets::assistant::write_tools()
                    .into_iter()
                    .map(|tool| tool.bind(WriteHost::budgets_writes)),
            )
            .chain(
                lib_bills::assistant::write_tools()
                    .into_iter()
                    .map(|tool| tool.bind(WriteHost::bills_writes)),
            )
            .collect();
        let mut descriptors: Vec<ToolDescriptor> =
            tools.iter().map(AssistantTool::descriptor).collect();
        for write in writes.iter() {
            let after = descriptors
                .iter()
                .rposition(|tool| tool.domain == write.domain)
                .map_or(descriptors.len(), |at| at + 1);
            descriptors.insert(after, write.descriptor());
        }
        Self {
            tools,
            writes,
            descriptors: descriptors.into(),
            clock,
        }
    }

    /// Runs the write tool `name` on an Assistant's `arguments` over `ports`, the Open Ledger's,
    /// for the Assistant named `assistant`, raising a change's `Notice::Changed` and Info Toast on
    /// `notify` (ADR-0074). Call it on the Client's main thread inside one input, whose commit
    /// writes the change.
    #[tracing::instrument(name = "Run an Assistant write", level = "debug", skip_all)]
    pub fn write(
        &self,
        ports: &LedgerPorts,
        name: &str,
        arguments: Value,
        assistant: &str,
        notify: &mut dyn Notify,
    ) -> WriteAnswer {
        let Some(tool) = self.writes.iter().find(|tool| tool.name == name) else {
            return WriteAnswer::Failed(ToolFailure::UnknownTool);
        };
        tracing::debug!(tool = tool.name, "Assistant write called");
        tool.call(
            &ports.assistant_writes(self.clock.today()),
            arguments,
            assistant,
            notify,
        )
    }

    /// The bound tools themselves, for the registry test and the page's domain list. The
    /// descriptors `tools/list` answers come from [`AssistantToolbox::tools`].
    pub fn tools(&self) -> &[AssistantTool<Snapshot>] {
        &self.tools
    }

    /// Runs the tool `name` on an Assistant's `arguments` against the Ledger file at `ledger`, the
    /// one its Client has open, returning the tool's result as JSON. Call it on a tokio runtime:
    /// the read and the handler run in one blocking task.
    ///
    /// # Errors
    /// Returns [`Error::NoLedgerOpen`] with no Ledger open, [`Error::UnknownAssistantTool`] for a
    /// name not on the list, [`Error::AssistantTool`] for arguments the tool's input refuses,
    /// [`Error::Sqlx`] if the file can't be read, or [`Error::SnapshotStopped`] if the task
    /// stops.
    #[tracing::instrument(name = "Run an Assistant tool", level = "debug", skip_all)]
    pub async fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> Result<Value> {
        let ledger: PathBuf = ledger.ok_or(Error::NoLedgerOpen)?.to_path_buf();
        let tool = self
            .tools
            .iter()
            .find(|tool| tool.name == name)
            .ok_or_else(|| Error::UnknownAssistantTool(name.to_string()))?
            .clone();
        tracing::debug!(tool = tool.name, "Assistant tool called");
        let today = self.clock.today();
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let snapshot = runtime.block_on(Snapshot::read(&ledger, today))?;
            Ok(tool.call(&snapshot, arguments)?)
        })
        .await?
    }
}

/// How the transport reaches the tools (ADR-0071): each failure becomes the [`ToolFailure`] the
/// Assistant is told, and a failure the Assistant can't correct is logged here, at `error`.
impl AssistantToolbox for AssistantTools {
    fn tools(&self) -> Vec<ToolDescriptor> {
        self.descriptors.to_vec()
    }

    fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> ToolCall {
        let tools = self.clone();
        let name = name.to_owned();
        let ledger = ledger.map(Path::to_path_buf);
        ToolCall::new(async move {
            AssistantTools::call(&tools, &name, arguments, ledger.as_deref())
                .await
                .map_err(|error| failure(&name, error))
        })
    }
}

/// The [`ToolFailure`] an Assistant is told for `error`, from the tool `name`.
fn failure(name: &str, error: Error) -> ToolFailure {
    match error {
        Error::NoLedgerOpen => ToolFailure::NoLedgerOpen,
        Error::UnknownAssistantTool(_) => ToolFailure::UnknownTool,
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
    use lib_core::{Money, TagId, UnitId};
    use serde_json::json;

    use super::*;
    use crate::{FakeStores, Writer, seed};

    fn today() -> Date {
        Date::ymd(2026, 3, 15)
    }

    fn list_tags(tools: &AssistantTools) -> &AssistantTool<Snapshot> {
        tool(tools, "list_tags")
    }

    fn tool<'a>(tools: &'a AssistantTools, name: &str) -> &'a AssistantTool<Snapshot> {
        tools
            .tools()
            .iter()
            .find(|tool| tool.name == name)
            .expect("the tool is bound")
    }

    /// The Sample Ledger's tool results for `name`, called with no arguments.
    fn over_the_sample(name: &str) -> Value {
        let tools = AssistantTools::bound(Clock::fixed(today()));
        tool(&tools, name)
            .call(
                &Snapshot::of(&FakeStores::sample(today()), today()),
                json!({}),
            )
            .expect("no arguments")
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
            .call(
                &Snapshot::of(&FakeStores::sample(today()), today()),
                arguments,
            )
            .expect("the arguments decode")
    }

    /// The Sample Ledger's Transactions newest first, with their Units as the page reads them.
    fn sample_transactions() -> (InMemoryPorts, Vec<lib_transactions::Transaction>) {
        let snapshot = Snapshot::of(&FakeStores::sample(today()), today());
        let mut transactions = snapshot.transactions.transactions.transactions.clone();
        transactions.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
        (snapshot.transactions, transactions)
    }

    #[test]
    fn search_transactions_over_the_sample_agrees_with_the_pages_query() {
        let (ports, transactions) = sample_transactions();
        let food = ports
            .reads
            .categories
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
        let fakes = FakeStores::sample(today());
        let snapshot = Snapshot::of(&fakes, today());
        let budgets = lib_budgets::Budgets::from_stored(snapshot.budgets.budgets.budgets.clone());
        let default = budgets
            .default_budget()
            .expect("the sample has a default Budget");
        let month = lib_core::Period::of(today());
        let screen = lib_budgets::period_figures(default, &snapshot.budgets.reads, month, today());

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
        let tools = AssistantTools::bound(Clock::fixed(today()));
        let snapshot = Snapshot::of(&FakeStores::sample(today()), today());

        let result = list_tags(&tools)
            .call(&snapshot, json!({}))
            .expect("no arguments");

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
            assert!(!tool.domain.is_empty(), "{tool:?}");
            assert!(tool.annotations.read_only, "{tool:?}");
        }
    }

    #[tokio::test]
    async fn a_call_with_no_ledger_open_is_refused_as_such() {
        let error = AssistantTools::bound(Clock::fixed(today()))
            .call("list_tags", json!({}), None)
            .await
            .expect_err("no Ledger is open");

        assert_eq!(error, Error::NoLedgerOpen);
    }

    #[tokio::test]
    async fn a_call_to_a_tool_not_on_the_list_is_an_unknown_tool() {
        let dir = tempfile::tempdir().expect("a temporary directory");

        let error = AssistantTools::bound(Clock::fixed(today()))
            .call("drop_tables", json!({}), Some(&dir.path().join("x.pldb")))
            .await
            .expect_err("no such tool");

        assert_eq!(error, Error::UnknownAssistantTool("drop_tables".into()));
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
            let arguments = sample_arguments(tool.name);
            let from_file = tools
                .call(tool.name, arguments.clone(), Some(&path))
                .await
                .expect("the file reads");
            let in_memory = tool
                .call(
                    &Snapshot::of(&FakeStores::sample(today()), today()),
                    arguments,
                )
                .expect("the sample reads");

            assert_eq!(from_file, in_memory, "{}", tool.name);
        }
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
            .expect("the snapshot reads while the write is held");
        commit.send(()).expect("the writer waits to commit");
        held.join()
            .expect("the writer's caller finishes")
            .expect("the held write commits");
        let after = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the snapshot reads the committed write");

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
            .into_iter()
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

    /// Runs `name` over `ports` as the Shell does, then ends the input with the one commit.
    fn run_write(
        tools: &AssistantTools,
        ports: &LedgerPorts,
        name: &str,
        arguments: Value,
    ) -> (Value, Vec<lib_toast::Notice>) {
        let mut notices = Vec::new();
        let answer = tools.write(ports, name, arguments, "Claude Code", &mut notices);
        let WriteAnswer::Wrote(row) = answer else {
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
            &mut Vec::new(),
        );

        assert!(
            matches!(answer, WriteAnswer::Failed(ToolFailure::Refused(_))),
            "{answer:?}"
        );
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
                &mut notices,
            );

            let WriteAnswer::Wrote(row) = answer else {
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
                tools.write(&ports, name, json!({}), "Desk", &mut Vec::new()),
                WriteAnswer::Failed(ToolFailure::UnknownTool),
                "{name}"
            );
        }
    }
}
