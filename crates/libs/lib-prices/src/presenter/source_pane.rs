//! The Price Sources table's detail pane, docked at X-Large (DESKTOP-125, DESKTOP-140): the
//! selected source's PRICE SOURCE and VALUES, then the table's own ACTIVITY, in the pane types
//! `lib-units`' Units table shares.

use lib_core::{PriceSourceId, Timestamp, UnitId};
use lib_locale::format::ago;
use lib_units::UnitRow;
use lib_units::presenter::{
    ActivityLine, DetailPane, Fact, MenuAction, PaneGroup, SourceGroup, ValueLine, ValuesGroup,
    amount, buttons, joined, not_fetched, updates_label, with_activity_of,
};

use super::fetch_text::last_fetched;
use super::price_sources_table::{SourceKind, source_actions};
use crate::fetching::PriceFetching;
use crate::protocols::{KeyState, SourceCatalogue};
use crate::{PriceSource, PriceSourceAuth, SourceOrigin, msg};

/// What the pane reads, gathered once per view model.
pub(super) struct PaneInput<'a> {
    /// The device's Price Sources, with their keys.
    pub catalogue: &'a SourceCatalogue,
    pub units: &'a [UnitRow],
    /// The table's own outcomes.
    pub activity: &'a [ActivityLine],
    pub now: Timestamp,
    /// The Client's fetching state, for the Last fetch facts; `None` with no fetching.
    pub fetching: Option<&'a PriceFetching>,
    /// Whether a Ledger is open: with none, VALUES says it shows an open Ledger's Units.
    pub ledger_open: bool,
}

fn unit_of(units: &[UnitRow], id: UnitId) -> Option<&UnitRow> {
    units.iter().find(|unit| unit.id == id)
}

fn code_of(units: &[UnitRow], id: UnitId) -> String {
    unit_of(units, id)
        .map(|unit| unit.code.clone())
        .unwrap_or_default()
}

/// The pane for the selected `source`, each button sending `button`'s event on it: shared by the
/// table beside Units and Settings › Price Sources.
pub(super) fn pane_of<E>(
    input: &PaneInput<'_>,
    source: Option<&PriceSource<'_>>,
    button: fn(MenuAction, PriceSourceId) -> E,
) -> DetailPane<E> {
    let groups = match source {
        Some(source) => vec![
            PaneGroup::Source(source_group(input, source, button)),
            PaneGroup::Values(values_group(input, source)),
        ],
        None => Vec::new(),
    };
    with_activity_of(input.activity, groups)
}

/// The Updates fact, shown for every source.
fn updates_fact(source: &PriceSource<'_>) -> Option<Fact> {
    Some(Fact::plain(
        lib_units::msg::units_price_source_field_updates(),
        updates_label(source.updates),
    ))
}

/// A Custom source's note as plain text, none for a built-in or a source with no note.
fn note_fact(source: &PriceSource<'_>) -> Option<Fact> {
    match source.origin {
        SourceOrigin::Custom(custom) => custom
            .note
            .as_deref()
            .map(|note| Fact::plain(msg::prices_price_source_field_note(), note.to_string())),
        SourceOrigin::BuiltIn(_) => None,
    }
}

