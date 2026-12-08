//! The Budgets' Assistant Tools (ADR-0069): `budget_month`, one Budget's figures for one month, the
//! default Budget when none is named, and the write tool `set_monthly_limit` (ADR-0072), which
//! wraps the [`SetMonthlyLimit`] Interactor the Categories' Add and Edit Dialogs run. The figures
//! are [`period_figures`], the one query every Budgets surface reads, so an Assistant's agree with
//! the screen. Transport-free: the types derive `serde` and `schemars` and the descriptors are
//! `lib-viper`'s, so `lib-database` binds the read to its read snapshot and the write to
//! `LedgerPorts`, and `lib-mcp` serves them without this crate knowing either.
//!
//! An argument the tool refuses (an id or a month that doesn't read) is refused as it decodes,
//! through `serde`'s `try_from`, so it reaches the model as a tool error carrying the bad-arguments
//! Message. An id that reads but names no Budget answers with a null `budget`, as an id that names
//! no row matches nothing in the Transactions' tools.

use lib_core::{BudgetId, CategoryId, Date, Money, Period};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use lib_viper::assistant::{AssistantTool, AssistantWrite, Change, Patch, Repeat, Wording};

use crate::protocols::SharedPorts;
use crate::{
    Budget, BudgetReads, BudgetRepository, Budgets, CategoryFigures, Error, Result,
    SetMonthlyLimit, msg, period_figures,
};

/// The key an Assistant's access to the Budgets is set by (ADR-0070).
pub const DOMAIN: &str = "budgets";

const BUDGET_MONTH: &str = "budget_month";

const BUDGET_MONTH_DESCRIPTION: &str = "Gives one Budget's figures for one calendar month \
     (`month`, YYYY-MM), as the Budgets page's Progress tab shows them. Name the Budget by \
     `budget_id`, or leave it out for the default Budget. `budget` is null when no such Budget \
     exists. Every amount is a decimal string in the Budget's one `unit`. Each of `categories` is \
     a Category the Budget limits or spent in that month: `budget` is its Budget Amount plus what \
     carried in from earlier months (`carried_in`), `spent` is positive when money went out, \
     `known_costs` are the open Bills still to come, and `remaining` is `budget` minus `spent` \
     minus `known_costs`, null when the Category has no Budget Amount that month. A parent \
     Category is a rollup (`is_parent`) of its budgeted children. `totals` sums the budgeted \
     Categories, with the spending on Categories without a Budget Amount apart. Category ids are \
     the ones the Categories tools list.";

/// What the Budgets' tool reads: the Budgets, the read ports their figures take, and the Clock's
/// day, which the binder hands in so no handler builds a Clock (ADR-0069).
pub trait AssistantReads {
    fn budgets(&self) -> &dyn BudgetRepository;

    fn reads(&self) -> &dyn BudgetReads;

    /// The Clock's day as the Client reads it.
    fn today(&self) -> Date;
}

const SET_MONTHLY_LIMIT: &str = "set_monthly_limit";

const SET_MONTHLY_LIMIT_DESCRIPTION: &str = "Sets one Category's monthly Budget Amount, from this \
     month onward, in a Budget named by `budget_id` or the default Budget when it is left out. \
     `category_id` is an expense Category with no subcategories, from `list_categories`. \
     `amount` is a decimal string in the Budget's one unit, such as \"610.00\", or `null` to stop \
     budgeting the Category from this month. A negative amount, an archived Budget and a closed \
     month are refused. Makes one change; returns the Category's Budget Amount this month, with \
     `changed: false` when it was already that.";

/// What the Budgets' write tool reads and writes: the Budgets ports the Budgets page and its
/// Dialogs share, and the Clock's day, which the binder hands in so no handler builds a Clock
/// (ADR-0069).
pub trait AssistantWrites {
    fn ports(&self) -> SharedPorts;

    /// The Clock's day as the Client reads it.
    fn today(&self) -> Date;
}

