//! The Transactions' Assistant Tools (ADR-0069): `search_transactions`, the Transactions with
//! their Splits under the Transactions page's filters, paged by an opaque cursor, and
//! `spending_totals`, the Splits' totals over a date range grouped by Category, Payee, Tag or
//! month, one total per Unit. Both read [`TransactionsPorts`] and select rows through the page's
//! own [`query`], so an Assistant's figures are the screen's. Transport-free: the types derive
//! `serde` and `schemars` and the descriptors are `lib-viper`'s, so `lib-database` binds them to its
//! read snapshot and `lib-mcp` serves them without this crate knowing either.
//!
//! Arguments the tools refuse (a reversed or too-long range, an amount or cursor that doesn't
//! read) are refused as they decode, through `serde`'s `try_from`, so they reach the model as a
//! tool error carrying the bad-arguments Message, as an id that isn't an id does. An id that reads
//! but names no row matches nothing, as on the page.

use std::borrow::Cow;
use std::collections::BTreeMap;

use lib_core::{
    AccountId, CategoryId, Date, Money, PayeeId, TagId, TransactionId, TransactionStatus, UnitId,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{AssistantTool, ToolContext};

use crate::query::{StatusFilter, TransactionFilters, VisibleRow, query};
use crate::{Error, Result, Transaction, TransactionsPorts};

/// The key an Assistant's access to the Transactions is set by (ADR-0070).
pub const DOMAIN: &str = "transactions";

/// How many Transactions a page holds when the call names no `limit`.
pub const DEFAULT_LIMIT: usize = 100;

/// The most Transactions a page holds, whatever `limit` asks for.
pub const MAX_LIMIT: usize = 500;

/// The longest date range `spending_totals` reads in one call: about 5 years, as months so a range
/// over leap days is measured as a person would.
pub const MAX_RANGE_MONTHS: i32 = 60;

const SEARCH_TRANSACTIONS: &str = "search_transactions";

const SEARCH_TRANSACTIONS_DESCRIPTION: &str = "Searches the Ledger's Transactions, each with its \
     Splits, newest date first and then by id. Every filter is optional and they combine: a date \
     range (`from` and `to`, inclusive, YYYY-MM-DD), an Account, a Category (its descendants \
     included), a Payee, a Tag, a Transaction Status, `memo` text (a case-insensitive part of the \
     memo) and an amount range (`min_amount`, `max_amount`, inclusive decimal strings). A \
     Category, Payee or Tag filter matches a Transaction when one of its Splits matches all of \
     them, and its `amount` is then the sum of the matching Splits (`partial` when some were left \
     out), as the Transactions page shows it; otherwise `amount` is the Transaction's total. The \
     amount range tests `amount`. Amounts are decimal strings signed as stored, an expense \
     negative, in the Transaction's Unit. Filters take ids from the list tools, never names. A \
     page holds 100 Transactions unless `limit` says otherwise, and 500 at most; `total_count` is \
     how many match in all, and `next_cursor`, when present, is passed back as `cursor` with the \
     same filters for the next page. To add up a period, use spending_totals instead.";

const SPENDING_TOTALS: &str = "spending_totals";

const SPENDING_TOTALS_DESCRIPTION: &str = "Totals the Splits of every Transaction dated within a \
     required date range (`from` and `to`, inclusive, YYYY-MM-DD, at most 5 years), grouped by \
     `group_by`: `category` (each Split's own Category; a parent's figure is the sum of its \
     descendants'), `payee`, `tag` (a Split with several Tags counts in each, so Tag totals can \
     overlap) or `month` (YYYY-MM). A group's `key` is the id or month, or null for Splits with no \
     Payee or no Tag. Each group has one total per Unit, never summed across Units or converted. \
     Totals are decimal strings signed as stored: spending is negative and income positive.";

/// The Transactions' tools, over the Transactions' ports.
pub fn tools() -> Vec<AssistantTool<dyn TransactionsPorts>> {
    vec![
        AssistantTool::read(
            SEARCH_TRANSACTIONS,
            SEARCH_TRANSACTIONS_DESCRIPTION,
            DOMAIN,
            search_transactions,
        ),
        AssistantTool::read(
            SPENDING_TOTALS,
            SPENDING_TOTALS_DESCRIPTION,
            DOMAIN,
            spending_totals,
        ),
    ]
}

/// A Transaction Status as a stable token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssistantStatus {
    Open,
    Cleared,
    Reconciled,
}

impl From<&TransactionStatus> for AssistantStatus {
    fn from(status: &TransactionStatus) -> Self {
        match status {
            TransactionStatus::Open => Self::Open,
            TransactionStatus::Cleared => Self::Cleared,
            TransactionStatus::Reconciled => Self::Reconciled,
        }
    }
}

