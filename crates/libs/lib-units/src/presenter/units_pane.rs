//! The detail pane the Units page docks at X-Large (DESKTOP-125, DESKTOP-140): the Units table's
//! selected Unit's UNIT, PRICE HISTORY, PRICE SOURCE, PRICE and ACCOUNTS groups, then its own
//! ACTIVITY. Built only while docked, as part of the table's view model. Its types are shared with
//! `lib-prices`' Price Sources table, whose pane holds a source's PRICE SOURCE and VALUES; the
//! Client draws the focused table's.

use lib_core::{Money, Timestamp, UnitId};
use lib_locale::Label as _;
use lib_locale::format::{AmountStyle, ago, format_amount};
use lib_viper::view::count;

use super::fetch_text::last_fetch_text;
use super::price_history::PriceHistory;
use super::unit_prices::price_figures;
use super::units_page::{ActivityLine, MenuAction, PricedUnit, UnitsPageEvent, UnitsRow};
use super::updates_label;
use crate::protocols::{UnitPricing, UnitsPorts};
use crate::{PriceLink, PricingState, UnitRow, msg};

/// The ✗ before LAST UPDATED for a source that hasn't fetched yet. A glyph, not a Message; both
/// Clients draw it from here.
pub const NOT_FETCHED_GLYPH: &str = "\u{2717}";

/// The pane's groups in drawn order. Not `Eq`: PRICE HISTORY's sparkline is plain numbers.
/// Its buttons send `E`, the event of the table it docks beside.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailPane<E = UnitsPageEvent> {
    pub groups: Vec<PaneGroup<E>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PaneGroup<E = UnitsPageEvent> {
    Unit(UnitGroup<E>),
    /// PRICE HISTORY, between UNIT and PRICE SOURCE (#1386).
    History(Box<PriceHistory>),
    Source(SourceGroup<E>),
    Price(PriceGroup),
    Accounts(AccountsGroup),
    Values(ValuesGroup),
    Activity(ActivityGroup),
}

impl<E> PaneGroup<E> {
    /// A stable name for the group, for a Client's element ids and tests.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Unit(_) => "unit",
            Self::History(_) => "history",
            Self::Source(_) => "source",
            Self::Price(_) => "price",
            Self::Accounts(_) => "accounts",
            Self::Values(_) => "values",
            Self::Activity(_) => "activity",
        }
    }
}

/// One fact row: a label over a right-aligned value, monospace for a URL part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub value: String,
    pub mono: bool,
}

impl Fact {
    pub fn plain(label: String, value: String) -> Self {
        Self {
            label,
            value,
            mono: false,
        }
    }

    pub fn mono(label: String, value: String) -> Self {
        Self {
            label,
            value,
            mono: true,
        }
    }
}

/// A pane button and the event its click sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneButton<E = UnitsPageEvent> {
    /// A stable name (`edit-unit`, `add-source`), for a Client's element ids and tests.
    pub slug: &'static str,
    pub label: String,
    pub event: E,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitGroup<E = UnitsPageEvent> {
    pub heading: String,
    /// `btc · Bitcoin`.
    pub title: String,
    /// `Crypto · valued in aud`.
    pub meta: String,
    /// FLAGS, Used by and Precision.
    pub facts: Vec<Fact>,
    pub buttons: Vec<PaneButton<E>>,
}

/// PRICE SOURCE: a selected Unit's linked source (no title), or a selected Price Source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGroup<E = UnitsPageEvent> {
    pub heading: String,
    /// The selected source's name; `None` for a selected Unit's link.
    pub title: Option<String>,
    /// `built-in · prices Crypto · key not needed`; `None` for a Unit's link.
    pub meta: Option<String>,
    pub facts: Vec<Fact>,
    pub note: Option<String>,
    /// What its provider's terms ask shown: "Powered by CoinGecko" on CoinGecko and every Unit it
    /// prices, and on Yahoo Finance's own pane that its API is unofficial (ADR-0043).
    pub attribution: Option<String>,
    pub buttons: Vec<PaneButton<E>>,
}

