//! PRICE HISTORY (#1377, #1386): the history Unit's newest Weekly Prices, which the Units page
//! shows under PRICE SOURCES at Medium and Large, the docked pane's group at X-Large and the TUI's
//! weekly prices region. Read-only: it follows the UNITS selection and keeps the last Unit while a
//! Price Source row is selected, and the full prices view stays one `Enter` away.

use bigdecimal::{Signed as _, Zero as _};
use lib_core::{Date, Money, UnitId};
use lib_locale::format::{format_amount, format_date};
use lib_viper::view::count;

use super::unit_prices::{PriceColumns, change, number, percent, quoted};
use crate::{PricingStatus, UnitRow, WeeklyPrice, msg};

/// How many of the newest weeks the history lists; the prices view holds the rest.
pub const HISTORY_WEEKS: usize = 12;

/// The history as drawn. Not `Eq`: the sparkline is drawn from plain numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceHistory {
    pub unit: UnitId,
    /// `Price history`, which each Client sets in caps.
    pub heading: String,
    /// `BTC · CoinGecko`; the code alone for the base Unit, which has no source.
    pub subtitle: String,
    /// `this week · provisional` while the newest week is the current one.
    pub flag: Option<String>,
    /// `⚠ Out of date · fetch failed`, whichever apply, drawn in the warning colour by the
    /// heading; `None` for neither.
    pub warning: Option<String>,
    /// `enter all prices`, at the heading's right.
    pub open_hint: String,
    pub columns: PriceColumns,
    /// The newest [`HISTORY_WEEKS`] Weekly Prices, newest first.
    pub rows: Vec<HistoryRow>,
    /// `Newest week first · 12 of 52 weeks`, under the table; `None` with no prices.
    pub count: Option<String>,
    /// The pane's `enter opens all 52 weeks`; `None` with no prices.
    pub pane_hint: Option<String>,
    /// Every week's close, oldest first, for the pane's sparkline.
    pub sparkline: Vec<f64>,
    /// What shows in place of the table: the base Unit's, or a Unit's with no prices yet.
    pub empty: Option<String>,
    /// The Unit's backfill, under the heading: `Fetching history…`, or `History failed · Offline
    /// · tries again in 8 minutes`; `None` with neither.
    pub backfill: Option<String>,
}

/// Which way a week's close moved from the week before's, which the Clients colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Rising,
    Falling,
    /// Unchanged, or no week before to compare.
    Flat,
}

/// One week, each price at the quote Unit's Precision, — where it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub week: Date,
    /// Its Monday, in the Locale's medium form.
    pub label: String,
    /// — for a Unit priced by hand, by its close alone.
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    /// `+1.25%` against the week before, or —.
    pub change: String,
    pub trend: Trend,
    /// `provisional` on the current week's row.
    pub provisional: Option<String>,
}

/// What the history reads, gathered once per view model.
pub(super) struct HistoryInput<'a> {
    pub units: &'a [UnitRow],
    /// The Unit's pricing status: its subtitle names the source, a Unit priced by hand shows no
    /// open, high or low, and its heading warns of an Out of date price, a failed fetch or a
    /// price due.
    pub status: &'a PricingStatus,
    pub base: UnitId,
    /// The chord that opens the prices view, `enter`.
    pub open_chord: &'a str,
    pub today: Date,
    /// The Unit's backfill line.
    pub backfill: Option<String>,
}

