//! The Bills' Assistant Tool (ADR-0069): `bills`, the Bill Schedule entries due within a date
//! range, each with its Bill Plan, Amount and status. The status is [`status`] on the Clock's day
//! and the Amount is [`amount`], the rules the Bills page reads, so an Assistant's agree with the
//! screen. Transport-free: the types derive `serde` and `schemars` and the descriptor is
//! `lib-viper`'s, so `lib-database` binds it to its read snapshot and `lib-mcp` serves it without
//! this crate knowing either.
//!
//! A range the tool refuses (reversed, or longer than about 5 years) is refused as the arguments
//! decode, through `serde`'s `try_from`, so it reaches the model as a tool error carrying the
//! bad-arguments Message, as an id that isn't an id does.

use std::borrow::Cow;

use lib_core::{BillPlanId, Date, TransactionId, UnitId};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{AssistantTool, AssistantWrite, Change, Repeat, Wording};

use crate::interactor::{MatchBill, SkipBill, UnskipBill};
use crate::{
    AmountKind, BillPlan, BillScheduleEntry, BillSplit, BillStatus, BillTransactions, BillUnits,
    BillsPorts, BillsRepository, EntryId, Error, PortsMut, Recurrence, Resolution, Result,
    SharedPorts, SplitRef, amount, get, msg, status,
};

/// The key an Assistant's access to the Bills is set by (ADR-0070).
pub const DOMAIN: &str = "bills";

/// The longest date range `bills` reads in one call: about 5 years, as months so a range over
/// leap days is measured as a person would.
pub const MAX_RANGE_MONTHS: i32 = 60;

const BILLS: &str = "bills";

const BILLS_DESCRIPTION: &str = "Lists the Bill Schedule entries due within a required date \
     range (`from` and `to`, inclusive, YYYY-MM-DD, at most 5 years), by due date, each with its \
     Bill Plan. `status` is as the Bills page shows it today: `upcoming` (unresolved, due in a \
     later month), `due` (unresolved, due this month), `overdue` (unresolved, due before today), \
     `paid` or `skipped`. `amount` is a positive decimal string in the Plan's Unit: what was paid \
     for a paid entry (null if its Transaction has gone), what was planned when it was skipped, \
     and the Plan's Planned Amount otherwise. A paid entry also has `paid_on`. Entries a Plan edit \
     replaced are left out. Ids are the ones the other tools list.";

const MATCH_BILL: &str = "match_bill";

const MATCH_BILL_DESCRIPTION: &str = "Matches an open Bill Schedule entry (named by its Bill \
     Plan's `plan.id` and its `due` date, from `bills`) to the Split that paid it (named by its \
     Transaction's `id` and the Split's `index`, from `search_transactions`), as the Match \
     existing transaction Dialog does. The Split must be an unmatched expense Split in the \
     Plan's Unit dated within a few days of the due date, or it is refused. Makes one change; \
     returns the entry as `bills` reads it, with `changed`.";

const SKIP_BILL: &str = "skip_bill";

const SKIP_BILL_DESCRIPTION: &str = "Skips an open Bill Schedule entry (named by its Bill \
     Plan's `plan.id` and its `due` date, from `bills`), leaving no Transaction; a one-shot \
     Plan's bill is cancelled. An entry already skipped is left as it is, with `changed: false`. \
     Undo it with `unskip_bill`. Makes one change; returns the entry as `bills` reads it.";

const UNSKIP_BILL: &str = "unskip_bill";

const UNSKIP_BILL_DESCRIPTION: &str = "Undoes a skip, returning a Bill Schedule entry (named by \
     its Bill Plan's `plan.id` and its `due` date, from `bills`) to the status its due date gives \
     it. An entry that isn't skipped and isn't paid is left as it is, with `changed: false`; a \
     paid one is refused. Makes one change; returns the entry as `bills` reads it.";