/// The Budgets' write tool.
pub fn write_tools() -> Vec<AssistantWrite<dyn AssistantWrites>> {
    vec![AssistantWrite::new(
        SET_MONTHLY_LIMIT,
        SET_MONTHLY_LIMIT_DESCRIPTION,
        DOMAIN,
        Repeat::Idempotent,
        set_monthly_limit,
        refusal_text,
    )]
}

/// The Budgets' tool, over the Budgets' reads.
pub fn tools() -> Vec<AssistantTool<dyn AssistantReads>> {
    vec![AssistantTool::read(
        BUDGET_MONTH,
        BUDGET_MONTH_DESCRIPTION,
        DOMAIN,
        budget_month,
    )]
}

/// Why `budget_month`'s arguments are refused; reaches the model as the decoder's detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// `month` isn't a calendar month such as `2026-03`.
    #[error("`month` isn't a calendar month such as \"2026-03\"")]
    NotAMonth,
}

/// `budget_month`'s arguments as an Assistant sends them: the schema it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetMonthArguments {
    /// The Budget's id from the Budgets page; the default Budget when left out.
    #[schemars(with = "Option<String>")]
    #[serde(default)]
    pub budget_id: Option<BudgetId>,
    /// The calendar month, `YYYY-MM`.
    pub month: String,
}

/// `budget_month`'s arguments, checked: a month that doesn't read is refused as it decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BudgetMonthArguments")]
pub struct BudgetMonthInput {
    budget_id: Option<BudgetId>,
    month: Period,
}

impl TryFrom<BudgetMonthArguments> for BudgetMonthInput {
    type Error = Refused;

    fn try_from(arguments: BudgetMonthArguments) -> Result<Self, Refused> {
        let (year, month) = arguments.month.split_once('-').ok_or(Refused::NotAMonth)?;
        let (year, month): (i32, u8) = (
            year.parse().map_err(|_| Refused::NotAMonth)?,
            month.parse().map_err(|_| Refused::NotAMonth)?,
        );
        let first = Date::new(year, month, 1).ok_or(Refused::NotAMonth)?;
        Ok(Self {
            budget_id: arguments.budget_id,
            month: Period::of(first),
        })
    }
}

/// Shown as the arguments it decodes from, so the schema is the one a call is read by.
impl JsonSchema for BudgetMonthInput {
    fn schema_name() -> Cow<'static, str> {
        BudgetMonthArguments::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        BudgetMonthArguments::json_schema(generator)
    }
}

/// A Unit as an Assistant reads it: only its id and code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantUnit {
    pub id: String,
    /// The Unit's code, such as `AUD`, which every amount of the Budget is read in.
    pub code: String,
}

/// The Budget the figures are of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantBudget {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_archived: bool,
    /// The one Unit the Budget is locked to.
    pub unit: AssistantUnit,
}

/// One Budget's figures for one month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BudgetMonth {
    /// `YYYY-MM`.
    pub month: String,
    /// Null when no Budget has the id asked for, or none is the default.
    pub budget: Option<AssistantBudget>,
    /// Null when `budget` is.
    pub totals: Option<MonthTotals>,
    /// In the Categories' tree order, parents before their children; empty when `budget` is null.
    pub categories: Vec<CategoryMonth>,
}

/// The month's sums over the Budget's budgeted Categories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MonthTotals {
    /// Budget Amounts plus what carried in.
    pub budget: String,
    pub carried_in: String,
    pub spent: String,
    /// The open Bills still to come on budgeted Categories.
    pub known_costs: String,
    /// `budget` minus `spent` minus `known_costs`; negative when the month is over.
    pub remaining: String,
    /// Spent on Categories with no Budget Amount this month.
    pub unbudgeted_spent: String,
    pub unbudgeted_known_costs: String,
    /// Categories whose spending is over their budget.
    pub over_count: usize,
}