impl From<AssistantStatus> for StatusFilter {
    fn from(status: AssistantStatus) -> Self {
        match status {
            AssistantStatus::Open => Self::Open,
            AssistantStatus::Cleared => Self::Cleared,
            AssistantStatus::Reconciled => Self::Reconciled,
        }
    }
}

/// `search_transactions`' arguments as an Assistant sends them: the schema it is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchTransactionsArguments {
    /// The earliest date, inclusive, `YYYY-MM-DD`.
    #[schemars(with = "Option<String>")]
    pub from: Option<Date>,
    /// The latest date, inclusive, `YYYY-MM-DD`.
    #[schemars(with = "Option<String>")]
    pub to: Option<Date>,
    /// Only Transactions on this Account.
    #[schemars(with = "Option<String>")]
    pub account_id: Option<AccountId>,
    /// Only Splits filed under this Category or any Category nested under it.
    #[schemars(with = "Option<String>")]
    pub category_id: Option<CategoryId>,
    /// Only Splits naming this Payee.
    #[schemars(with = "Option<String>")]
    pub payee_id: Option<PayeeId>,
    /// Only Splits carrying this Tag.
    #[schemars(with = "Option<String>")]
    pub tag_id: Option<TagId>,
    /// Only Transactions with this Transaction Status.
    pub status: Option<AssistantStatus>,
    /// Only Transactions whose memo contains this text, case ignored.
    pub memo: Option<String>,
    /// The smallest `amount`, inclusive, a decimal string such as `"-50"`.
    pub min_amount: Option<String>,
    /// The largest `amount`, inclusive, a decimal string.
    pub max_amount: Option<String>,
    /// How many Transactions a page holds: 100 when absent, 500 at most.
    pub limit: Option<usize>,
    /// The `next_cursor` of the page before, to read the next one.
    pub cursor: Option<String>,
}

/// Where the page before ended: its last Transaction's date and id, which the order sorts by, so
/// a page follows on from it even when Transactions were added or removed in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cursor {
    date: Date,
    id: TransactionId,
}

impl Cursor {
    fn of(transaction: &Transaction) -> Self {
        Self {
            date: transaction.date,
            id: transaction.id,
        }
    }

    /// Whether `transaction` comes after this cursor: an older date, or the same date and a
    /// greater id.
    fn precedes(&self, transaction: &Transaction) -> bool {
        transaction.date < self.date || (transaction.date == self.date && transaction.id > self.id)
    }

    fn encode(&self) -> String {
        format!("{}~{}", self.date, self.id)
    }

    fn decode(text: &str) -> Result<Self> {
        let (date, id) = text.split_once('~').ok_or(Error::BadCursor)?;
        Ok(Self {
            date: date.parse().map_err(|_| Error::BadCursor)?,
            id: id.parse().map_err(|_| Error::BadCursor)?,
        })
    }
}

/// `search_transactions`' arguments, checked: an amount that doesn't read, a reversed range or a
/// cursor not handed out is refused as it decodes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "SearchTransactionsArguments")]
pub struct SearchTransactions {
    filters: TransactionFilters,
    memo: String,
    min_amount: Option<Money>,
    max_amount: Option<Money>,
    limit: usize,
    after: Option<Cursor>,
}

/// Shown as the arguments it decodes from, so the schema is the one a call is read by.
impl JsonSchema for SearchTransactions {
    fn schema_name() -> Cow<'static, str> {
        SearchTransactionsArguments::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        SearchTransactionsArguments::json_schema(generator)
    }
}

fn amount(text: Option<&str>, field: &'static str) -> Result<Option<Money>> {
    text.map(|text| {
        text.trim()
            .parse::<Money>()
            .map_err(|_| Error::NotAnAmount(field))
    })
    .transpose()
}

impl TryFrom<SearchTransactionsArguments> for SearchTransactions {
    type Error = Error;

    fn try_from(arguments: SearchTransactionsArguments) -> Result<Self> {
        if let (Some(from), Some(to)) = (arguments.from, arguments.to)
            && from > to
        {
            return Err(Error::RangeReversed);
        }
        Ok(Self {
            filters: TransactionFilters {
                account: arguments.account_id,
                account_ids: Vec::new(),
                category: arguments.category_id,
                payee: String::new(),
                payee_id: arguments.payee_id,
                tag: String::new(),
                tag_id: arguments.tag_id,
                from: arguments.from,
                to: arguments.to,
                status: arguments
                    .status
                    .map_or(StatusFilter::All, StatusFilter::from),
            },
            memo: arguments.memo.unwrap_or_default().trim().to_lowercase(),
            min_amount: amount(arguments.min_amount.as_deref(), "min_amount")?,
            max_amount: amount(arguments.max_amount.as_deref(), "max_amount")?,
            limit: arguments.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
            after: arguments
                .cursor
                .as_deref()
                .map(Cursor::decode)
                .transpose()?,
        })
    }
}