/// What the Bills' tool reads: the Bills, the Splits paid entries are matched to, the Units their
/// amounts are in, and the Clock's day, which the binder hands in so no handler builds a Clock
/// (ADR-0069).
pub trait AssistantReads {
    fn bills(&self) -> &dyn BillsRepository;

    fn bill_transactions(&self) -> &dyn BillTransactions;

    fn bill_units(&self) -> &dyn BillUnits;

    /// The Clock's day as the Client reads it.
    fn today(&self) -> Date;
}

/// The Bills' tool, over the Bills' reads.
pub fn tools() -> Vec<AssistantTool<dyn AssistantReads>> {
    vec![AssistantTool::read(BILLS, BILLS_DESCRIPTION, DOMAIN, bills)]
}

/// Why `bills`' range is refused; reaches the model as the decoder's detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The range's `from` is after its `to`.
    #[error("`from` is after `to`")]
    RangeReversed,
    /// The date range is longer than the tool reads in one call, about 5 years.
    #[error("the date range is longer than 5 years; ask for a shorter one")]
    RangeTooLong,
}

/// `bills`' arguments as an Assistant sends them: the schema it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BillsArguments {
    /// The earliest due date, inclusive, `YYYY-MM-DD`.
    #[schemars(with = "String")]
    pub from: Date,
    /// The latest due date, inclusive, `YYYY-MM-DD`, at most 5 years after `from`.
    #[schemars(with = "String")]
    pub to: Date,
}

/// `bills`' arguments, checked: a reversed range or one longer than about 5 years is refused as
/// it decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BillsArguments")]
pub struct BillsInput {
    from: Date,
    to: Date,
}

impl TryFrom<BillsArguments> for BillsInput {
    type Error = Refused;

    fn try_from(arguments: BillsArguments) -> Result<Self, Refused> {
        let BillsArguments { from, to } = arguments;
        if from > to {
            return Err(Refused::RangeReversed);
        }
        if to > from.add_months(MAX_RANGE_MONTHS) {
            return Err(Refused::RangeTooLong);
        }
        Ok(Self { from, to })
    }
}

/// Shown as the arguments it decodes from, so the schema is the one a call is read by.
impl JsonSchema for BillsInput {
    fn schema_name() -> Cow<'static, str> {
        BillsArguments::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        BillsArguments::json_schema(generator)
    }
}

/// A Bill Schedule entry's status as a stable token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssistantStatus {
    Upcoming,
    Due,
    Overdue,
    Paid,
    Skipped,
}

impl From<BillStatus> for AssistantStatus {
    fn from(status: BillStatus) -> Self {
        match status {
            BillStatus::Upcoming => Self::Upcoming,
            BillStatus::Due => Self::Due,
            BillStatus::Overdue => Self::Overdue,
            BillStatus::Paid => Self::Paid,
            BillStatus::Skipped => Self::Skipped,
        }
    }
}

/// How often a Bill Plan falls due, as a stable token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssistantRecurrence {
    Weekly,
    Fortnightly,
    Monthly,
    Quarterly,
    Annually,
    OneShot,
}

impl From<Recurrence> for AssistantRecurrence {
    fn from(recurrence: Recurrence) -> Self {
        match recurrence {
            Recurrence::Weekly => Self::Weekly,
            Recurrence::Fortnightly => Self::Fortnightly,
            Recurrence::Monthly => Self::Monthly,
            Recurrence::Quarterly => Self::Quarterly,
            Recurrence::Annually => Self::Annually,
            Recurrence::OneShot => Self::OneShot,
        }
    }
}

/// Whether a Planned Amount is a promise or a planning figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssistantAmountKind {
    Fixed,
    Estimated,
}

impl From<AmountKind> for AssistantAmountKind {
    fn from(kind: AmountKind) -> Self {
        match kind {
            AmountKind::Fixed => Self::Fixed,
            AmountKind::Estimated => Self::Estimated,
        }
    }
}

/// A Unit as an Assistant reads it: only its id and code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantUnit {
    pub id: String,
    /// The Unit's code, such as `AUD`, which every amount beside it is read in.
    pub code: String,
}