/// PRICE: a selected Unit's last price and its age, week change and 52-week range, as the Unit
/// prices view heads its chart with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceGroup {
    pub heading: String,
    /// Empty with no Weekly Prices.
    pub facts: Vec<Fact>,
    /// What shows with no Weekly Prices.
    pub empty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountsGroup {
    pub heading: String,
    pub rows: Vec<AccountLine>,
    /// The bold Total closing the list; `None` with no Accounts.
    pub total: Option<AccountLine>,
    /// What shows with no Accounts.
    pub empty: Option<String>,
}

/// An Account held in the Unit: name over type, the balance over its value in the quote Unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountLine {
    pub name: String,
    pub kind: String,
    /// `0.4120 btc`.
    pub balance: String,
    /// The balance at the Unit's last price, `61,063.11 aud`; `None` without a price.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValuesGroup {
    pub heading: String,
    pub rows: Vec<ValueLine>,
    pub note: Option<String>,
    /// What shows while no Unit uses the source.
    pub empty: Option<String>,
}

/// A Unit the source prices: `code · name` over its symbol and quote, its last price over its age.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueLine {
    pub code: String,
    pub name: String,
    /// What the source calls the Unit, with its label; `None` for a Unit priced by hand.
    pub symbol: Option<(String, String)>,
    /// `quoted in aud`.
    pub quoted_in: String,
    /// The symbol, then the quote: `symbol bitcoin · quoted in aud`.
    pub detail: String,
    pub price: String,
    pub age: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityGroup {
    pub heading: String,
    pub lines: Vec<ActivityLine>,
    pub note: String,
}

/// What the pane reads, gathered once per view model.
pub(super) struct PaneInput<'a> {
    pub ports: &'a dyn UnitsPorts,
    pub units: &'a [UnitRow],
    pub base: UnitId,
    /// The table's own outcomes.
    pub activity: &'a [ActivityLine],
    pub now: Timestamp,
    /// The selected Unit's PRICE HISTORY, which the page builds for its own section too.
    pub history: Option<&'a PriceHistory>,
    /// What the pane shows of pricing: the Last fetch facts, and whether fetching is offered.
    pub pricing: &'a dyn UnitPricing,
}

/// The Units table's pane for its selected `unit`, with how the page found it priced.
pub(super) fn unit_pane(input: &PaneInput<'_>, unit: Option<&PricedUnit<'_>>) -> DetailPane {
    let groups = match unit {
        Some(PricedUnit { unit, state }) => {
            std::iter::once(PaneGroup::Unit(unit_group(input, unit, state)))
                .chain(
                    input
                        .history
                        .map(|history| PaneGroup::History(Box::new(history.clone()))),
                )
                .chain([
                    PaneGroup::Source(linked_source(input, unit, state)),
                    PaneGroup::Price(price_group(input, unit)),
                    PaneGroup::Accounts(accounts_group(input, unit)),
                ])
                .collect()
        }
        None => Vec::new(),
    };
    with_activity(input, groups)
}

/// `groups`, then the table's ACTIVITY.
fn with_activity(input: &PaneInput<'_>, groups: Vec<PaneGroup>) -> DetailPane {
    with_activity_of(input.activity, groups)
}

/// `groups`, then a table's ACTIVITY of `activity`: the Units table's or the Price Sources
/// table's.
pub fn with_activity_of<E>(
    activity: &[ActivityLine],
    mut groups: Vec<PaneGroup<E>>,
) -> DetailPane<E> {
    groups.push(PaneGroup::Activity(ActivityGroup {
        heading: msg::units_pane_activity(),
        lines: activity.to_vec(),
        note: msg::units_pane_activity_note(),
    }));
    DetailPane { groups }
}

fn unit_of(units: &[UnitRow], id: UnitId) -> Option<&UnitRow> {
    units.iter().find(|unit| unit.id == id)
}

fn code_of(units: &[UnitRow], id: UnitId) -> String {
    unit_of(units, id)
        .map(|unit| unit.code.clone())
        .unwrap_or_default()
}

