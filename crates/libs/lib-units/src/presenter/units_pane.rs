//! The detail pane the Units page docks at X-Large (DESKTOP-125, DESKTOP-140): the Units table's
//! selected Unit's UNIT, PRICE HISTORY, PRICE SOURCE, PRICE and ACCOUNTS groups, or the Price
//! Sources table's selected source's PRICE SOURCE and VALUES, then that table's own ACTIVITY. Built
//! only while docked, as part of each table's view model; the Client draws the focused table's.

use lib_core::{Money, Timestamp, UnitId};
use lib_locale::Label as _;
use lib_locale::format::{AmountStyle, ago, format_amount};
use lib_viper::view::count;

use super::fetch_text::{Asked, last_fetch_text};
use super::price_history::PriceHistory;
use super::price_sources_table::{PriceSourcesTableEvent, SourceKind};
use super::unit_prices::price_figures;
use super::units_page::{ActivityLine, MenuAction, UnitsPageEvent, UnitsRow};
use super::{joined, updates_label};
use crate::fetching::PriceFetching;
use crate::protocols::{KeyState, SourceCatalogue, UnitsPorts};
use crate::{MANUAL_ENTRY, PriceSource, PriceSourceAuth, SourceOrigin, UnitRow, last_fetched, msg};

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
    pub(super) fn plain(label: String, value: String) -> Self {
        Self {
            label,
            value,
            mono: false,
        }
    }

    fn mono(label: String, value: String) -> Self {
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
    /// `built-in · prices Crypto · key not needed`; `None` for Manual entry and a Unit's link.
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
    /// The device's Price Sources, with their keys.
    pub catalogue: &'a SourceCatalogue,
    pub units: &'a [UnitRow],
    pub sources: &'a [PriceSource<'a>],
    pub base: UnitId,
    /// The table's own outcomes.
    pub activity: &'a [ActivityLine],
    pub now: Timestamp,
    /// The selected Unit's PRICE HISTORY, which the page builds for its own section too.
    pub history: Option<&'a PriceHistory>,
    /// The Client's fetching state, for the Last fetch facts; `None` with no fetching.
    pub fetching: Option<&'a PriceFetching>,
}

/// The Units table's pane for its selected `unit`.
pub(super) fn unit_pane(input: &PaneInput<'_>, unit: Option<&UnitRow>) -> DetailPane {
    let groups = match unit {
        Some(unit) => std::iter::once(PaneGroup::Unit(unit_group(input, unit)))
            .chain(
                input
                    .history
                    .map(|history| PaneGroup::History(Box::new(history.clone()))),
            )
            .chain([
                PaneGroup::Source(linked_source(input, unit)),
                PaneGroup::Price(price_group(input, unit)),
                PaneGroup::Accounts(accounts_group(input, unit)),
            ])
            .collect(),
        None => Vec::new(),
    };
    with_activity(input, groups)
}

/// The Price Sources table's pane for its selected `source`.
pub(super) fn source_pane(
    input: &PaneInput<'_>,
    source: Option<&PriceSource<'_>>,
) -> DetailPane<PriceSourcesTableEvent> {
    let groups = match source {
        Some(source) => vec![
            PaneGroup::Source(source_group(input, source)),
            PaneGroup::Values(values_group(input, source)),
        ],
        None => Vec::new(),
    };
    with_activity(input, groups)
}