/// The entries due within the range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BillList {
    /// `YYYY-MM-DD`.
    pub from: String,
    /// `YYYY-MM-DD`.
    pub to: String,
    /// Today as the person's Client reads it, `YYYY-MM-DD`, which `status` is as of.
    pub today: String,
    /// By due date, then Bill Plan id.
    pub entries: Vec<AssistantBill>,
}

/// One Bill Schedule entry as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantBill {
    /// `YYYY-MM-DD`.
    pub due: String,
    pub status: AssistantStatus,
    /// A positive decimal string in `plan.unit`; null for a paid entry whose Transaction has gone.
    pub amount: Option<String>,
    /// The date a paid entry's Transaction is dated, `YYYY-MM-DD`.
    pub paid_on: Option<String>,
    pub plan: AssistantBillPlan,
}

/// The Bill Plan an entry belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantBillPlan {
    pub id: String,
    pub name: String,
    pub category_id: String,
    /// The Account the Plan is paid from.
    pub account_id: String,
    pub payee_id: Option<String>,
    /// A positive decimal string in `unit`.
    pub planned_amount: String,
    pub amount_kind: AssistantAmountKind,
    pub recurrence: AssistantRecurrence,
    pub is_active: bool,
    pub unit: AssistantUnit,
}

fn assistant_plan(plan: &BillPlan, units: &dyn BillUnits) -> AssistantBillPlan {
    AssistantBillPlan {
        id: plan.id.to_string(),
        name: plan.name.clone(),
        category_id: plan.category_id.to_string(),
        account_id: plan.account_id.to_string(),
        payee_id: plan.payee_id.map(|id| id.to_string()),
        planned_amount: plan.planned_amount.to_string(),
        amount_kind: plan.amount_kind.into(),
        recurrence: plan.recurrence.into(),
        is_active: plan.is_active,
        unit: assistant_unit(units, plan.unit),
    }
}

/// Unit `id`, its code empty only on a hand-edited file, since the foreign keys keep every Unit a
/// Plan names.
fn assistant_unit(units: &dyn BillUnits, id: UnitId) -> AssistantUnit {
    AssistantUnit {
        id: id.to_string(),
        code: units.bill_unit_code(id).unwrap_or_default(),
    }
}

/// The Bill Schedule entries due from `from` to `to`, by due date, each with its Plan, its [`status`]
/// on the Clock's day and its [`amount`].
pub fn bills(reads: &dyn AssistantReads, input: BillsInput) -> BillList {
    let plans = reads.bills().bill_plans();
    let mut entries: Vec<BillScheduleEntry> = reads
        .bills()
        .entries()
        .into_iter()
        .filter(|entry| !entry.superseded && (input.from..=input.to).contains(&entry.due))
        .collect();
    entries.sort_by_key(|entry| (entry.due, entry.plan_id));
    let today = reads.today();
    let paid: Vec<_> = entries
        .iter()
        .filter_map(|entry| match entry.resolution {
            Resolution::Paid(split) => reads.bill_transactions().paid_split(split),
            _ => None,
        })
        .collect();
    BillList {
        from: input.from.to_string(),
        to: input.to.to_string(),
        today: today.to_string(),
        entries: entries
            .iter()
            .filter_map(|entry| assistant_bill(entry, &plans, &paid, today, reads.bill_units()))
            .collect(),
    }
}

/// One entry as `bills` reads it, with the Splits its Paid entries were matched to.
fn assistant_bill(
    entry: &BillScheduleEntry,
    plans: &[BillPlan],
    paid: &[BillSplit],
    today: Date,
    units: &dyn BillUnits,
) -> Option<AssistantBill> {
    let plan = get(plans, entry.plan_id)?;
    Some(AssistantBill {
        due: entry.due.to_string(),
        status: status(entry, today).into(),
        amount: amount(entry, plans, paid).map(|amount| amount.to_string()),
        paid_on: crate::paid_on(entry, paid).map(|date| date.to_string()),
        plan: assistant_plan(plan, units),
    })
}