pub(super) fn price_history(input: &HistoryInput<'_>, unit: &UnitRow) -> PriceHistory {
    let quote = input.units.iter().find(|quote| quote.id == unit.quote);
    let is_base = unit.id == input.base;
    let hand_priced = input.status.state().priced_by_hand();
    let current = WeeklyPrice::week_of(input.today);
    let style = quoted(quote);
    let places = |money: &Money| format_amount(money, style).text;
    let optional = |money: Option<&Money>| match money {
        Some(money) if !hand_priced => places(money),
        _ => msg::units_none(),
    };
    let rows: Vec<HistoryRow> = unit
        .prices
        .iter()
        .rev()
        // The base Unit has no price, so its stored prices (from before it became the base) stay
        // unshown until another Unit takes over.
        .take(if is_base { 0 } else { HISTORY_WEEKS })
        .map(|price| {
            let moved = change(unit, price);
            HistoryRow {
                week: price.week,
                label: format_date(price.week, None),
                open: optional(price.open.as_ref()),
                high: optional(price.high.as_ref()),
                low: optional(price.low.as_ref()),
                close: places(&price.close),
                trend: match &moved {
                    Some(moved) if moved.0.is_negative() => Trend::Falling,
                    Some(moved) if !moved.0.is_zero() => Trend::Rising,
                    _ => Trend::Flat,
                },
                change: moved.map_or_else(msg::units_none, |moved| {
                    msg::units_prices_change(&percent(&moved))
                }),
                provisional: (price.week == current).then(msg::units_history_provisional),
            }
        })
        .collect();
    let weeks = count(unit.prices.len());
    let priced = !rows.is_empty();
    let subtitle = match input.status.state().source() {
        Some(source) if !is_base => msg::units_history_subtitle(&unit.code, &source.name),
        _ => unit.code.clone(),
    };
    PriceHistory {
        unit: unit.id,
        heading: msg::units_history_heading(),
        subtitle,
        flag: rows
            .first()
            .is_some_and(|row| row.week == current)
            .then(msg::units_history_flag_provisional),
        warning: Some(super::joined(
            [
                input
                    .status
                    .out_of_date()
                    .then(msg::units_history_out_of_date),
                input
                    .status
                    .fetch_failed()
                    .then(msg::units_flag_fetch_failed),
                input.status.price_due().then(msg::units_history_price_due),
            ]
            .into_iter()
            .flatten(),
        ))
        .filter(|text| !text.is_empty())
        .map(|text| msg::units_history_warning(&text)),
        open_hint: msg::units_history_hint_open(input.open_chord),
        columns: PriceColumns::of(crate::Grain::Week),
        count: priced.then(|| msg::units_history_count(&rows.len().to_string(), weeks)),
        pane_hint: priced.then(|| msg::units_history_pane_hint(input.open_chord, weeks)),
        sparkline: unit
            .prices
            .iter()
            .filter(|_| !is_base)
            .map(|price| number(&price.close))
            .collect(),
        empty: (!priced).then(|| {
            if is_base {
                msg::units_history_base(&unit.code)
            } else {
                msg::units_history_none(&unit.code)
            }
        }),
        backfill: input.backfill.clone(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{Date, Timestamp, UnitId};

    use super::*;
    use crate::entity::sample_units;
    use crate::{FetchFacts, PricingState};

    /// `unit`'s status in `state` at `now`, with AUD the base Unit and nothing fetched.
    fn status_of(unit: &UnitRow, state: PricingState, now: Timestamp) -> PricingStatus {
        PricingStatus::resolve(unit, UnitId::SEED_AUD, now, state, FetchFacts::default)
    }

    #[test]
    fn a_price_due_unit_out_of_date_reads_price_due_in_its_heading() {
        let units =
            sample_units(Timestamp::from_unix_seconds(1_700_000_000).expect("a valid time"));
        let unit = units
            .iter()
            .find(|unit| unit.id == UnitId::SEED_BTC)
            .expect("BTC is on the sample");
        let status = status_of(
            unit,
            PricingState::ByHand(crate::fake::request_less_source("By hand")),
            Timestamp::at(Date::ymd(2026, 12, 12), lib_core::TimeOfDay::MIDNIGHT),
        );
        let history = price_history(
            &HistoryInput {
                units: &units,
                status: &status,
                base: UnitId::SEED_AUD,
                open_chord: "enter",
                today: Date::ymd(2026, 12, 12),
                backfill: None,
            },
            unit,
        );

        assert_eq!(
            history.warning.as_deref(),
            Some("⚠ Out of date · Price due")
        );
    }

    fn history_of_btc(state: PricingState) -> PriceHistory {
        let units =
            sample_units(Timestamp::from_unix_seconds(1_700_000_000).expect("a valid time"));
        let mut btc = units
            .iter()
            .find(|unit| unit.id == UnitId::SEED_BTC)
            .expect("BTC is on the sample")
            .clone();
        let money = |text: &str| Money(text.parse().expect("a decimal"));
        let at = Timestamp::from_unix_seconds(1_700_000_000).expect("a valid time");
        btc.prices = vec![WeeklyPrice {
            week: Date::ymd(2026, 12, 7),
            close: money("105"),
            open: Some(money("100")),
            high: Some(money("110")),
            low: Some(money("95")),
            written_at: at,
        }];
        price_history(
            &HistoryInput {
                units: &units,
                status: &status_of(&btc, state, at),
                base: UnitId::SEED_AUD,
                open_chord: "enter",
                today: Date::ymd(2026, 12, 12),
                backfill: None,
            },
            &btc,
        )
    }

    #[test]
    fn a_unit_priced_by_hand_shows_its_close_but_no_open_high_or_low() {
        let row = &history_of_btc(PricingState::ByHand(crate::fake::request_less_source(
            "By hand",
        )))
        .rows[0];
        assert_eq!((&*row.open, &*row.high, &*row.low), ("—", "—", "—"));
        assert!(row.close.contains("105"), "{}", row.close);
    }

    #[test]
    fn a_unit_on_a_source_with_a_request_shows_its_stored_open_high_and_low() {
        let row = &history_of_btc(PricingState::Fetched(crate::fake::custom_source(
            "My broker",
            "https://broker.example",
        )))
        .rows[0];
        assert!(row.open.contains("100"), "{}", row.open);
        assert!(row.high.contains("110"), "{}", row.high);
        assert!(row.low.contains("95"), "{}", row.low);
    }
}