/// An amount at the Precision of the Unit it is in, followed by that Unit's code:
/// `148,212.40 aud`. A Unit that is gone, a quote mid-delete, leaves the amount at its own places.
pub fn amount(money: &Money, unit: Option<&UnitRow>) -> String {
    let (style, code) = unit.map_or((AmountStyle::own(), ""), |unit| {
        (
            AmountStyle::fixed(unit.precision.places()),
            unit.code.as_str(),
        )
    });
    format!("{} {code}", format_amount(money, style).text)
}

/// `✗ Not fetched yet`, for a source or Unit with no price fetched.
pub fn not_fetched() -> String {
    format!("{NOT_FETCHED_GLYPH} {}", msg::units_not_fetched_yet())
}

/// The buttons for `actions`, each sent as `event` builds it.
pub fn buttons<E>(actions: &[MenuAction], event: impl Fn(MenuAction) -> E) -> Vec<PaneButton<E>> {
    actions
        .iter()
        .map(|action| PaneButton {
            slug: action.slug(),
            label: action.pane_label(),
            event: event(*action),
        })
        .collect()
}

fn unit_group(input: &PaneInput<'_>, unit: &UnitRow, state: &PricingState) -> UnitGroup {
    let holdings = input.ports.holdings().unit_holdings(unit.id);
    let transactions: u32 = holdings.iter().map(|holding| holding.transactions).sum();
    let flags = if unit.id == input.base {
        msg::units_flag_base()
    } else if !unit.is_active {
        msg::units_inactive()
    } else {
        msg::units_none()
    };
    let base = Some(code_of(input.units, input.base))
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| unit.code.clone());
    UnitGroup {
        heading: msg::units_pane_unit(),
        title: msg::units_pane_title(&unit.code, &unit.name),
        meta: msg::units_pane_meta(&unit.kind.label(), &base),
        facts: vec![
            Fact::plain(msg::units_column_flags(), flags),
            Fact::plain(
                msg::units_pane_used_by(),
                msg::units_pane_used_by_value(count(holdings.len()), i64::from(transactions)),
            ),
            Fact::plain(msg::units_field_precision(), unit.precision.to_string()),
        ],
        buttons: buttons(
            &MenuAction::for_unit(unit, state, input.pricing.fetches(), unit.id == input.base),
            |action| UnitsPageEvent::Action(action, UnitsRow::Unit(unit.id)),
        ),
    }
}

/// A selected Unit's PRICE SOURCE: the source its link names with the Unit's own last price and
/// Open source, which shows that source in the Price Sources table, or while it has no source the
/// last price set by hand and Add price source.
fn linked_source(input: &PaneInput<'_>, unit: &UnitRow, state: &PricingState) -> SourceGroup {
    let heading = msg::units_price_sources_heading();
    let quote = unit_of(input.units, unit.quote);
    let last_price = Fact::plain(
        msg::units_pane_last_price(),
        unit.last_price()
            .map_or_else(msg::units_none, |price| amount(&price.close, quote)),
    );
    let Some(link) = &unit.link else {
        return SourceGroup {
            heading,
            title: None,
            meta: None,
            facts: vec![
                Fact::plain(msg::units_column_source(), msg::units_source_none()),
                last_price,
                Fact::plain(
                    msg::units_column_last_updated(),
                    unit.last_price().map_or_else(msg::units_none, |price| {
                        ago(input.now.since(price.written_at))
                    }),
                ),
            ],
            note: None,
            attribution: None,
            buttons: vec![PaneButton {
                slug: "add-source",
                label: msg::units_pane_add_source(),
                event: UnitsPageEvent::NewPriceSource,
            }],
        };
    };
    let Some(source) = state.source() else {
        return not_on_device(input, unit, link, heading, last_price);
    };
    let is_base = unit.id == input.base;
    let mut facts = vec![Fact::plain(msg::units_column_source(), source.name.clone())];
    if let Some(note) = &source.note {
        facts.push(Fact::plain(msg::units_pane_note(), note.clone()));
    }
    if let Some(address) = &source.address {
        facts.push(Fact::mono(msg::units_pane_url(), address.clone()));
    }
    // The base Unit is dormant on its source: it fetches nothing, so Updates and Last fetch would
    // describe a fetch that never happens.
    if is_base {
        facts.push(Fact::plain(
            msg::units_column_price_source(),
            msg::units_pane_base_not_priced(),
        ));
    } else {
        facts.push(Fact::plain(
            msg::units_price_source_field_updates(),
            updates_label(source.updates),
        ));
    }
    facts.push(last_price);
    facts.push(Fact::plain(
        msg::units_column_last_updated(),
        unit.last_price()
            .map_or_else(not_fetched, |price| ago(input.now.since(price.written_at))),
    ));
    if let Some(last) = input.pricing.unit_fetch(unit).last.filter(|_| !is_base) {
        facts.push(Fact::plain(
            msg::units_pane_last_fetch(),
            last_fetch_text(&last, input.now),
        ));
    }
    SourceGroup {
        heading,
        title: None,
        meta: None,
        facts,
        note: None,
        attribution: source.attribution.clone(),
        buttons: vec![PaneButton {
            slug: "open-source",
            label: msg::units_pane_open_source(),
            event: UnitsPageEvent::OpenSource(Some(unit.id)),
        }],
    }
}