/// One Category's row of the month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CategoryMonth {
    pub category_id: String,
    /// A rollup of its budgeted children rather than a Category with a Budget Amount of its own.
    pub is_parent: bool,
    /// The Budget Amount plus `carried_in`; null when the Category has no Budget Amount.
    pub budget: Option<String>,
    pub carried_in: String,
    pub spent: String,
    pub known_costs: String,
    /// `budget` minus `spent` minus `known_costs`; null with no `budget`.
    pub remaining: Option<String>,
    /// Spent is over `budget`.
    pub over: bool,
}

fn category_month(row: &CategoryFigures) -> CategoryMonth {
    CategoryMonth {
        category_id: row.category_id.to_string(),
        is_parent: row.is_parent,
        budget: row.budget.as_ref().map(ToString::to_string),
        carried_in: row.carried_in.to_string(),
        spent: row.spent.to_string(),
        known_costs: row.known.to_string(),
        remaining: row.left.as_ref().map(ToString::to_string),
        over: row.over,
    }
}

fn amount(money: &Money) -> String {
    money.to_string()
}

fn assistant_budget(budget: &Budget, reads: &dyn BudgetReads) -> AssistantBudget {
    AssistantBudget {
        id: budget.id.to_string(),
        name: budget.name.clone(),
        is_default: budget.is_default,
        is_archived: budget.is_archived(),
        unit: AssistantUnit {
            id: budget.unit.to_string(),
            code: reads.budget_unit_code(budget.unit).unwrap_or_default(),
        },
    }
}

/// The figures of Budget `budget_id`, or the default Budget, for the month, by [`period_figures`].
pub fn budget_month(reads: &dyn AssistantReads, input: BudgetMonthInput) -> BudgetMonth {
    let budgets = Budgets::from_stored(reads.budgets().budgets());
    let found = match input.budget_id {
        Some(id) => budgets.get(id),
        None => budgets.default_budget(),
    };
    let month = format!("{:04}-{:02}", input.month.year, input.month.month);
    let Some(budget) = found else {
        return BudgetMonth {
            month,
            budget: None,
            totals: None,
            categories: Vec::new(),
        };
    };
    let figures = period_figures(budget, reads.reads(), input.month, reads.today());
    BudgetMonth {
        month,
        budget: Some(assistant_budget(budget, reads.reads())),
        totals: Some(MonthTotals {
            budget: amount(&figures.budgeted),
            carried_in: amount(&figures.carried_in),
            spent: amount(&figures.spent),
            known_costs: amount(&figures.known),
            remaining: amount(&figures.left),
            unbudgeted_spent: amount(&figures.unbudgeted_spent),
            unbudgeted_known_costs: amount(&figures.unbudgeted_known),
            over_count: figures.over_count,
        }),
        categories: figures.rows.iter().map(category_month).collect(),
    }
}

/// `set_monthly_limit`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetMonthlyLimitArguments {
    /// The Budget's id from the Budgets page; the default Budget when left out.
    #[schemars(with = "Option<String>")]
    #[serde(default)]
    pub budget_id: Option<BudgetId>,
    /// The Category's id, from `list_categories`.
    #[schemars(with = "String")]
    pub category_id: CategoryId,
    /// The Budget Amount as a decimal string, or `null` to stop budgeting the Category. Required,
    /// so a call that forgets it never clears a limit.
    #[schemars(with = "Option<String>")]
    #[serde(deserialize_with = "required")]
    pub amount: Patch<String>,
}

/// Decodes a field that must be present, `null` included: `serde` hands an absent `Option`-shaped
/// field to its decoder as `null`, unless a `deserialize_with` stands between them.
fn required<'de, D>(deserializer: D) -> Result<Patch<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Patch::deserialize(deserializer)
}

/// A Category's Budget Amount this month, as an Assistant reads it after a write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantLimit {
    pub budget_id: String,
    pub category_id: String,
    /// The Budget Amount this month, null when the Category has none.
    pub amount: Option<String>,
}