/// `groups`, then the table's ACTIVITY.
fn with_activity<E>(input: &PaneInput<'_>, mut groups: Vec<PaneGroup<E>>) -> DetailPane<E> {
    groups.push(PaneGroup::Activity(ActivityGroup {
        heading: msg::units_pane_activity(),
        lines: input.activity.to_vec(),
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
pub(super) fn amount(money: &Money, unit: Option<&UnitRow>) -> String {
    let (style, code) = unit.map_or((AmountStyle::own(), ""), |unit| {
        (
            AmountStyle::fixed(unit.precision.places()),
            unit.code.as_str(),
        )
    });
    format!("{} {code}", format_amount(money, style).text)
}

fn not_fetched() -> String {
    format!("{NOT_FETCHED_GLYPH} {}", msg::units_not_fetched_yet())
}

/// The buttons for `actions`, each sent as `event` builds it.
fn buttons<E>(actions: &[MenuAction], event: impl Fn(MenuAction) -> E) -> Vec<PaneButton<E>> {
    actions
        .iter()
        .map(|action| PaneButton {
            slug: action.slug(),
            label: action.pane_label(),
            event: event(*action),
        })
        .collect()
}

fn unit_group(input: &PaneInput<'_>, unit: &UnitRow) -> UnitGroup {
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
            &MenuAction::for_unit(
                unit,
                input.sources.iter().any(|source| unit.link.names(source)),
                input.fetching.is_some(),
            ),
            |action| UnitsPageEvent::Action(action, UnitsRow::Unit(unit.id)),
        ),
    }
}

/// A selected Unit's PRICE SOURCE: the source its link names with the Unit's own last price and
/// Open source, which shows that source in the Price Sources table, or while it sits on Manual
/// entry the last price set by hand and Add price source.
fn linked_source(input: &PaneInput<'_>, unit: &UnitRow) -> SourceGroup {
    let heading = msg::units_price_sources_heading();
    let quote = unit_of(input.units, unit.link.quote);
    let last_price = Fact::plain(
        msg::units_pane_last_price(),
        unit.last_price()
            .map_or_else(msg::units_none, |price| amount(&price.close, quote)),
    );
    let source = (!unit.link.is_manual())
        .then(|| input.sources.iter().find(|source| unit.link.names(source)))
        .flatten();
    let Some(source) = source else {
        if !unit.link.is_manual() {
            return not_on_device(input, unit, heading, last_price);
        }
        return SourceGroup {
            heading,
            title: None,
            meta: None,
            facts: vec![
                Fact::plain(
                    msg::units_column_source(),
                    lib_locale::msg::price_source_manual_entry(),
                ),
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
    let mut facts = vec![
        Fact::plain(msg::units_column_source(), source.name.to_string()),
        Fact::mono(
            msg::units_pane_url(),
            source
                .endpoint()
                .map_or_else(msg::units_none, |endpoint| endpoint.address.to_string()),
        ),
        Fact::plain(
            msg::units_price_source_field_updates(),
            updates_label(source.updates),
        ),
        last_price,
        Fact::plain(
            msg::units_column_last_updated(),
            unit.last_price()
                .map_or_else(not_fetched, |price| ago(input.now.since(price.written_at))),
        ),
    ];
    if let Some(last) = input
        .fetching
        .and_then(|fetching| fetching.unit_fetch(unit, source))
    {
        let quote = quote.map(|quote| quote.code.as_str()).unwrap_or_default();
        let asked = Asked {
            symbol: &unit.link.symbol,
            quote,
        };
        facts.push(Fact::plain(
            msg::units_pane_last_fetch(),
            last_fetch_text(last, input.now, source.name, Some(asked)),
        ));
    }
    SourceGroup {
        heading,
        title: None,
        meta: None,
        facts,
        note: None,
        attribution: attribution(source, false),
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
                msg::units_source_not_on_device(&unit.link.source),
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

/// A selected Price Source's PRICE SOURCE: what its Edit Dialog shows, read-only. Manual entry has
/// only its title and note: it is neither edited nor deleted.
fn source_group(
    input: &PaneInput<'_>,
    source: &PriceSource<'_>,
) -> SourceGroup<PriceSourcesTableEvent> {
    let heading = msg::units_price_sources_heading();
    let kind = SourceKind::of(source);
    let Some(endpoint) = source.endpoint() else {
        return SourceGroup {
            heading,
            title: Some(source.name.to_string()),
            meta: None,
            facts: Vec::new(),
            note: Some(msg::units_pane_manual_note()),
            attribution: None,
            buttons: Vec::new(),
        };
    };
    let (origin, kinds, source_fact) = match source.origin {
        SourceOrigin::BuiltIn(built_in) => (
            msg::units_pane_origin_built_in(),
            built_in
                .kinds
                .iter()
                .map(lib_locale::Label::label)
                .collect::<Vec<_>>()
                .join(", "),
            msg::units_price_source_built_in(source.name),
        ),
        // A Custom source declares no Kinds, so it is offered for every one.
        SourceOrigin::Custom(_) | SourceOrigin::ManualEntry => (
            msg::units_pane_origin_custom(),
            msg::units_pane_every_kind(),
            msg::units_pane_source_custom(source.name),
        ),
    };
    let key = match endpoint.auth {
        PriceSourceAuth::None => msg::units_pane_key_not_needed(),
        PriceSourceAuth::ApiKey { optional: true, .. } => msg::units_pane_key_optional(),
        PriceSourceAuth::ApiKey {
            optional: false, ..
        } => msg::units_pane_key_needed(),
    };
    let mut facts = vec![
        Fact::plain(msg::units_column_source(), source_fact),
        Fact::mono(
            msg::units_price_source_field_address(),
            endpoint.address.to_string(),
        ),
        Fact::mono(
            msg::units_price_source_field_request(),
            endpoint.request.to_string(),
        ),
        Fact::mono(
            msg::units_price_source_field_price_path(),
            endpoint.price_path.to_string(),
        ),
    ];
    let custom = kind == SourceKind::Custom;
    if custom {
        // The key parameter's name, never the key, which shows only as the API key fact below.
        let (auth, key_param) = match &endpoint.auth {
            PriceSourceAuth::None => (msg::units_price_source_auth_none(), msg::units_none()),
            PriceSourceAuth::ApiKey { name, .. } => {
                (msg::units_price_source_auth_api_key(), name.to_string())
            }
        };
        facts.push(Fact::plain(msg::units_price_source_field_auth(), auth));
        facts.push(Fact::mono(
            msg::units_price_source_field_key_param(),
            key_param,
        ));
    }
    if matches!(endpoint.auth, PriceSourceAuth::ApiKey { .. }) {
        let state = match input.catalogue.key_state(source.id) {
            KeyState::Saved => msg::units_pane_api_key_saved(),
            KeyState::NotSet => msg::units_pane_api_key_not_set(),
        };
        facts.push(Fact::plain(msg::units_pane_api_key(), state));
    }
    facts.push(Fact::plain(
        msg::units_price_source_field_updates(),
        updates_label(source.updates),
    ));
    facts.push(Fact::plain(
        msg::units_column_last_updated(),
        last_fetched(input.units, source).map_or_else(not_fetched, |at| ago(input.now.since(at))),
    ));
    if let Some(last) = input
        .fetching
        .and_then(|fetching| fetching.source_fetch(source))
    {
        facts.push(Fact::plain(
            msg::units_pane_last_fetch(),
            last_fetch_text(last, input.now, source.name, None),
        ));
    }
    SourceGroup {
        heading,
        title: Some(source.name.to_string()),
        meta: Some(msg::units_pane_source_meta(&origin, &kinds, &key)),
        facts,
        note: (!custom).then(msg::units_price_source_built_in_help),
        attribution: attribution(source, true),
        buttons: buttons(
            &MenuAction::for_source(kind, input.fetching.is_some()),
            |action| PriceSourcesTableEvent::Action(action, source.id),
        ),
    }
}

/// What `source`'s provider asks shown: CoinGecko's credit on its own pane and every Unit it
/// prices, Yahoo Finance's unofficial note on its own pane (`own_pane`) only.
fn attribution(source: &PriceSource<'_>, own_pane: bool) -> Option<String> {
    match source.origin {
        SourceOrigin::BuiltIn(built_in) if built_in.attribution_everywhere || own_pane => {
            built_in.attribution.map(|text| text())
        }
        SourceOrigin::BuiltIn(_) | SourceOrigin::Custom(_) | SourceOrigin::ManualEntry => None,
    }
}

/// The Units `source` prices.
fn values_group(input: &PaneInput<'_>, source: &PriceSource<'_>) -> ValuesGroup {
    let manual = source.id == MANUAL_ENTRY;
    let rows: Vec<ValueLine> = input
        .units
        .iter()
        .filter(|unit| unit.link.names(source))
        .map(|unit| {
            let quote = unit_of(input.units, unit.link.quote);
            let symbol = (!unit.link.symbol.is_empty())
                .then(|| (msg::units_pane_symbol(), unit.link.symbol.clone()));
            let quoted_in = msg::units_pane_quoted_in(&code_of(input.units, unit.link.quote));
            ValueLine {
                code: unit.code.clone(),
                name: unit.name.clone(),
                detail: joined(
                    symbol
                        .iter()
                        .map(|(label, symbol)| msg::units_pane_symbol_value(label, symbol))
                        .chain([quoted_in.clone()]),
                ),
                symbol,
                quoted_in,
                price: unit
                    .last_price()
                    .map_or_else(msg::units_none, |price| amount(&price.close, quote)),
                age: match unit.last_price() {
                    Some(price) => Some(ago(input.now.since(price.written_at))),
                    None if manual => None,
                    None => Some(not_fetched()),
                },
            }
        })
        .collect();
    let note = (!rows.is_empty() && !manual).then(|| {
        if SourceKind::of(source) == SourceKind::Custom {
            msg::units_pane_values_note_custom()
        } else {
            msg::units_pane_values_note()
        }
    });
    ValuesGroup {
        heading: msg::units_pane_values(),
        empty: rows.is_empty().then(msg::units_pane_values_none),
        rows,
        note,
    }
}

/// A selected Unit's PRICE figures, or the empty Message before its first Weekly Price.
fn price_group(input: &PaneInput<'_>, unit: &UnitRow) -> PriceGroup {
    let priced = !unit.prices.is_empty();
    PriceGroup {
        heading: msg::units_pane_price(),
        facts: if priced {
            price_figures(unit, unit_of(input.units, unit.link.quote), input.now)
        } else {
            Vec::new()
        },
        empty: (!priced).then(msg::units_pane_price_none),
    }
}

/// The Accounts held in `unit`, each valued at the Unit's last price in its quote Unit.
fn accounts_group(input: &PaneInput<'_>, unit: &UnitRow) -> AccountsGroup {
    let holdings = input.ports.holdings().unit_holdings(unit.id);
    let quote = unit_of(input.units, unit.link.quote);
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