/// A selected Unit's PRICE SOURCE while its link names a source this device lacks: the name so
/// marked, its last price and age, and Add price source… to add it under that name.
fn not_on_device(
    input: &PaneInput<'_>,
    unit: &UnitRow,
    link: &PriceLink,
    heading: String,
    last_price: Fact,
) -> SourceGroup {
    SourceGroup {
        heading,
        title: None,
        meta: None,
        facts: vec![
            Fact::plain(
                msg::units_column_source(),
                msg::units_source_not_on_device(&link.source),
            ),
            last_price,
            Fact::plain(
                msg::units_column_last_updated(),
                unit.last_price().map_or_else(msg::units_none, |price| {
                    ago(input.now.since(price.written_at))
                }),
            ),
        ],
        note: Some(msg::units_pane_not_on_device_note()),
        attribution: None,
        buttons: vec![PaneButton {
            slug: "add-linked-source",
            label: msg::units_pane_add_linked_source(),
            event: UnitsPageEvent::AddLinkedSource(unit.id),
        }],
    }
}

/// A selected Unit's PRICE figures, or the empty Message before its first Weekly Price.
fn price_group(input: &PaneInput<'_>, unit: &UnitRow) -> PriceGroup {
    let priced = !unit.prices.is_empty();
    PriceGroup {
        heading: msg::units_pane_price(),
        facts: if priced {
            price_figures(unit, unit_of(input.units, unit.quote), input.now)
        } else {
            Vec::new()
        },
        empty: (!priced).then(msg::units_pane_price_none),
    }
}

/// The Accounts held in `unit`, each valued at the Unit's last price in its quote Unit.
fn accounts_group(input: &PaneInput<'_>, unit: &UnitRow) -> AccountsGroup {
    let holdings = input.ports.holdings().unit_holdings(unit.id);
    let quote = unit_of(input.units, unit.quote);
    let line = |name: String, kind: String, balance: &Money| AccountLine {
        name,
        kind,
        balance: amount(balance, Some(unit)),
        value: unit.last_price().map(|price| {
            let precision = quote.map_or(unit.precision, |quote| quote.precision);
            amount(&price.value(balance, precision), quote)
        }),
    };
    let total = (!holdings.is_empty()).then(|| {
        let sum = Money(
            holdings
                .iter()
                .map(|holding| holding.balance.0.clone())
                .sum(),
        );
        line(msg::units_pane_accounts_total(), String::new(), &sum)
    });
    AccountsGroup {
        heading: msg::units_pane_accounts(),
        empty: holdings.is_empty().then(msg::units_pane_accounts_none),
        rows: holdings
            .into_iter()
            .map(|holding| line(holding.name, holding.kind.label(), &holding.balance))
            .collect(),
        total,
    }
}