/// Sets the Category's limit through [`SetMonthlyLimit`], as the Add and Edit category Dialogs do;
/// an amount it already has writes nothing (ADR-0072).
pub fn set_monthly_limit(
    ports: &dyn AssistantWrites,
    arguments: SetMonthlyLimitArguments,
    wording: Wording<'_>,
) -> Result<Change<AssistantLimit>> {
    let amount = match arguments.amount {
        Patch::Set(text) => Some(
            text.trim()
                .parse::<Money>()
                .map_err(|_| Error::InvalidAmount)?,
        ),
        Patch::Clear | Patch::Keep => None,
    };
    let today = ports.today();
    let shared = ports.ports();
    let mut ports = shared.borrow_mut();
    let budget_id = match arguments.budget_id {
        Some(id) => id,
        None => {
            Budgets::from_stored(ports.budgets().budgets())
                .default_budget()
                .ok_or(Error::NotFound)?
                .id
        }
    };
    let category = ports
        .reads()
        .budget_categories()
        .into_iter()
        .find(|category| category.id == arguments.category_id);
    let changed = {
        let split = ports.split_mut();
        SetMonthlyLimit {
            id: budget_id,
            category_id: arguments.category_id,
            amount: amount.clone(),
            today,
        }
        .run(split.reads, split.budgets)?
    };
    let name = category.map_or_else(String::new, |category| category.name);
    let (label, question) = match (changed, &amount) {
        (false, _) => (None, None),
        (true, Some(amount)) => {
            let amount = amount.to_string();
            (
                Some(msg::budgets_assistant_limit_set(
                    wording.assistant,
                    &name,
                    &amount,
                )),
                Some(msg::budgets_assistant_limit_set_question(
                    &name,
                    &amount,
                    wording.ledger,
                )),
            )
        }
        (true, None) => (
            Some(msg::budgets_assistant_limit_stopped(
                wording.assistant,
                &name,
            )),
            Some(msg::budgets_assistant_limit_stop_question(
                &name,
                wording.ledger,
            )),
        ),
    };
    let now = Budgets::from_stored(ports.budgets().budgets()).monthly_limit(
        budget_id,
        ports.reads(),
        arguments.category_id,
        today,
    );
    Ok(Change {
        row: AssistantLimit {
            budget_id: budget_id.to_string(),
            category_id: arguments.category_id.to_string(),
            amount: now.as_ref().map(ToString::to_string),
        },
        label,
        question,
    })
}