/// What the Bills' write tools read and write: the Bills ports the Bills page and its Dialogs
/// share, and the Clock's day, which the binder hands in so no handler builds a Clock (ADR-0069).
pub trait AssistantWrites {
    fn ports(&self) -> SharedPorts;

    /// The Clock's day as the Client reads it.
    fn today(&self) -> Date;
}

/// The Bills' write tools.
pub fn write_tools() -> Vec<AssistantWrite<dyn AssistantWrites>> {
    vec![
        AssistantWrite::new(
            MATCH_BILL,
            MATCH_BILL_DESCRIPTION,
            DOMAIN,
            Repeat::Changes,
            match_bill,
            refusal_text,
        ),
        AssistantWrite::new(
            SKIP_BILL,
            SKIP_BILL_DESCRIPTION,
            DOMAIN,
            Repeat::Idempotent,
            skip_bill,
            refusal_text,
        ),
        AssistantWrite::new(
            UNSKIP_BILL,
            UNSKIP_BILL_DESCRIPTION,
            DOMAIN,
            Repeat::Idempotent,
            unskip_bill,
            refusal_text,
        ),
    ]
}

/// The Bill Schedule entry a write names: its Bill Plan's id from `bills` and its due date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntryArguments {
    /// The entry's Bill Plan id, `plan.id` from `bills`.
    #[schemars(with = "String")]
    pub plan_id: BillPlanId,
    /// The entry's due date, `YYYY-MM-DD`, as `bills` lists it.
    #[schemars(with = "String")]
    pub due: Date,
}

impl EntryArguments {
    fn id(self) -> EntryId {
        EntryId {
            plan_id: self.plan_id,
            due: self.due,
        }
    }
}

/// `match_bill`'s arguments: the entry, and the Split that paid it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchBillArguments {
    /// The entry's Bill Plan id, `plan.id` from `bills`.
    #[schemars(with = "String")]
    pub plan_id: BillPlanId,
    /// The entry's due date, `YYYY-MM-DD`, as `bills` lists it.
    #[schemars(with = "String")]
    pub due: Date,
    /// The id of the Transaction the Split belongs to, from `search_transactions`.
    #[schemars(with = "String")]
    pub transaction_id: TransactionId,
    /// The Split's `index` within that Transaction's `splits`, from `search_transactions`.
    pub split_index: usize,
}

/// The entry as it now stands, read as `bills` reads it.
fn row(ports: &dyn BillsPorts, id: EntryId, today: Date) -> Result<AssistantBill> {
    let plans = ports.bills().bill_plans();
    let entry = ports
        .bills()
        .entries()
        .into_iter()
        .find(|entry| entry.id() == id && !entry.superseded)
        .ok_or(Error::EntryNotFound)?;
    let paid: Vec<BillSplit> = match entry.resolution {
        Resolution::Paid(split) => ports.transactions().paid_split(split).into_iter().collect(),
        _ => Vec::new(),
    };
    assistant_bill(&entry, &plans, &paid, today, ports.units()).ok_or(Error::PlanNotFound)
}

fn plan_name(ports: &dyn BillsPorts, id: EntryId) -> String {
    ports
        .bills()
        .bill_plan(id.plan_id)
        .map(|plan| plan.name)
        .unwrap_or_default()
}

/// Matches the entry to the Split through [`MatchBill`], as the Match existing transaction Dialog
/// does.
pub fn match_bill(
    writes: &dyn AssistantWrites,
    arguments: MatchBillArguments,
    wording: Wording<'_>,
) -> Result<Change<AssistantBill>> {
    let shared = writes.ports();
    let mut ports = shared.borrow_mut();
    let entry = EntryId {
        plan_id: arguments.plan_id,
        due: arguments.due,
    };
    let split = SplitRef {
        transaction_id: arguments.transaction_id,
        split_index: arguments.split_index,
    };
    let PortsMut {
        bills,
        transactions,
        accounts,
        categories,
    } = ports.split_mut();
    MatchBill { entry, split }.run(bills, transactions, accounts, categories)?;
    let (plan, due) = (plan_name(&*ports, entry), entry.due.to_string());
    Ok(Change {
        label: Some(msg::bills_assistant_matched(wording.assistant, &plan, &due)),
        question: Some(msg::bills_assistant_match_question(
            &plan,
            &due,
            wording.ledger,
        )),
        row: row(&*ports, entry, writes.today())?,
    })
}

