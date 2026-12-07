//! The Budgets' Assistant Tool (ADR-0069): `budget_month`, one Budget's figures for one month, the
//! default Budget when none is named. The figures are [`period_figures`], the one query every
//! Budgets surface reads, so an Assistant's agree with the screen. Transport-free: the types derive
//! `serde` and `schemars` and the descriptor is `lib-viper`'s, so `lib-database` binds it to its
//! read snapshot and `lib-mcp` serves it without this crate knowing either.
//!
//! An argument the tool refuses (an id or a month that doesn't read) is refused as it decodes,
//! through `serde`'s `try_from`, so it reaches the model as a tool error carrying the bad-arguments
//! Message. An id that reads but names no Budget answers with a null `budget`, as an id that names
//! no row matches nothing in the Transactions' tools.

use lib_core::{BudgetId, Date, Money, Period};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use lib_viper::assistant::AssistantTool;

use crate::{Budget, BudgetReads, BudgetRepository, Budgets, CategoryFigures, period_figures};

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