/// A write's refusal as the Assistant's model reads it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NotFound => msg::budgets_assistant_refusal_not_found(),
        other => crate::presenter::dialog_error_text(other),
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::assistant::ToolAccess;
    use serde_json::{Value, json};

    use super::*;
    use crate::fake::InMemoryPorts;

    struct Reads {
        ports: InMemoryPorts,
        today: Date,
    }

    impl AssistantReads for Reads {
        fn budgets(&self) -> &dyn BudgetRepository {
            &self.ports.budgets
        }

        fn reads(&self) -> &dyn BudgetReads {
            &self.ports.reads
        }

        fn today(&self) -> Date {
            self.today
        }
    }

    fn today() -> Date {
        Date::ymd(2026, 9, 21)
    }

    fn reads() -> Reads {
        Reads {
            ports: InMemoryPorts::sample(today()),
            today: today(),
        }
    }

    fn call(reads: &Reads, arguments: Value) -> Result<Value, lib_viper::Error> {
        tools()
            .first()
            .expect("the Budgets have a tool")
            .call(reads, arguments)
    }

    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::presenter::test_support as presenter;
    use lib_viper::assistant::WriteAnswer;

    const GROCERIES: CategoryId = CategoryId::seed(7);
    const FOOD: CategoryId = CategoryId::seed(6);

    /// The sample Budgets, read back through the handle a test keeps.
    struct Writes {
        ports: Rc<RefCell<InMemoryPorts>>,
        shared: SharedPorts,
    }

    impl AssistantWrites for Writes {
        fn ports(&self) -> SharedPorts {
            self.shared.clone()
        }

        fn today(&self) -> Date {
            presenter::today()
        }
    }

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    fn writes() -> Writes {
        let (ports, shared) = presenter::sample();
        Writes { ports, shared }
    }

    fn decoded(arguments: Value) -> SetMonthlyLimitArguments {
        serde_json::from_value(arguments).expect("set_monthly_limit's arguments decode")
    }

    fn limit(writes: &Writes, arguments: Value) -> Result<Change<AssistantLimit>> {
        set_monthly_limit(writes, decoded(arguments), CLAUDE)
    }

    fn money(text: &str) -> Money {
        text.parse().expect("an amount")
    }

    #[test]
    fn set_monthly_limit_sets_the_default_budgets_limit_and_labels_the_change() {
        let writes = writes();
        let before = writes.ports.borrow().budgets.clone();

        let change = limit(
            &writes,
            json!({ "category_id": GROCERIES.to_string(), "amount": "612.50" }),
        )
        .expect("Groceries is a leaf expense Category");

        assert_eq!(change.row.amount, Some(money("612.50").to_string()));
        assert_eq!(change.row.category_id, GROCERIES.to_string());
        assert_eq!(
            change.label.as_deref(),
            Some(
                format!(
                    "Claude Code set the budget for Groceries to {}",
                    money("612.50")
                )
                .as_str()
            )
        );
        assert_eq!(
            change.question,
            Some(format!(
                "Set the budget for Groceries to {} in home.pldb?",
                money("612.50")
            ))
        );
        assert_ne!(writes.ports.borrow().budgets, before);
    }

    #[test]
    fn set_monthly_limit_to_the_amount_it_already_has_writes_nothing_and_has_no_label() {
        let writes = writes();
        let args = json!({ "category_id": GROCERIES.to_string(), "amount": "612.50" });
        limit(&writes, args.clone()).expect("the first set");
        let before = writes.ports.borrow().budgets.clone();

        let again = limit(&writes, args).expect("the same amount");

        assert_eq!(again.label, None);
        assert_eq!(again.question, None);
        assert_eq!(again.row.amount, Some(money("612.50").to_string()));
        assert_eq!(writes.ports.borrow().budgets, before);
    }

    #[test]
    fn set_monthly_limit_with_a_null_amount_stops_budgeting_and_an_omitted_one_is_refused() {
        let writes = writes();
        limit(
            &writes,
            json!({ "category_id": GROCERIES.to_string(), "amount": "100" }),
        )
        .expect("set");

        let stopped = limit(
            &writes,
            json!({ "category_id": GROCERIES.to_string(), "amount": null }),
        )
        .expect("stopped");
        let omitted: Result<SetMonthlyLimitArguments, _> =
            serde_json::from_value(json!({ "category_id": GROCERIES.to_string() }));

        assert_eq!(stopped.row.amount, None);
        assert_eq!(
            stopped.label.as_deref(),
            Some("Claude Code stopped budgeting Groceries")
        );
        assert_eq!(
            stopped.question.as_deref(),
            Some("Stop budgeting Groceries in home.pldb?")
        );
        assert!(omitted.is_err(), "an omitted amount never clears a limit");
    }

    #[test]
    fn set_monthly_limit_refuses_what_the_dialog_refuses_and_writes_nothing() {
        let writes = writes();
        let before = writes.ports.borrow().budgets.clone();
        let call = |arguments| limit(&writes, arguments).expect_err("refused");

        let parent = call(json!({ "category_id": FOOD.to_string(), "amount": "10" }));
        let negative = call(json!({ "category_id": GROCERIES.to_string(), "amount": "-5" }));
        let text = call(json!({ "category_id": GROCERIES.to_string(), "amount": "lots" }));
        let no_budget = call(json!({
            "budget_id": BudgetId::new().to_string(),
            "category_id": GROCERIES.to_string(),
            "amount": "10"
        }));

        assert_eq!(parent, Error::NotAnExpenseLeaf);
        assert_eq!(negative, Error::NegativeAmount);
        assert_eq!(text, Error::InvalidAmount);
        assert_eq!(no_budget, Error::NotFound);
        assert_eq!(
            refusal_text(&no_budget),
            "No budget has this id, or the Ledger has no default budget. Call budget_month for a budget's id."
        );
        assert_eq!(writes.ports.borrow().budgets, before);
    }

    #[test]
    fn the_write_tool_is_set_monthly_limit_of_the_budgets_domain_answering_json() {
        let writes = writes();
        let writes: &dyn AssistantWrites = &writes;
        let tools = write_tools();

        let [tool] = tools.as_slice() else {
            panic!("one tool, found {}", tools.len());
        };
        let wrote = tool.call(
            writes,
            json!({ "category_id": GROCERIES.to_string(), "amount": "50" }),
            CLAUDE,
            &mut Vec::new(),
        );

        assert_eq!(
            (tool.name, tool.domain, tool.annotations.idempotent),
            ("set_monthly_limit", "budgets", Some(true))
        );
        assert!(!tool.annotations.read_only);
        let WriteAnswer::Wrote(row) = wrote else {
            panic!("the limit is written: {wrote:?}");
        };
        assert_eq!(row["changed"], json!(true));
    }

    #[test]
    fn the_tool_is_a_read_tool_of_the_budgets() {
        let tools = tools();
        let tool = tools.first().expect("a tool");

        assert_eq!(tool.name, "budget_month");
        assert_eq!(tool.domain, "budgets");
        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
    }

    #[test]
    fn with_no_budget_named_it_is_the_default_budgets_figures_as_the_screen_reads_them() {
        let reads = reads();
        let budgets = Budgets::from_stored(reads.ports.budgets.budgets());
        let default = budgets.default_budget().expect("the sample has a default");
        let month = Period::of(today());
        let screen = period_figures(default, &reads.ports.reads, month, today());

        let result = call(&reads, json!({ "month": "2026-09" })).expect("reads");

        assert_eq!(result["budget"]["id"], json!(default.id.to_string()));
        assert_eq!(result["month"], json!("2026-09"));
        assert_eq!(result["totals"]["spent"], json!(screen.spent.to_string()));
        assert_eq!(
            result["totals"]["budget"],
            json!(screen.budgeted.to_string())
        );
        assert_eq!(
            result["totals"]["remaining"],
            json!(screen.left.to_string())
        );
        let rows: Vec<(String, Option<String>, String, Option<String>)> = screen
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
        let read: Vec<(String, Option<String>, String, Option<String>)> = result["categories"]
            .as_array()
            .expect("a list")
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
        assert!(!rows.is_empty(), "the sample budgets something this month");
        assert_eq!(read, rows);
    }

    #[test]
    fn a_named_budget_is_the_one_read() {
        let reads = reads();
        let budget = reads.ports.budgets.budgets().remove(0);

        let result = call(
            &reads,
            json!({ "budget_id": budget.id.to_string(), "month": "2026-08" }),
        )
        .expect("reads");

        assert_eq!(result["budget"]["id"], json!(budget.id.to_string()));
        assert_eq!(result["budget"]["name"], json!(budget.name));
        assert_eq!(result["month"], json!("2026-08"));
    }

    #[test]
    fn an_id_that_names_no_budget_has_no_budget() {
        let reads = reads();

        let result = call(
            &reads,
            json!({ "budget_id": BudgetId::new().to_string(), "month": "2026-09" }),
        )
        .expect("reads");

        assert_eq!(result["budget"], Value::Null);
        assert_eq!(result["categories"], json!([]));
    }

    #[test]
    fn an_id_that_isnt_an_id_and_a_month_that_isnt_a_month_are_refused_as_they_decode() {
        let reads = reads();

        for arguments in [
            json!({ "budget_id": "Groceries", "month": "2026-09" }),
            json!({ "month": "September" }),
            json!({ "month": "2026-13" }),
            json!({}),
        ] {
            let error = call(&reads, arguments.clone()).expect_err("refused");

            assert!(
                matches!(error, lib_viper::Error::ToolJson(_)),
                "{arguments}"
            );
        }
    }
}