/// Skips the entry through [`SkipBill`], as the Skip dialog does; one already Skipped is left as
/// it is (ADR-0073).
pub fn skip_bill(
    writes: &dyn AssistantWrites,
    arguments: EntryArguments,
    wording: Wording<'_>,
) -> Result<Change<AssistantBill>> {
    let shared = writes.ports();
    let mut ports = shared.borrow_mut();
    let entry = arguments.id();
    if is_skipped(&*ports, entry) {
        return Ok(Change {
            row: row(&*ports, entry, writes.today())?,
            label: None,
            question: None,
        });
    }
    SkipBill { entry }.run(ports.split_mut().bills)?;
    let (plan, due) = (plan_name(&*ports, entry), entry.due.to_string());
    Ok(Change {
        label: Some(msg::bills_assistant_skipped(wording.assistant, &plan, &due)),
        question: Some(msg::bills_assistant_skip_question(
            &plan,
            &due,
            wording.ledger,
        )),
        row: row(&*ports, entry, writes.today())?,
    })
}

/// Undoes the skip through [`UnskipBill`]; an entry that was never skipped is left as it is, and a
/// Paid one is refused.
pub fn unskip_bill(
    writes: &dyn AssistantWrites,
    arguments: EntryArguments,
    wording: Wording<'_>,
) -> Result<Change<AssistantBill>> {
    let shared = writes.ports();
    let mut ports = shared.borrow_mut();
    let entry = arguments.id();
    let open = ports
        .bills()
        .entries()
        .iter()
        .any(|found| found.id() == entry && !found.superseded && found.is_unresolved());
    if open {
        return Ok(Change {
            row: row(&*ports, entry, writes.today())?,
            label: None,
            question: None,
        });
    }
    UnskipBill { entry }.run(ports.split_mut().bills)?;
    let (plan, due) = (plan_name(&*ports, entry), entry.due.to_string());
    Ok(Change {
        label: Some(msg::bills_assistant_unskipped(
            wording.assistant,
            &plan,
            &due,
        )),
        question: Some(msg::bills_assistant_unskip_question(
            &plan,
            &due,
            wording.ledger,
        )),
        row: row(&*ports, entry, writes.today())?,
    })
}

fn is_skipped(ports: &dyn BillsPorts, id: EntryId) -> bool {
    ports.bills().entries().iter().any(|found| {
        found.id() == id
            && !found.superseded
            && matches!(found.resolution, Resolution::Skipped { .. })
    })
}