/// A Unit as an Assistant reads it: only its id and code (ADR-0069 exposes no prices).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantUnit {
    pub id: String,
    /// The Unit's code, such as `AUD`, which every amount beside it is read in.
    pub code: String,
}

/// One page of matching Transactions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TransactionPage {
    pub transactions: Vec<AssistantTransaction>,
    /// How many Transactions match in all, on every page.
    pub total_count: usize,
    /// Passed back as `cursor`, with the same filters, for the next page; absent on the last.
    pub next_cursor: Option<String>,
}

/// One Transaction as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantTransaction {
    pub id: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub account_id: String,
    pub status: AssistantStatus,
    /// Independent of `status`: any status can also be flagged.
    pub is_flagged: bool,
    pub memo: Option<String>,
    /// The Transaction's total, or under a Category, Payee or Tag filter the sum of its matching
    /// Splits, a decimal string signed as stored: an expense is negative.
    pub amount: String,
    /// Whether some Splits were left out of `amount` by a Category, Payee or Tag filter.
    pub partial: bool,
    /// The sum of every Split, a decimal string signed as stored.
    pub total: String,
    /// The Unit of the Transaction's Account, which every amount on it is in.
    pub unit: AssistantUnit,
    pub splits: Vec<AssistantSplit>,
}

/// One Split as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantSplit {
    /// The Split's position in `splits`, from 0: with the Transaction's id, what `match_bill` is
    /// given to name it.
    pub index: usize,
    /// A decimal string signed as stored: an expense is negative, income positive.
    pub amount: String,
    pub category_id: String,
    pub payee_id: Option<String>,
    pub tag_ids: Vec<String>,
}

/// Each Account's Unit, read once per tool call rather than once per row, since every read of the
/// Accounts builds them all. A Unit's code is empty only on a hand-edited file, since the foreign
/// keys keep every Unit an Account names.
fn account_units(ports: &dyn TransactionsPorts) -> BTreeMap<AccountId, UnitId> {
    ports
        .transaction_accounts()
        .into_iter()
        .map(|row| (row.id, row.unit))
        .collect()
}

fn assistant_unit(ports: &dyn TransactionsPorts, unit: Option<UnitId>) -> AssistantUnit {
    AssistantUnit {
        id: unit.map(|id| id.to_string()).unwrap_or_default(),
        code: unit
            .and_then(|id| ports.transaction_unit_code(id))
            .unwrap_or_default(),
    }
}

/// The Transactions, newest date first and then by id: the order the pages and cursor follow.
fn in_order(ports: &dyn TransactionsPorts) -> Vec<Transaction> {
    let mut transactions = ports.all_transactions();
    transactions.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
    transactions
}

impl SearchTransactions {
    fn keeps(&self, row: &VisibleRow<'_>) -> bool {
        let memo_matches = self.memo.is_empty()
            || row
                .transaction
                .description
                .as_deref()
                .is_some_and(|memo| memo.to_lowercase().contains(&self.memo));
        memo_matches
            && self
                .min_amount
                .as_ref()
                .is_none_or(|min| row.amount >= *min)
            && self
                .max_amount
                .as_ref()
                .is_none_or(|max| row.amount <= *max)
    }
}

/// The Transactions the page's [`query`] shows under the filters, narrowed by memo and amount,
/// one page from the cursor on.
pub fn search_transactions(
    ports: &dyn TransactionsPorts,
    search: SearchTransactions,
    _: ToolContext,
) -> TransactionPage {
    let transactions = in_order(ports);
    let visible = query(ports, &transactions, &search.filters, "");
    let rows: Vec<&VisibleRow<'_>> = visible
        .rows
        .iter()
        .filter(|row| search.keeps(row))
        .collect();
    let total_count = rows.len();
    let start = search.after.map_or(0, |cursor| {
        rows.iter()
            .position(|row| cursor.precedes(row.transaction))
            .unwrap_or(total_count)
    });
    let page: Vec<&VisibleRow<'_>> = rows
        .iter()
        .skip(start)
        .take(search.limit)
        .copied()
        .collect();
    let next_cursor = (start + page.len() < total_count)
        .then(|| page.last().map(|row| Cursor::of(row.transaction).encode()))
        .flatten();
    let units = account_units(ports);
    TransactionPage {
        transactions: page
            .into_iter()
            .map(|row| assistant_transaction(ports, &units, row))
            .collect(),
        total_count,
        next_cursor,
    }
}