/// A selected Price Source's PRICE SOURCE: what its Edit Dialog shows, read-only.
fn source_group<E>(
    input: &PaneInput<'_>,
    source: &PriceSource<'_>,
    button: fn(MenuAction, PriceSourceId) -> E,
) -> SourceGroup<E> {
    let heading = lib_units::msg::units_price_sources_heading();
    let actions = source_actions(source, input.fetching.is_some());
    // A request-less Custom source has no request to show, only its title and what it offers.
    let Some(endpoint) = source.endpoint() else {
        return SourceGroup {
            heading,
            title: Some(source.name.to_string()),
            meta: None,
            facts: vec![updates_fact(source), note_fact(source)]
                .into_iter()
                .flatten()
                .collect(),
            note: None,
            attribution: None,
            buttons: buttons(&actions, |action| button(action, source.id)),
        };
    };
    let (origin, kinds, source_fact) = match source.origin {
        SourceOrigin::BuiltIn(built_in) => (
            msg::prices_pane_origin_built_in(),
            built_in
                .kinds
                .iter()
                .map(lib_locale::Label::label)
                .collect::<Vec<_>>()
                .join(", "),
            msg::prices_price_source_built_in(source.name),
        ),
        // A Custom source declares no Kinds, so it is offered for every one.
        SourceOrigin::Custom(_) => (
            msg::prices_pane_origin_custom(),
            msg::prices_pane_every_kind(),
            msg::prices_pane_source_custom(source.name),
        ),
    };
    let key = match endpoint.auth {
        PriceSourceAuth::None => msg::prices_pane_key_not_needed(),
        PriceSourceAuth::ApiKey { optional: true, .. } => msg::prices_pane_key_optional(),
        PriceSourceAuth::ApiKey {
            optional: false, ..
        } => msg::prices_pane_key_needed(),
    };
    let mut facts = vec![
        Fact::plain(lib_units::msg::units_column_source(), source_fact),
        Fact::mono(
            msg::prices_price_source_field_address(),
            endpoint.address.to_string(),
        ),
        Fact::mono(
            msg::prices_price_source_field_request(),
            endpoint.request.to_string(),
        ),
        Fact::mono(
            msg::prices_price_source_field_price_path(),
            endpoint.price_path.to_string(),
        ),
    ];
    let custom = SourceKind::of(source) == SourceKind::Custom;
    if custom {
        // The key parameter's name, never the key, which shows only as the API key fact below.
        let (auth, key_param) = match &endpoint.auth {
            PriceSourceAuth::None => (
                msg::prices_price_source_auth_none(),
                lib_units::msg::units_none(),
            ),
            PriceSourceAuth::ApiKey { name, .. } => {
                (msg::prices_price_source_auth_api_key(), name.to_string())
            }
        };
        facts.push(Fact::plain(msg::prices_price_source_field_auth(), auth));
        facts.push(Fact::mono(
            msg::prices_price_source_field_key_param(),
            key_param,
        ));
    }
    if matches!(endpoint.auth, PriceSourceAuth::ApiKey { .. }) {
        let state = match input.catalogue.key_state(source.id) {
            KeyState::Saved => msg::prices_pane_api_key_saved(),
            KeyState::NotSet => msg::prices_pane_api_key_not_set(),
        };
        facts.push(Fact::plain(msg::prices_pane_api_key(), state));
    }
    facts.extend(updates_fact(source));
    facts.extend(note_fact(source));
    facts.push(Fact::plain(
        lib_units::msg::units_column_last_updated(),
        crate::last_fetched(input.units, source)
            .map_or_else(not_fetched, |at| ago(input.now.since(at))),
    ));
    if let Some(last) = input
        .fetching
        .and_then(|fetching| fetching.source_fetch(source))
    {
        facts.push(Fact::plain(
            lib_units::msg::units_pane_last_fetch(),
            lib_units::presenter::last_fetch_text(
                &last_fetched(last, source.name, None),
                input.now,
            ),
        ));
    }
    SourceGroup {
        heading,
        title: Some(source.name.to_string()),
        meta: Some(msg::prices_pane_source_meta(&origin, &kinds, &key)),
        facts,
        note: (!custom).then(msg::prices_price_source_built_in_help),
        attribution: attribution(source, true),
        buttons: buttons(&actions, |action| button(action, source.id)),
    }
}

/// What `source`'s provider asks shown: CoinGecko's credit on its own pane and every Unit it
/// prices, Yahoo Finance's unofficial note on its own pane (`own_pane`) only.
fn attribution(source: &PriceSource<'_>, own_pane: bool) -> Option<String> {
    match source.origin {
        SourceOrigin::BuiltIn(built_in) if built_in.attribution_everywhere || own_pane => {
            built_in.attribution.map(|text| text())
        }
        SourceOrigin::BuiltIn(_) | SourceOrigin::Custom(_) => None,
    }
}

/// The Units `source` prices.
fn values_group(input: &PaneInput<'_>, source: &PriceSource<'_>) -> ValuesGroup {
    let rows: Vec<ValueLine> = input
        .units
        .iter()
        .filter(|unit| source.links(unit))
        .map(|unit| {
            let quote = unit_of(input.units, unit.quote);
            let symbol = crate::entity::link_symbol(unit);
            let symbol =
                (!symbol.is_empty()).then(|| (msg::prices_pane_symbol(), symbol.to_string()));
            let quoted_in = msg::prices_pane_quoted_in(&code_of(input.units, unit.quote));
            ValueLine {
                code: unit.code.clone(),
                name: unit.name.clone(),
                detail: joined(
                    symbol
                        .iter()
                        .map(|(label, symbol)| msg::prices_pane_symbol_value(label, symbol))
                        .chain([quoted_in.clone()]),
                ),
                symbol,
                quoted_in,
                price: unit
                    .last_price()
                    .map_or_else(lib_units::msg::units_none, |price| {
                        amount(&price.close, quote)
                    }),
                age: match unit.last_price() {
                    Some(price) => Some(ago(input.now.since(price.written_at))),
                    None => Some(not_fetched()),
                },
            }
        })
        .collect();
    let note = (!rows.is_empty()).then(|| {
        if SourceKind::of(source) == SourceKind::Custom {
            msg::prices_pane_values_note_custom()
        } else {
            msg::prices_pane_values_note()
        }
    });
    ValuesGroup {
        heading: msg::prices_pane_values(),
        empty: if input.ledger_open {
            rows.is_empty().then(msg::prices_pane_values_none)
        } else {
            Some(msg::prices_pane_values_no_ledger())
        },
        rows,
        note,
    }
}