/// A write's refusal as the Assistant's model reads it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::EntryNotFound | Error::PlanNotFound => msg::bills_assistant_refusal_not_found(),
        Error::EntryNotOpen => msg::bills_assistant_refusal_not_open(),
        Error::NotACandidate => msg::bills_assistant_refusal_not_a_candidate(),
        Error::NotPaid => msg::bills_assistant_refusal_not_paid(),
        Error::NotSkipped => msg::bills_assistant_refusal_not_skipped(),
        Error::NameRequired
        | Error::CategoryNotExpenseLeaf
        | Error::AccountRequired
        | Error::UnitMismatch
        | Error::UnitLocked(_)
        | Error::AmountNotPositive
        | Error::EndsBeforeFirstDue
        | Error::EndsOnForOneShot => msg::bills_plan_error_other(),
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::assistant::ToolAccess;
    use serde_json::{Value, json};

    use super::*;
    use crate::fake::InMemoryPorts;
    use lib_core::FinancialYearStart;

    struct Reads {
        ports: InMemoryPorts,
        today: Date,
    }

    impl AssistantReads for Reads {
        fn bills(&self) -> &dyn BillsRepository {
            &self.ports.bills
        }

        fn bill_transactions(&self) -> &dyn BillTransactions {
            &self.ports.reads
        }

        fn bill_units(&self) -> &dyn BillUnits {
            &self.ports.units
        }

        fn today(&self) -> Date {
            self.today
        }
    }

    fn today() -> Date {
        Date::ymd(2026, 3, 15)
    }

    fn reads() -> Reads {
        Reads {
            ports: InMemoryPorts::sample(today(), FinancialYearStart::JANUARY),
            today: today(),
        }
    }

    fn call(reads: &Reads, arguments: Value) -> Result<Value, lib_viper::Error> {
        tools()
            .first()
            .expect("the Bills have a tool")
            .call(reads, arguments)
    }

    fn whole_range() -> Value {
        json!({ "from": today().add_months(-24).to_string(), "to": today().add_months(24).to_string() })
    }

    #[test]
    fn the_tool_is_a_read_tool_of_the_bills() {
        let tools = tools();
        let tool = tools.first().expect("a tool");

        assert_eq!(tool.name, "bills");
        assert_eq!(tool.domain, "bills");
        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
    }

    #[test]
    fn each_entry_has_the_status_and_amount_the_page_shows() {
        let reads = reads();
        let plans = reads.ports.bills.plans.clone();
        let entries: Vec<_> = reads
            .ports
            .bills
            .entries
            .iter()
            .filter(|entry| !entry.superseded)
            .collect();

        let result = call(&reads, whole_range()).expect("reads");

        let listed = result["entries"].as_array().expect("a list");
        assert_eq!(listed.len(), entries.len());
        assert!(listed.len() > 3, "the sample has several entries");
        let splits = reads.ports.reads.splits.clone();
        for read in listed {
            let entry = entries
                .iter()
                .find(|entry| {
                    entry.due.to_string() == read["due"].as_str().unwrap_or_default()
                        && entry.plan_id.to_string()
                            == read["plan"]["id"].as_str().unwrap_or_default()
                })
                .expect("a stored entry");
            let expected = serde_json::to_value(AssistantStatus::from(status(entry, today())))
                .expect("a status");
            assert_eq!(read["status"], expected, "{read}");
            assert_eq!(
                read["amount"].as_str().map(str::to_string),
                amount(entry, &plans, &splits).map(|amount| amount.to_string()),
                "{read}"
            );
            assert!(
                read["plan"]["unit"]["code"]
                    .as_str()
                    .is_some_and(|code| !code.is_empty())
            );
        }
        let dues: Vec<&str> = listed
            .iter()
            .filter_map(|read| read["due"].as_str())
            .collect();
        let mut sorted = dues.clone();
        sorted.sort_unstable();
        assert_eq!(dues, sorted);
        let statuses: Vec<&str> = listed
            .iter()
            .filter_map(|read| read["status"].as_str())
            .collect();
        assert!(statuses.contains(&"paid"), "{statuses:?}");
    }

    #[test]
    fn only_entries_due_within_the_range_are_listed() {
        let reads = reads();
        let from = today();
        let to = today().add_days(10);

        let result = call(
            &reads,
            json!({ "from": from.to_string(), "to": to.to_string() }),
        )
        .expect("reads");

        for read in result["entries"].as_array().expect("a list") {
            let due: Date = read["due"]
                .as_str()
                .unwrap_or_default()
                .parse()
                .expect("a date");
            assert!((from..=to).contains(&due), "{read}");
        }
    }

    #[test]
    fn a_reversed_range_a_range_too_long_and_a_missing_one_are_refused_as_they_decode() {
        let reads = reads();

        let too_long = call(&reads, json!({ "from": "2020-01-01", "to": "2026-01-01" }))
            .expect_err("too long");
        let reversed = call(&reads, json!({ "from": "2026-02-01", "to": "2026-01-01" }))
            .expect_err("reversed");
        let missing = call(&reads, json!({ "from": "2026-01-01" })).expect_err("no `to`");

        assert!(too_long.to_string().contains("5 years"), "{too_long}");
        assert!(matches!(reversed, lib_viper::Error::ToolJson(_)));
        assert!(matches!(missing, lib_viper::Error::ToolJson(_)));
    }

    struct Writes {
        shared: SharedPorts,
        ports: std::rc::Rc<std::cell::RefCell<InMemoryPorts>>,
    }

    impl AssistantWrites for Writes {
        fn ports(&self) -> SharedPorts {
            self.shared.clone()
        }

        fn today(&self) -> Date {
            today()
        }
    }

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    fn writes() -> Writes {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        let (ports, shared) = InMemoryPorts::sample(today(), FinancialYearStart::JANUARY).shared();
        Writes { shared, ports }
    }

    fn write(writes: &Writes, name: &str, arguments: Value) -> lib_viper::assistant::WriteAnswer {
        let tools = write_tools();
        let tool = tools.iter().find(|tool| tool.name == name).expect("a tool");
        tool.call(writes, arguments, CLAUDE, &mut Vec::new())
    }

    fn open_entry(writes: &Writes) -> BillScheduleEntry {
        writes
            .ports
            .borrow()
            .bills
            .entries
            .iter()
            .find(|entry| !entry.superseded && entry.is_unresolved() && entry.due >= today())
            .cloned()
            .expect("an open entry")
    }

    fn entry_args(entry: &BillScheduleEntry) -> Value {
        json!({ "plan_id": entry.plan_id.to_string(), "due": entry.due.to_string() })
    }

    fn wrote(answer: lib_viper::assistant::WriteAnswer) -> Value {
        match answer {
            lib_viper::assistant::WriteAnswer::Wrote(row) => row,
            other => panic!("a write: {other:?}"),
        }
    }

    fn refused(answer: lib_viper::assistant::WriteAnswer) -> String {
        match answer {
            lib_viper::assistant::WriteAnswer::Failed(
                lib_viper::assistant::ToolFailure::Refused(text),
            ) => text,
            other => panic!("a refusal: {other:?}"),
        }
    }

    #[test]
    fn the_write_tools_are_the_bills_with_the_annotations_of_adr_0073() {
        let tools = write_tools();

        let found: Vec<_> = tools
            .iter()
            .map(|tool| {
                (
                    tool.name,
                    tool.domain,
                    tool.annotations.read_only,
                    tool.annotations.destructive,
                    tool.annotations.idempotent,
                    tool.annotations.open_world,
                )
            })
            .collect();

        assert_eq!(
            found,
            [
                (
                    "match_bill",
                    "bills",
                    false,
                    Some(false),
                    Some(false),
                    Some(false)
                ),
                (
                    "skip_bill",
                    "bills",
                    false,
                    Some(false),
                    Some(true),
                    Some(false)
                ),
                (
                    "unskip_bill",
                    "bills",
                    false,
                    Some(false),
                    Some(true),
                    Some(false)
                ),
            ]
        );
    }

    #[test]
    fn skipping_then_unskipping_changes_the_entry_and_labels_each_for_the_assistant() {
        let writes = writes();
        let entry = open_entry(&writes);
        let name = writes
            .ports
            .borrow()
            .bills
            .plans
            .iter()
            .find(|plan| plan.id == entry.plan_id)
            .map(|plan| plan.name.clone())
            .expect("its plan");

        let skipped = skip_bill(
            &writes,
            serde_json::from_value(entry_args(&entry)).expect("decodes"),
            CLAUDE,
        )
        .expect("open");

        assert_eq!(skipped.row.status, AssistantStatus::Skipped);
        assert_eq!(
            skipped.label,
            Some(format!("Claude Code skipped Bill {name} due {}", entry.due))
        );
        assert_eq!(
            skipped.question,
            Some(format!("Skip Bill {name} due {} in home.pldb?", entry.due))
        );
        let change = skip_bill(
            &writes,
            serde_json::from_value(entry_args(&entry)).expect("decodes"),
            CLAUDE,
        )
        .expect("already skipped");
        assert_eq!(change.label, None, "a second skip changes nothing");
        assert_eq!(change.question, None);
        let unskipped = unskip_bill(
            &writes,
            serde_json::from_value(entry_args(&entry)).expect("decodes"),
            CLAUDE,
        )
        .expect("skipped");
        assert_ne!(unskipped.row.status, AssistantStatus::Skipped);
        assert_eq!(
            unskipped.label,
            Some(format!(
                "Claude Code unskipped Bill {name} due {}",
                entry.due
            ))
        );
        assert_eq!(
            unskipped.question,
            Some(format!(
                "Unskip Bill {name} due {} in home.pldb?",
                entry.due
            ))
        );
        let again = unskip_bill(
            &writes,
            serde_json::from_value(entry_args(&entry)).expect("decodes"),
            CLAUDE,
        )
        .expect("already open");
        assert_eq!(again.label, None);
        assert_eq!(again.question, None);
        let skipped = wrote(write(&writes, "skip_bill", entry_args(&entry)));
        assert_eq!(skipped["status"], json!("skipped"));
        assert_eq!(skipped["changed"], json!(true));
    }

    #[test]
    fn a_settled_or_missing_entry_is_a_refusal_and_writes_nothing() {
        let writes = writes();
        let paid = writes
            .ports
            .borrow()
            .bills
            .entries
            .iter()
            .find(|entry| matches!(entry.resolution, Resolution::Paid(_)) && !entry.superseded)
            .cloned()
            .expect("a paid entry");
        let before = writes.ports.borrow().bills.clone();

        let skip = refused(write(&writes, "skip_bill", entry_args(&paid)));
        let unskip = refused(write(&writes, "unskip_bill", entry_args(&paid)));
        let missing = refused(write(
            &writes,
            "skip_bill",
            json!({ "plan_id": paid.plan_id.to_string(), "due": "1999-01-01" }),
        ));

        assert!(skip.contains("already paid or skipped"), "{skip}");
        assert!(unskip.contains("isn't skipped"), "{unskip}");
        assert!(missing.contains("No bill schedule entry"), "{missing}");
        assert_eq!(writes.ports.borrow().bills, before);
    }

    #[test]
    fn match_bill_pays_the_entry_with_a_candidate_split_and_refuses_one_that_is_not() {
        let writes = writes();
        let entry = open_entry(&writes);
        let (candidates, _) = {
            let ports = writes.ports.borrow();
            crate::interactor::MatchCandidates { entry: entry.id() }.run(
                &ports.bills,
                &ports.reads,
                &ports.reads,
                &ports.reads,
            )
        };
        let split = candidates
            .first()
            .copied()
            .expect("the sample has a candidate");
        let arguments = |split: SplitRef| {
            json!({
                "plan_id": entry.plan_id.to_string(),
                "due": entry.due.to_string(),
                "transaction_id": split.transaction_id.to_string(),
                "split_index": split.split_index,
            })
        };
        let bad = SplitRef {
            split_index: 99,
            ..split
        };

        let name = plan_name(&*writes.ports.borrow(), entry.id());

        let text = refused(write(&writes, "match_bill", arguments(bad)));
        let change = match_bill(
            &writes,
            serde_json::from_value(arguments(split)).expect("decodes"),
            CLAUDE,
        )
        .expect("a candidate");

        assert!(text.contains("can't be matched"), "{text}");
        assert_eq!(change.row.status, AssistantStatus::Paid);
        assert!(change.row.paid_on.is_some());
        assert_eq!(
            change.label,
            Some(format!(
                "Claude Code matched Bill {name} due {} to a Transaction",
                entry.due
            ))
        );
        assert_eq!(
            change.question,
            Some(format!(
                "Match Bill {name} due {} to a Transaction in home.pldb?",
                entry.due
            ))
        );
    }
}