fn assistant_transaction(
    ports: &dyn TransactionsPorts,
    units: &BTreeMap<AccountId, UnitId>,
    row: &VisibleRow<'_>,
) -> AssistantTransaction {
    let transaction = row.transaction;
    AssistantTransaction {
        id: transaction.id.to_string(),
        date: transaction.date.to_string(),
        account_id: transaction.account_id.to_string(),
        status: AssistantStatus::from(&transaction.status),
        is_flagged: transaction.is_flagged,
        memo: transaction.description.clone(),
        amount: row.amount.to_string(),
        partial: row.partial,
        total: transaction.total().to_string(),
        unit: assistant_unit(ports, units.get(&transaction.account_id).copied()),
        splits: transaction
            .splits
            .iter()
            .enumerate()
            .map(|(index, split)| AssistantSplit {
                index,
                amount: split.amount.to_string(),
                category_id: split.category_id.to_string(),
                payee_id: split.payee_id.map(|id| id.to_string()),
                tag_ids: split.tag_ids.iter().map(ToString::to_string).collect(),
            })
            .collect(),
    }
}

/// What `spending_totals` groups the Splits by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    Category,
    Payee,
    Tag,
    Month,
}

/// `spending_totals`' arguments as an Assistant sends them: the schema it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpendingTotalsArguments {
    /// The earliest date, inclusive, `YYYY-MM-DD`.
    #[schemars(with = "String")]
    pub from: Date,
    /// The latest date, inclusive, `YYYY-MM-DD`, at most 5 years after `from`.
    #[schemars(with = "String")]
    pub to: Date,
    pub group_by: GroupBy,
}

/// `spending_totals`' arguments, checked: a reversed range or one longer than about 5 years is
/// refused as it decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "SpendingTotalsArguments")]
pub struct SpendingTotals {
    from: Date,
    to: Date,
    group_by: GroupBy,
}

impl TryFrom<SpendingTotalsArguments> for SpendingTotals {
    type Error = Error;

    fn try_from(arguments: SpendingTotalsArguments) -> Result<Self> {
        let SpendingTotalsArguments { from, to, group_by } = arguments;
        if from > to {
            return Err(Error::RangeReversed);
        }
        if to > from.add_months(MAX_RANGE_MONTHS) {
            return Err(Error::RangeTooLong);
        }
        Ok(Self { from, to, group_by })
    }
}

/// Shown as the arguments it decodes from, as [`SearchTransactions`] is.
impl JsonSchema for SpendingTotals {
    fn schema_name() -> Cow<'static, str> {
        SpendingTotalsArguments::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        SpendingTotalsArguments::json_schema(generator)
    }
}

/// The totals over a date range, group by group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Totals {
    /// `YYYY-MM-DD`.
    pub from: String,
    /// `YYYY-MM-DD`.
    pub to: String,
    pub group_by: GroupBy,
    /// In order of `key`, the null key last.
    pub groups: Vec<TotalsGroup>,
}

/// One group's totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TotalsGroup {
    /// The Category, Payee or Tag id, or the month as `YYYY-MM`; null for Splits with no Payee or
    /// no Tag.
    pub key: Option<String>,
    /// One total per Unit, in order of Unit code.
    pub totals: Vec<UnitTotal>,
}

/// The sum of a group's Splits in one Unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UnitTotal {
    /// A decimal string signed as stored: spending is negative, income positive.
    pub amount: String,
    pub unit: AssistantUnit,
}

/// The keys a Split counts under when grouped by `group_by`.
fn keys(group_by: GroupBy, transaction: &Transaction, split: &crate::Split) -> Vec<Option<String>> {
    match group_by {
        GroupBy::Category => vec![Some(split.category_id.to_string())],
        GroupBy::Payee => vec![split.payee_id.map(|id| id.to_string())],
        GroupBy::Tag if split.tag_ids.is_empty() => vec![None],
        GroupBy::Tag => split
            .tag_ids
            .iter()
            .map(|id| Some(id.to_string()))
            .collect(),
        GroupBy::Month => vec![Some(format!(
            "{:04}-{:02}",
            transaction.date.year(),
            transaction.date.month()
        ))],
    }
}

/// Every Split of the Transactions the page's [`query`] shows over the range, summed by group and
/// Unit.
pub fn spending_totals(
    ports: &dyn TransactionsPorts,
    totals: SpendingTotals,
    _: ToolContext,
) -> Totals {
    let transactions = in_order(ports);
    let filters = TransactionFilters {
        from: Some(totals.from),
        to: Some(totals.to),
        ..TransactionFilters::defaults(totals.to)
    };
    let visible = query(ports, &transactions, &filters, "");
    // The null key sorts last: `true` after `false`.
    let mut groups: BTreeMap<(bool, String), BTreeMap<Option<UnitId>, Money>> = BTreeMap::new();
    let units = account_units(ports);
    for row in &visible.rows {
        let unit = units.get(&row.transaction.account_id).copied();
        for split in &row.transaction.splits {
            for key in keys(totals.group_by, row.transaction, split) {
                let by_unit = groups
                    .entry((key.is_none(), key.unwrap_or_default()))
                    .or_default();
                let sum = by_unit
                    .entry(unit)
                    .or_insert_with(|| Money(bigdecimal::BigDecimal::from(0)));
                sum.0 += &split.amount.0;
            }
        }
    }
    Totals {
        from: totals.from.to_string(),
        to: totals.to.to_string(),
        group_by: totals.group_by,
        groups: groups
            .into_iter()
            .map(|((is_none, key), by_unit)| {
                let mut unit_totals: Vec<UnitTotal> = by_unit
                    .into_iter()
                    .map(|(unit, amount)| UnitTotal {
                        amount: amount.to_string(),
                        unit: assistant_unit(ports, unit),
                    })
                    .collect();
                unit_totals.sort_by(|a, b| a.unit.code.cmp(&b.unit.code));
                TotalsGroup {
                    key: (!is_none).then_some(key),
                    totals: unit_totals,
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{AccountRef, CategoryRef, CategoryTypes, PayeeRef, UnitRef};
    use serde_json::{Value, json};

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: Date::ymd(2026, 3, 15),
    };
    use crate::Split;
    use crate::fake::{InMemoryPorts, InMemoryTransactionReads, InMemoryTransactions};

    const FOOD: u32 = 1;
    const GROCERIES: u32 = 2;
    const SALARY: u32 = 3;

    fn money(text: &str) -> Money {
        text.parse().expect("a decimal literal")
    }

    fn category(id: u32, name: &str, parent: Option<u32>) -> CategoryRef {
        CategoryRef {
            id: CategoryId::seed(id),
            name: name.to_string(),
            path: name.to_string(),
            parent: parent.map(CategoryId::seed),
            category_type: CategoryTypes::Expense,
            is_leaf: parent.is_some(),
        }
    }

    fn unit(id: UnitId, code: &str) -> UnitRef {
        UnitRef {
            id,
            code: code.to_string(),
            name: code.to_string(),
            is_active: true,
            precision: 2,
        }
    }

    fn split(amount: &str, category: u32, payee: Option<u32>, tags: &[u32]) -> Split {
        Split {
            amount: money(amount),
            category_id: CategoryId::seed(category),
            payee_id: payee.map(PayeeId::seed),
            tag_ids: tags.iter().map(|tag| TagId::seed(*tag)).collect(),
        }
    }

    fn transaction(
        id: u32,
        date: Date,
        account: u32,
        memo: &str,
        splits: Vec<Split>,
    ) -> Transaction {
        Transaction {
            id: TransactionId::seed(id),
            date,
            account_id: AccountId::seed(account),
            status: if id.is_multiple_of(2) {
                TransactionStatus::Cleared
            } else {
                TransactionStatus::Open
            },
            is_flagged: false,
            description: Some(memo.to_string()),
            splits,
        }
    }

    /// Account 1 is in AUD and account 2 in BTC; Groceries sits under Food.
    fn ports(transactions: Vec<Transaction>) -> InMemoryPorts {
        InMemoryPorts {
            transactions: InMemoryTransactions { transactions },
            reads: InMemoryTransactionReads {
                accounts: vec![
                    AccountRef {
                        id: AccountId::seed(1),
                        name: "Everyday".to_string(),
                        unit: UnitId::SEED_AUD,
                        takes_transactions: true,
                    },
                    AccountRef {
                        id: AccountId::seed(2),
                        name: "Wallet".to_string(),
                        unit: UnitId::SEED_BTC,
                        takes_transactions: true,
                    },
                ],
                categories: vec![
                    category(FOOD, "Food", None),
                    category(GROCERIES, "Groceries", Some(FOOD)),
                    category(SALARY, "Salary", None),
                ],
                payees: vec![PayeeRef {
                    id: PayeeId::seed(1),
                    name: "Coles".to_string(),
                    aliases: Vec::new(),
                    is_active: true,
                }],
                tags: Vec::new(),
                units: vec![unit(UnitId::SEED_AUD, "AUD"), unit(UnitId::SEED_BTC, "BTC")],
            },
        }
    }

    fn world() -> InMemoryPorts {
        ports(vec![
            transaction(
                1,
                Date::ymd(2026, 1, 5),
                1,
                "Weekly shop",
                vec![
                    split("-80.00", GROCERIES, Some(1), &[1]),
                    split("-20.00", FOOD, None, &[1, 2]),
                ],
            ),
            transaction(
                2,
                Date::ymd(2026, 1, 31),
                1,
                "Pay",
                vec![split("3000.00", SALARY, None, &[])],
            ),
            transaction(
                3,
                Date::ymd(2026, 2, 2),
                2,
                "Coffee",
                vec![split("-0.0001", FOOD, Some(1), &[])],
            ),
        ])
    }

    fn search(ports: &InMemoryPorts, arguments: Value) -> Value {
        tools()
            .remove(0)
            .call(ports, arguments, DAY)
            .expect("the arguments decode")
    }

    fn ids(page: &Value) -> Vec<String> {
        page["transactions"]
            .as_array()
            .expect("a list of Transactions")
            .iter()
            .filter_map(|transaction| transaction["id"].as_str().map(str::to_string))
            .collect()
    }

    fn id(n: u32) -> String {
        TransactionId::seed(n).to_string()
    }

    #[test]
    fn with_no_filters_every_transaction_reads_newest_first() {
        let page = search(&world(), json!({}));

        assert_eq!(ids(&page), [id(3), id(2), id(1)]);
        assert_eq!(page["total_count"], json!(3));
        assert_eq!(page["next_cursor"], Value::Null);
    }

    #[test]
    fn a_transaction_reads_with_its_splits_unit_and_iso_date() {
        let page = search(&world(), json!({ "memo": "weekly" }));

        assert_eq!(
            page["transactions"][0],
            json!({
                "id": id(1),
                "date": "2026-01-05",
                "account_id": AccountId::seed(1).to_string(),
                "status": "open",
                "is_flagged": false,
                "memo": "Weekly shop",
                "amount": "-100.00",
                "partial": false,
                "total": "-100.00",
                "unit": { "id": UnitId::SEED_AUD.to_string(), "code": "AUD" },
                "splits": [
                    { "index": 0, "amount": "-80.00", "category_id": CategoryId::seed(GROCERIES).to_string(),
                      "payee_id": PayeeId::seed(1).to_string(),
                      "tag_ids": [TagId::seed(1).to_string()] },
                    { "index": 1, "amount": "-20.00", "category_id": CategoryId::seed(FOOD).to_string(),
                      "payee_id": null,
                      "tag_ids": [TagId::seed(1).to_string(), TagId::seed(2).to_string()] },
                ],
            })
        );
    }

    #[test]
    fn a_category_filter_takes_its_descendants_and_sums_the_matching_splits() {
        let page = search(
            &world(),
            json!({ "category_id": CategoryId::seed(FOOD).to_string(), "account_id": AccountId::seed(1).to_string() }),
        );

        assert_eq!(ids(&page), [id(1)]);
        assert_eq!(page["transactions"][0]["amount"], json!("-100.00"));

        let groceries = search(
            &world(),
            json!({ "category_id": CategoryId::seed(GROCERIES).to_string() }),
        );
        assert_eq!(groceries["transactions"][0]["amount"], json!("-80.00"));
        assert_eq!(groceries["transactions"][0]["partial"], json!(true));
    }

    #[test]
    fn the_filters_agree_with_the_pages_query() {
        let ports = world();
        let filters = TransactionFilters {
            payee_id: Some(PayeeId::seed(1)),
            from: Some(Date::ymd(2026, 1, 1)),
            to: Some(Date::ymd(2026, 2, 28)),
            ..TransactionFilters::defaults(Date::ymd(2026, 2, 28))
        };
        let transactions = in_order(&ports);
        let screen: Vec<(String, String)> = query(&ports, &transactions, &filters, "")
            .rows
            .iter()
            .map(|row| (row.transaction.id.to_string(), row.amount.to_string()))
            .collect();

        let page = search(
            &ports,
            json!({ "payee_id": PayeeId::seed(1).to_string(), "from": "2026-01-01", "to": "2026-02-28" }),
        );

        let read: Vec<(String, String)> = page["transactions"]
            .as_array()
            .expect("a list of Transactions")
            .iter()
            .map(|row| {
                (
                    row["id"].as_str().unwrap_or_default().to_string(),
                    row["amount"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        assert_eq!(read, screen);
        assert_eq!(read.len(), 2);
    }

    #[test]
    fn tag_status_memo_and_amount_range_narrow_the_search() {
        let ports = world();

        assert_eq!(
            ids(&search(
                &ports,
                json!({ "tag_id": TagId::seed(2).to_string() })
            )),
            [id(1)]
        );
        assert_eq!(
            ids(&search(&ports, json!({ "status": "cleared" }))),
            [id(2)]
        );
        assert_eq!(
            ids(&search(&ports, json!({ "memo": "  COFFEE " }))),
            [id(3)]
        );
        assert_eq!(
            ids(&search(
                &ports,
                json!({ "min_amount": "-100", "max_amount": "-0.0001" })
            )),
            [id(3), id(1)]
        );
        assert_eq!(ids(&search(&ports, json!({ "min_amount": "0" }))), [id(2)]);
    }

    #[test]
    fn an_id_that_names_no_row_matches_nothing() {
        let page = search(
            &world(),
            json!({ "account_id": AccountId::seed(99).to_string() }),
        );

        assert_eq!(page["total_count"], json!(0));
    }

    /// `count` Transactions on account 1, two a day going back from 2026-06-30.
    fn many(count: u32) -> InMemoryPorts {
        ports(
            (1..=count)
                .map(|n| {
                    let day = Date::ymd(2026, 6, 30).add_days(-((n / 2) as i32));
                    transaction(
                        n,
                        day,
                        1,
                        "Shop",
                        vec![split("-1.00", GROCERIES, None, &[])],
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn a_page_holds_100_by_default_and_500_at_most() {
        let ports = many(620);

        let default = search(&ports, json!({}));
        let capped = search(&ports, json!({ "limit": 10_000 }));

        assert_eq!(ids(&default).len(), DEFAULT_LIMIT);
        assert_eq!(ids(&capped).len(), MAX_LIMIT);
        assert_eq!(default["total_count"], json!(620));
        assert_eq!(capped["total_count"], json!(620));
    }

    #[test]
    fn following_the_cursor_reads_every_transaction_once_in_order() {
        let ports = many(250);
        let mut read = Vec::new();
        let mut arguments = json!({ "limit": 100 });
        let mut pages = 0;

        loop {
            let page = search(&ports, arguments.clone());
            assert_eq!(page["total_count"], json!(250));
            read.extend(ids(&page));
            pages += 1;
            match page["next_cursor"].as_str() {
                Some(cursor) => arguments["cursor"] = json!(cursor),
                None => break,
            }
        }

        let all = ids(&search(&ports, json!({ "limit": 500 })));
        assert_eq!(pages, 3);
        assert_eq!(read, all);
    }

    #[test]
    fn a_cursor_holds_its_place_when_a_newer_transaction_is_added() {
        let mut ports = many(20);
        let first = search(&ports, json!({ "limit": 5 }));
        let cursor = first["next_cursor"]
            .as_str()
            .expect("more pages")
            .to_string();
        let expected = ids(&search(&ports, json!({ "limit": 5, "cursor": cursor })));

        ports.transactions.transactions.push(transaction(
            999,
            Date::ymd(2026, 12, 1),
            1,
            "Late",
            vec![split("-1.00", GROCERIES, None, &[])],
        ));
        let second = search(&ports, json!({ "limit": 5, "cursor": cursor }));

        assert_eq!(ids(&second), expected);
        assert_eq!(second["total_count"], json!(21));
    }

    fn refused(tool: usize, arguments: Value) -> String {
        match tools().remove(tool).call(&world(), arguments, DAY) {
            Err(lib_viper::Error::ToolJson(error)) => error.to_string(),
            other => panic!("refused as bad arguments, found {other:?}"),
        }
    }

    #[test]
    fn an_id_that_isnt_an_id_is_refused_as_bad_arguments() {
        let detail = refused(0, json!({ "account_id": "Everyday" }));

        assert!(!detail.is_empty());
    }

    #[test]
    fn a_bad_amount_cursor_or_reversed_range_is_refused() {
        assert!(refused(0, json!({ "min_amount": "ten" })).contains("min_amount"));
        assert!(refused(0, json!({ "cursor": "page-2" })).contains("cursor"));
        assert!(refused(0, json!({ "from": "2026-02-01", "to": "2026-01-01" })).contains("after"));
        assert!(refused(0, json!({ "from": "1 Jan 2026" })).contains("YYYY-MM-DD"));
    }

    fn totals(arguments: Value) -> Value {
        tools()
            .remove(1)
            .call(&world(), arguments, DAY)
            .expect("the arguments decode")
    }

    #[test]
    fn totals_by_category_are_each_splits_own_category_one_per_unit() {
        let result =
            totals(json!({ "from": "2026-01-01", "to": "2026-12-31", "group_by": "category" }));

        let aud = json!({ "id": UnitId::SEED_AUD.to_string(), "code": "AUD" });
        let btc = json!({ "id": UnitId::SEED_BTC.to_string(), "code": "BTC" });
        let mut expected = vec![
            (
                CategoryId::seed(FOOD).to_string(),
                json!([
                    { "amount": "-20.00", "unit": aud },
                    { "amount": "-0.0001", "unit": btc },
                ]),
            ),
            (
                CategoryId::seed(GROCERIES).to_string(),
                json!([{ "amount": "-80.00", "unit": aud }]),
            ),
            (
                CategoryId::seed(SALARY).to_string(),
                json!([{ "amount": "3000.00", "unit": aud }]),
            ),
        ];
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        let expected: Vec<Value> = expected
            .into_iter()
            .map(|(key, totals)| json!({ "key": key, "totals": totals }))
            .collect();
        assert_eq!(result["groups"], json!(expected));
        assert_eq!(result["group_by"], json!("category"));
    }

    #[test]
    fn totals_by_month_payee_and_tag() {
        let aud = json!({ "id": UnitId::SEED_AUD.to_string(), "code": "AUD" });
        let btc = json!({ "id": UnitId::SEED_BTC.to_string(), "code": "BTC" });

        let months =
            totals(json!({ "from": "2026-01-01", "to": "2026-02-28", "group_by": "month" }));
        assert_eq!(
            months["groups"],
            json!([
                { "key": "2026-01", "totals": [{ "amount": "2900.00", "unit": aud }] },
                { "key": "2026-02", "totals": [{ "amount": "-0.0001", "unit": btc }] },
            ])
        );

        let payees =
            totals(json!({ "from": "2026-01-01", "to": "2026-01-31", "group_by": "payee" }));
        assert_eq!(
            payees["groups"],
            json!([
                { "key": PayeeId::seed(1).to_string(), "totals": [{ "amount": "-80.00", "unit": aud }] },
                { "key": null, "totals": [{ "amount": "2980.00", "unit": aud }] },
            ])
        );

        let tags = totals(json!({ "from": "2026-01-01", "to": "2026-01-31", "group_by": "tag" }));
        let tag = |n: u32| TagId::seed(n).to_string();
        assert_eq!(
            tags["groups"],
            json!([
                { "key": tag(1), "totals": [{ "amount": "-100.00", "unit": aud }] },
                { "key": tag(2), "totals": [{ "amount": "-20.00", "unit": aud }] },
                { "key": null, "totals": [{ "amount": "3000.00", "unit": aud }] },
            ])
        );
    }

    #[test]
    fn totals_read_only_the_range() {
        let result =
            totals(json!({ "from": "2026-01-06", "to": "2026-01-31", "group_by": "month" }));

        assert_eq!(result["groups"][0]["totals"][0]["amount"], json!("3000.00"));
        assert_eq!(result["from"], json!("2026-01-06"));
    }

    #[test]
    fn totals_need_a_range_of_at_most_five_years() {
        let five_years =
            totals(json!({ "from": "2021-01-01", "to": "2026-01-01", "group_by": "month" }));
        assert!(five_years["groups"].is_array());

        assert!(
            refused(
                1,
                json!({ "from": "2021-01-01", "to": "2026-01-02", "group_by": "month" })
            )
            .contains("5 years")
        );
        assert!(refused(1, json!({ "group_by": "month" })).contains("from"));
        assert!(
            refused(
                1,
                json!({ "from": "2026-02-01", "to": "2026-01-01", "group_by": "tag" })
            )
            .contains("after")
        );
        assert!(
            refused(
                1,
                json!({ "from": "2026-01-01", "to": "2026-02-01", "group_by": "account" })
            )
            .contains("account")
        );
    }

    #[test]
    fn both_are_read_tools_of_the_transactions_domain_with_their_arguments_schema() {
        let tools = tools();

        let names: Vec<&str> = tools.iter().map(|tool| tool.descriptor().name).collect();
        assert_eq!(names, ["search_transactions", "spending_totals"]);
        for tool in &tools {
            assert_eq!(tool.descriptor().domain, "transactions");
            assert!(tool.descriptor().annotations.read_only);
            assert_eq!(
                tool.descriptor().input_schema["type"],
                "object",
                "{}",
                tool.descriptor().name
            );
        }
        assert!(tools[0].descriptor().input_schema["properties"]["cursor"].is_object());
        assert!(tools[1].descriptor().input_schema["properties"]["group_by"].is_object());
        assert_eq!(
            tools[1].descriptor().input_schema["required"],
            json!(["from", "to", "group_by"])
        );
    }
}
