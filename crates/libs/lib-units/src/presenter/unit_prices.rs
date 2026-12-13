//! The Unit prices view: one Unit's PRICE figures over its chart and its prices table. At Week, a
//! 12-month window of its Weekly Prices that `[` steps back and `]` forward by a month, never past
//! the current week. `z` steps to the finer grains its source offers (Week → Day → Hour → Week):
//! Daily Prices in 13-week windows stepped a week, Hourly Prices in 7-day windows stepped a day,
//! asked of the source as the view shows them and never written (`GLOSSARY.md`). The figures stay
//! weekly at every grain. A state of the Units page, which holds it while it shows in place of the
//! tables and hands it its events (`UnitsPageEvent::Prices`). Closing it
//! ([`UnitPricesEvent::Back`]) is the page's to do, so it finds the page's selection as it was.
//!
//! Prices show at the quote Unit's Precision. The chart's values are plain numbers, for drawing
//! only; every figure a person reads is formatted here.

use std::rc::Rc;

use bigdecimal::{BigDecimal, Signed as _, ToPrimitive as _, Zero as _};
use lib_core::{Clock, Date, LocalDateTime, Money, TimeOfDay, Timestamp, UnitId};
use lib_list_cursor::{Step, resolve, step_id};
use lib_locale::format::{
    AmountStyle, ago, format_amount, format_date, format_month_day, format_time_minutes,
};
use lib_toast::Notice;
use lib_viper::keymap::{Keymap, MOVE_DOWN, MOVE_UP};
use lib_viper::presenter::Presenter;
use lib_viper::view::Hint;

use super::units_pane::{Fact, amount};
use crate::keymap::{EARLIER, GRAIN, LATER, SET_PRICE};
use crate::protocols::{SharedPorts, UnitPricing, UnitsDialog, UnitsRouter};
use crate::{
    FinePrice, FineState, Grain, PricingState, UnitRow, WeeklyPrice, msg, window as fine_window,
};

/// The weeks a window holds: a year of them, ending with the window's last week.
const WINDOW_WEEKS: i32 = 52;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitPricesEvent {
    /// Walks the table's rows, newest first.
    Move(Step),
    /// A click on a row, named by the start of its week, day or hour.
    Select(LocalDateTime),
    /// `[`: the window a step earlier, stopping at the source's reach.
    Earlier,
    /// `]`: the window a step later, stopping at the current one.
    Later,
    /// `z`: the next grain the source offers.
    CycleGrain,
    /// A click on the Desktop's *Week · Day · Hour* switch.
    SetGrain(Grain),
    /// `p`: Set price, for a Unit with no source.
    SetPrice,
    /// `esc`: back to the Units page.
    Back,
}

/// The view as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitPricesViewModel {
    pub unit: UnitId,
    /// `btc · Bitcoin · prices`.
    pub title: String,
    /// The PRICE figures: last price and its age, week change, 52w range, symbol · priced in.
    /// Weekly at every grain.
    pub facts: Vec<Fact>,
    /// The grain showing.
    pub grain: Grain,
    /// The grains the source offers, in cycle order; empty when it offers Week alone.
    pub grains: Vec<GrainChoice>,
    /// Names the grain: `Weekly close`, `Daily close`, `Hourly close`.
    pub chart_heading: String,
    pub table_heading: String,
    /// The window's first and last weeks or days: `27 Oct 2025 – 19 Oct 2026`.
    pub window: String,
    /// Whether `]` has a later window to step to.
    pub can_go_later: bool,
    /// The window's prices, oldest first.
    pub chart: Vec<ChartWeek>,
    pub columns: PriceColumns,
    /// The window's prices, newest first.
    pub rows: Vec<PriceRow>,
    /// What shows in place of the chart and table while the window has no prices to show: none
    /// yet, a finer grain still fetching, or why it failed.
    pub empty: Option<String>,
    /// The status-line legend, as `(chord, action)`.
    pub hints: Vec<Hint>,
    /// The action of the Client's own back key, which the view's keymap doesn't hold.
    pub back: String,
}

/// One grain on the Desktop's switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainChoice {
    pub grain: Grain,
    pub label: String,
    pub active: bool,
}

/// One week, day or hour as the chart draws it: a candle when it has an open, high and low,
/// otherwise a tick at its close, whose open, high and low then repeat the close.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartWeek {
    /// The day it starts on: a week's Monday, or a day or hour's day.
    pub week: Date,
    /// When it starts.
    pub at: LocalDateTime,
    /// Its start without the year, for the axis.
    pub label: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub candle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceColumns {
    /// Names the grain: WEEK, DAY or HOUR.
    pub week: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub change: String,
}

impl PriceColumns {
    /// The columns of a table of `grain` prices.
    pub(super) fn of(grain: Grain) -> Self {
        Self {
            week: match grain {
                Grain::Week => msg::units_prices_column_week(),
                Grain::Day => msg::units_prices_column_day(),
                Grain::Hour => msg::units_prices_column_hour(),
            },
            open: msg::units_prices_column_open(),
            high: msg::units_prices_column_high(),
            low: msg::units_prices_column_low(),
            close: msg::units_prices_column_close(),
            change: msg::units_prices_column_change(),
        }
    }
}

/// One row of the table, each price at the quote Unit's Precision, — where it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceRow {
    /// The day it starts on: a week's Monday, or a day or hour's day.
    pub week: Date,
    /// When it starts, which a click selects it by.
    pub at: LocalDateTime,
    /// Its start, in the Locale's medium form, with the time for an hour.
    pub label: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    /// The close's change from the row before, `+1.25%`, or — without one to compare.
    pub change: String,
    /// Whether the close fell from the row before, which the Clients mark.
    pub falling: bool,
    pub selected: bool,
}

/// One price as the table and chart read it, whatever its grain.
struct Shown {
    at: LocalDateTime,
    open: Option<Money>,
    high: Option<Money>,
    low: Option<Money>,
    close: Money,
    /// The close of the point before, for CHANGE.
    before: Option<Money>,
}

pub struct UnitPricesPresenter {
    ports: SharedPorts,
    /// The Unit's source's finer prices, which only Week is offered without.
    pricing: Rc<dyn UnitPricing>,
    clock: Clock,
    keymap: Keymap<UnitPricesEvent>,
    unit: UnitId,
    grain: Grain,
    /// How many months before the Clock's day the Week window ends. Counted rather than stored as
    /// a day, so `]` after `[` lands back on the same week whatever the month's length.
    months_back: u32,
    /// How many steps (a week at Day, a day at Hour) before the current window the finer one is.
    fine_back: u32,
    /// It may name a row out of the window, so it is read through [`resolve`].
    selected: Option<LocalDateTime>,
}

impl UnitPricesPresenter {
    /// `keymap` is the one the Client looks keys up in, so the legend shows the chords it binds.
    pub fn new(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        keymap: Keymap<UnitPricesEvent>,
        unit: UnitId,
    ) -> Self {
        Self {
            ports,
            pricing,
            clock,
            keymap,
            unit,
            grain: Grain::Week,
            months_back: 0,
            fine_back: 0,
            selected: None,
        }
    }

    /// The Unit it shows.
    pub fn unit(&self) -> UnitId {
        self.unit
    }
}

impl Presenter for UnitPricesPresenter {
    type Event = UnitPricesEvent;
    type ViewModel = UnitPricesViewModel;
    type Router<'r> = dyn UnitsRouter + 'r;

    fn handle(&mut self, event: UnitPricesEvent, router: &mut Self::Router<'_>) {
        match event {
            UnitPricesEvent::Move(step) => {
                let rows = self.row_starts();
                if let Some(at) = step_id(&rows, resolve(rows.clone(), self.selected), step) {
                    self.selected = Some(at);
                }
            }
            UnitPricesEvent::Select(at) => self.selected = Some(at),
            UnitPricesEvent::Earlier => match self.grain {
                Grain::Week => self.months_back = self.months_back.saturating_add(1),
                Grain::Day | Grain::Hour => {
                    if let Some(refusal) = self.beyond_reach() {
                        router.notify(Notice::Status(refusal));
                    } else {
                        self.fine_back = self.fine_back.saturating_add(1);
                    }
                    self.ask();
                }
            },
            UnitPricesEvent::Later => match self.grain {
                Grain::Week => self.months_back = self.months_back.saturating_sub(1),
                Grain::Day | Grain::Hour => {
                    self.fine_back = self.fine_back.saturating_sub(1);
                    self.ask();
                }
            },
            UnitPricesEvent::CycleGrain => {
                let next = self.grain.next_in(&self.grains());
                self.set_grain(next);
            }
            UnitPricesEvent::SetGrain(grain) => {
                if self.grains().contains(&grain) {
                    self.set_grain(grain);
                }
            }
            UnitPricesEvent::SetPrice => {
                if self.offers_set_price() {
                    router.open_dialog(UnitsDialog::SetPrice(self.unit));
                }
            }
            // The page closes the view, which it holds.
            UnitPricesEvent::Back => {}
        }
    }

    fn view_model(&self) -> UnitPricesViewModel {
        let ports = self.ports.borrow();
        let units = ports.units().units();
        drop(ports);
        let unit = units.iter().find(|unit| unit.id == self.unit);
        let quote = unit.and_then(|unit| units.iter().find(|quote| quote.id == unit.quote));
        let (first, last) = self.window();
        let (shown, empty) = match unit {
            Some(unit) => self.shown(unit, (first, last)),
            None => (Vec::new(), Some(msg::units_prices_empty(""))),
        };
        let starts: Vec<LocalDateTime> = shown.iter().rev().map(|price| price.at).collect();
        let selected = resolve(starts, self.selected);
        let places = |money: &Money| format_amount(money, quoted(quote)).text;
        let optional = |money: Option<&Money>| money.map_or_else(msg::units_none, places);

        let rows = shown
            .iter()
            .rev()
            .map(|price| {
                let change = price
                    .before
                    .as_ref()
                    .and_then(|before| change_from(before, &price.close));
                PriceRow {
                    week: price.at.date(),
                    at: price.at,
                    label: self.row_label(price.at),
                    open: optional(price.open.as_ref()),
                    high: optional(price.high.as_ref()),
                    low: optional(price.low.as_ref()),
                    close: places(&price.close),
                    falling: change.as_ref().is_some_and(|change| change.0.is_negative()),
                    change: change.map_or_else(msg::units_none, |change| {
                        msg::units_prices_change(&percent(&change))
                    }),
                    selected: selected == Some(price.at),
                }
            })
            .collect();
        let chart = shown
            .iter()
            .map(|price| {
                let close = number(&price.close);
                let candle = price.open.is_some() && price.high.is_some() && price.low.is_some();
                let or_close = |money: Option<&Money>| money.map_or(close, number);
                ChartWeek {
                    week: price.at.date(),
                    at: price.at,
                    label: self.axis_label(price.at),
                    open: or_close(price.open.as_ref()),
                    high: or_close(price.high.as_ref()),
                    low: or_close(price.low.as_ref()),
                    close,
                    candle,
                }
            })
            .collect();
        let offered = self.grains();
        let grains = if offered.len() > 1 {
            offered
                .iter()
                .map(|grain| GrainChoice {
                    grain: *grain,
                    label: match grain {
                        Grain::Week => msg::units_prices_grain_week(),
                        Grain::Day => msg::units_prices_grain_day(),
                        Grain::Hour => msg::units_prices_grain_hour(),
                    },
                    active: *grain == self.grain,
                })
                .collect()
        } else {
            Vec::new()
        };

        UnitPricesViewModel {
            unit: self.unit,
            title: unit.map_or_else(String::new, |unit| {
                msg::units_prices_title(&unit.code, &unit.name)
            }),
            facts: unit.map_or_else(Vec::new, |unit| self.facts(unit, quote)),
            grain: self.grain,
            grains,
            chart_heading: match self.grain {
                Grain::Week => msg::units_prices_chart_heading(),
                Grain::Day => msg::units_prices_chart_heading_day(),
                Grain::Hour => msg::units_prices_chart_heading_hour(),
            },
            table_heading: match self.grain {
                Grain::Week => msg::units_prices_table_heading(),
                Grain::Day => msg::units_prices_table_heading_day(),
                Grain::Hour => msg::units_prices_table_heading_hour(),
            },
            window: msg::units_prices_window(&format_date(first, None), &format_date(last, None)),
            can_go_later: match self.grain {
                Grain::Week => self.months_back > 0,
                Grain::Day | Grain::Hour => self.fine_back > 0,
            },
            chart,
            columns: PriceColumns::of(self.grain),
            rows,
            empty,
            hints: self.hints(self.offers_set_price(), offered.len() > 1),
            back: msg::units_prices_hint_back(),
        }
    }
}

impl UnitPricesPresenter {
    /// The PRICE figures, which read the Unit's latest prices whatever the window, then its
    /// symbol and the Unit it is priced in.
    fn facts(&self, unit: &UnitRow, quote: Option<&UnitRow>) -> Vec<Fact> {
        let code = quote.map_or("", |quote| quote.code.as_str());
        let symbol = unit
            .link
            .as_ref()
            .map(|link| link.symbol.clone())
            .filter(|symbol| !symbol.is_empty())
            .unwrap_or_else(msg::units_none);
        let mut facts = price_figures(unit, quote, self.now());
        facts.push(Fact::plain(
            msg::units_prices_symbol(),
            msg::units_prices_symbol_value(&symbol, code),
        ));
        facts
    }

    fn hints(&self, by_hand: bool, grains: bool) -> Vec<Hint> {
        let chord = |command| self.keymap.hint_chord(command);
        let mut hints = vec![
            Hint::new(
                self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                msg::units_prices_hint_week(),
            ),
            Hint::new(chord(EARLIER), msg::units_prices_hint_earlier()),
            Hint::new(chord(LATER), msg::units_prices_hint_later()),
        ];
        if grains {
            hints.push(Hint::new(chord(GRAIN), msg::units_prices_hint_grain()));
        }
        if by_hand {
            hints.push(Hint::new(chord(SET_PRICE), msg::units_hint_set_price()));
        }
        hints
    }

    fn unit_row(&self) -> Option<UnitRow> {
        self.ports.borrow().units().unit(self.unit)
    }

    /// Whether the Unit's status offers Set price; not once it is gone.
    fn offers_set_price(&self) -> bool {
        let base = self.ports.borrow().base_unit().base_unit();
        self.unit_row().is_some_and(|unit| {
            self.pricing
                .status(&unit, base, self.now())
                .offers_set_price()
        })
    }

    /// How the Unit is priced, `None` once it is gone.
    fn state(&self) -> Option<PricingState> {
        self.unit_row().map(|unit| self.pricing.state(&unit))
    }

    fn now(&self) -> Timestamp {
        self.clock.now()
    }

    fn today(&self) -> Date {
        self.clock.today()
    }

    /// The grains the Unit's source offers, Week alone with no fetching.
    fn grains(&self) -> Vec<Grain> {
        let Some(state) = self.state().filter(|_| self.pricing.fetches()) else {
            return vec![Grain::Week];
        };
        state
            .source()
            .map_or_else(|| vec![Grain::Week], |source| source.grains.clone())
    }

    /// Shows `grain` from its current window, asking for it if it is a finer one.
    fn set_grain(&mut self, grain: Grain) {
        self.grain = grain;
        self.fine_back = 0;
        self.selected = None;
        self.ask();
    }

    /// A day in the Week window's last week: the Clock's day, `months_back` months earlier.
    fn end_day(&self) -> Date {
        let months_back = i32::try_from(self.months_back).unwrap_or(i32::MAX);
        self.today().add_months(-months_back)
    }

    /// The window's first and last days: at Week, its first and last weeks' Mondays.
    fn window(&self) -> (Date, Date) {
        match self.grain {
            Grain::Week => {
                let last = WeeklyPrice::week_of(self.end_day());
                (last.add_days(-7 * (WINDOW_WEEKS - 1)), last)
            }
            Grain::Day | Grain::Hour => fine_window(self.grain, self.today(), self.fine_back),
        }
    }

    /// Why `[` can't step a finer window earlier: the window a step back would start before the
    /// source's reach. `None` when it can.
    fn beyond_reach(&self) -> Option<String> {
        if !self.pricing.fetches() {
            return None;
        }
        let state = self.state()?;
        let source = state.source()?;
        let reach = source.reach(self.grain)?;
        let (first, _) = fine_window(self.grain, self.today(), self.fine_back.saturating_add(1));
        (first
            < self
                .today()
                .add_days(-i32::try_from(reach).unwrap_or(i32::MAX)))
        .then(|| match self.grain {
            Grain::Hour => msg::units_prices_no_older_hour(&source.name),
            Grain::Week | Grain::Day => msg::units_prices_no_older_day(&source.name),
        })
    }

    /// Asks the Unit's source for the finer window showing: fetching builds the request and
    /// fails Key missing in place without sending.
    fn ask(&self) {
        if self.grain != Grain::Week {
            self.pricing.ask_fine(self.unit, self.grain, self.window());
        }
    }

    /// The window's prices oldest first, each with the close before it, or what shows in their
    /// place.
    fn shown(&self, unit: &UnitRow, (first, last): (Date, Date)) -> (Vec<Shown>, Option<String>) {
        if self.grain == Grain::Week {
            let shown: Vec<Shown> = unit
                .prices
                .iter()
                .filter(|price| (first..=last).contains(&price.week))
                .map(|price| Shown {
                    at: LocalDateTime::new(price.week, TimeOfDay::MIDNIGHT),
                    open: price.open.clone(),
                    high: price.high.clone(),
                    low: price.low.clone(),
                    close: price.close.clone(),
                    before: previous(unit, price).map(|before| before.close.clone()),
                })
                .collect();
            let empty = shown.is_empty().then(|| {
                if unit.prices.is_empty() {
                    msg::units_prices_empty(&unit.code)
                } else {
                    msg::units_prices_window_empty()
                }
            });
            return (shown, empty);
        }
        let name = self
            .pricing
            .state(unit)
            .source()
            .map_or_else(String::new, |source| source.name.clone());
        let window_empty = || match self.grain {
            Grain::Hour => msg::units_prices_window_empty_hour(),
            Grain::Week | Grain::Day => msg::units_prices_window_empty_day(),
        };
        if !self.pricing.fetches() {
            return (Vec::new(), Some(window_empty()));
        }
        match self.pricing.fine_prices(unit, self.grain, self.window()) {
            FineState::Fetching { waiting } if waiting > 0 => (
                Vec::new(),
                Some(msg::units_status_fetch_waiting(&name, &waiting.to_string())),
            ),
            FineState::Fetching { .. } => (
                Vec::new(),
                Some(match self.grain {
                    Grain::Hour => msg::units_prices_fetching_hour(&name),
                    Grain::Week | Grain::Day => msg::units_prices_fetching_day(&name),
                }),
            ),
            FineState::Failed { reason } => {
                let back = self.keymap.hint_chord(GRAIN);
                (Vec::new(), Some(msg::units_prices_failed(&reason, back)))
            }
            FineState::Unasked => (Vec::new(), Some(window_empty())),
            FineState::Shown(prices) => {
                let shown: Vec<Shown> = prices
                    .iter()
                    .enumerate()
                    .map(|(index, price)| {
                        fine_shown(price, index.checked_sub(1).and_then(|i| prices.get(i)))
                    })
                    .collect();
                let empty = shown.is_empty().then(window_empty);
                (shown, empty)
            }
        }
    }

    /// The table's row starts in drawn order, newest first.
    fn row_starts(&self) -> Vec<LocalDateTime> {
        let units = self.ports.borrow().units().units();
        let Some(unit) = units.iter().find(|unit| unit.id == self.unit) else {
            return Vec::new();
        };
        let (shown, _) = self.shown(unit, self.window());
        shown.iter().rev().map(|price| price.at).collect()
    }

    fn row_label(&self, at: LocalDateTime) -> String {
        match self.grain {
            Grain::Hour => msg::units_prices_hour_label(
                &format_date(at.date(), None),
                &format_time_minutes(at.time()),
            ),
            Grain::Week | Grain::Day => format_date(at.date(), None),
        }
    }

    fn axis_label(&self, at: LocalDateTime) -> String {
        match self.grain {
            Grain::Hour => msg::units_prices_hour_label(
                &format_month_day(at.date()),
                &format_time_minutes(at.time()),
            ),
            Grain::Week | Grain::Day => format_month_day(at.date()),
        }
    }
}

fn fine_shown(price: &FinePrice, before: Option<&FinePrice>) -> Shown {
    Shown {
        at: price.start,
        open: price.open.clone(),
        high: price.high.clone(),
        low: price.low.clone(),
        close: price.close.clone(),
        before: before.map(|before| before.close.clone()),
    }
}

/// A Unit's PRICE figures, which the Units page's docked pane shows too: its last price and that
/// price's age, the week change from the week before's close, and the 52-week range, the lowest low
/// or close and the highest high or close of the year of weeks ending with the last price's.
pub(super) fn price_figures(unit: &UnitRow, quote: Option<&UnitRow>, now: Timestamp) -> Vec<Fact> {
    let code = quote.map_or("", |quote| quote.code.as_str());
    let last = unit.last_price();
    let last_price = last.map_or_else(msg::units_none, |price| {
        msg::units_prices_last_price_value(
            &amount(&price.close, quote),
            &ago(now.since(price.written_at)),
        )
    });
    let week_change = last
        .and_then(|price| {
            let before = previous(unit, price)?;
            let difference = Money(&price.close.0 - &before.close.0);
            let style = quoted(quote);
            Some(msg::units_prices_week_change_value(
                &format!(
                    "{} {code}",
                    format_amount(&difference, style.with_plus()).text
                ),
                &percent(&change(unit, price)?),
            ))
        })
        .unwrap_or_else(msg::units_none);
    let range = last
        .and_then(|price| {
            let from = price.week.add_days(-7 * (WINDOW_WEEKS - 1));
            let year = unit.prices.iter().filter(|price| price.week >= from);
            let low = year
                .clone()
                .map(|price| price.low.as_ref().unwrap_or(&price.close))
                .min()?;
            let high = year
                .map(|price| price.high.as_ref().unwrap_or(&price.close))
                .max()?;
            let style = quoted(quote);
            Some(msg::units_prices_range_value(
                &format_amount(low, style).text,
                &format_amount(high, style).text,
                code,
            ))
        })
        .unwrap_or_else(msg::units_none);
    vec![
        Fact::plain(msg::units_prices_last_price(), last_price),
        Fact::plain(msg::units_prices_week_change(), week_change),
        Fact::plain(msg::units_prices_range(), range),
    ]
}

/// A price's style: the quote Unit's Precision, or the price's own places when the quote is gone.
pub(super) fn quoted(quote: Option<&UnitRow>) -> AmountStyle {
    quote.map_or(AmountStyle::own(), |quote| {
        AmountStyle::fixed(quote.precision.places())
    })
}

/// The Weekly Price of the week before `price`'s, if `unit` has one.
fn previous<'a>(unit: &'a UnitRow, price: &WeeklyPrice) -> Option<&'a WeeklyPrice> {
    let week = price.week.add_days(-7);
    unit.prices.iter().find(|before| before.week == week)
}

/// `price`'s close against the week before's, as a percentage; `None` without a week before, or
/// one that closed at zero.
pub(super) fn change(unit: &UnitRow, price: &WeeklyPrice) -> Option<Money> {
    change_from(&previous(unit, price)?.close, &price.close)
}

/// `close` against `before`, as a percentage; `None` when `before` is zero.
fn change_from(before: &Money, close: &Money) -> Option<Money> {
    let before = &before.0;
    if before.is_zero() {
        return None;
    }
    Some(Money((&close.0 - before) * BigDecimal::from(100) / before))
}

/// A percentage to two places, signed: `+1.25`, `−0.40`.
pub(super) fn percent(change: &Money) -> String {
    format_amount(change, AmountStyle::fixed(2).with_plus()).text
}

pub(super) fn number(money: &Money) -> f64 {
    money.0.to_f64().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use lib_core::configuration::KeyBindingConfig;

    use super::super::test_support::{clock, sample};
    use super::*;
    use crate::fake::{FakeUnitPricing, InMemoryPorts, RecordingRouter, RouterCall};
    use crate::keymap::unit_prices_keymap;
    use crate::protocols::UnitRepository as _;

    struct View {
        ports: Rc<std::cell::RefCell<InMemoryPorts>>,
        presenter: UnitPricesPresenter,
        router: RecordingRouter,
    }

    impl View {
        fn of(unit: UnitId) -> Self {
            let (ports, shared) = sample();
            Self {
                ports,
                presenter: UnitPricesPresenter::new(
                    shared,
                    Rc::new(FakeUnitPricing::default()),
                    clock(),
                    unit_prices_keymap(&KeyBindingConfig::default()),
                    unit,
                ),
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: UnitPricesEvent) -> Vec<RouterCall> {
            self.presenter.handle(event, &mut self.router);
            self.router.take()
        }

        fn view(&self) -> UnitPricesViewModel {
            self.presenter.view_model()
        }
    }

    fn fact(view: &UnitPricesViewModel, label: &str) -> String {
        view.facts
            .iter()
            .find(|fact| fact.label == label)
            .map(|fact| fact.value.clone())
            .unwrap_or_else(|| panic!("no {label} in {:?}", view.facts))
    }

    #[test]
    fn seeded_btc_shows_a_year_of_weeks_newest_first_in_the_table_and_oldest_first_in_the_chart() {
        let view = View::of(UnitId::SEED_BTC).view();

        assert_eq!(view.title, "BTC · Bitcoin · prices");
        assert_eq!(view.rows.len(), 52);
        assert_eq!(view.chart.len(), 52);
        // The tests' clock reads Wednesday 21 Oct 2026, in the week of Monday 19 Oct.
        assert_eq!(view.rows[0].week, Date::ymd(2026, 10, 19));
        assert_eq!(view.rows[51].week, Date::ymd(2025, 10, 27));
        assert_eq!(view.chart[0].week, Date::ymd(2025, 10, 27));
        assert_eq!(view.window, "Oct 27, 2025 – Oct 19, 2026");
        assert!(view.rows[0].selected, "the newest week starts selected");
        assert!(
            view.chart.iter().all(|week| week.candle),
            "seeded weeks have OHLC"
        );
        assert_eq!(view.empty, None);
        assert!(!view.can_go_later);
    }

    #[test]
    fn a_row_shows_its_prices_at_the_quote_units_precision_and_its_change() {
        let view = View::of(UnitId::SEED_BTC).view();
        let newest = &view.rows[0];

        assert_eq!(newest.label, "Oct 19, 2026");
        assert_eq!(newest.close, "148,212.40");
        assert!(newest.open.ends_with(|ch: char| ch.is_ascii_digit()));
        assert!(newest.open.contains('.'), "two places: {}", newest.open);
        assert!(newest.change.ends_with('%'), "{}", newest.change);
        assert_eq!(
            view.rows[51].change, "—",
            "the oldest has no week before it"
        );
    }

    #[test]
    fn the_header_repeats_the_price_figures() {
        let view = View::of(UnitId::SEED_BTC).view();

        assert_eq!(fact(&view, "Last price"), "148,212.40 AUD · 5 minutes ago");
        let change = fact(&view, "Week change");
        assert!(
            change.ends_with("%)") && change.contains(" AUD ("),
            "{change}"
        );
        let range = fact(&view, "52w range");
        assert!(range.ends_with(" AUD") && range.contains(" – "), "{range}");
        assert_eq!(fact(&view, "Symbol · priced in"), "bitcoin · AUD");
    }

    #[test]
    fn earlier_steps_the_window_back_a_month_and_later_forward_stopping_at_the_current_week() {
        let mut view = View::of(UnitId::SEED_BTC);

        view.send(UnitPricesEvent::Earlier);
        let earlier = view.view();
        // 21 Sep 2026 is a Monday, so the window ends in its week.
        assert_eq!(earlier.rows[0].week, Date::ymd(2026, 9, 21));
        assert_eq!(earlier.rows.len(), 48, "the seed starts on 27 Oct 2025");
        assert!(earlier.can_go_later);

        view.send(UnitPricesEvent::Later);
        assert_eq!(view.view().rows[0].week, Date::ymd(2026, 10, 19));
        assert!(!view.view().can_go_later);

        view.send(UnitPricesEvent::Later);
        let still = view.view();
        assert_eq!(
            still.rows[0].week,
            Date::ymd(2026, 10, 19),
            "never past the current week"
        );
        assert_eq!(still.rows.len(), 52);
    }

    #[test]
    fn earlier_then_later_from_a_months_last_day_lands_back_on_the_current_week() {
        let (_ports, shared) = sample();
        // Wednesday 31 Mar 2027: a month back is 28 Feb, and a month on from that is 28 Mar.
        let clock = Clock::east_of_utc(
            || Timestamp::at(Date::ymd(2027, 3, 31), TimeOfDay::hms(9, 30, 0)),
            0,
        );
        let mut presenter = UnitPricesPresenter::new(
            shared,
            Rc::new(FakeUnitPricing::default()),
            clock,
            unit_prices_keymap(&KeyBindingConfig::default()),
            UnitId::SEED_BTC,
        );
        let window = |presenter: &UnitPricesPresenter| presenter.view_model().window;
        let current = window(&presenter);
        let mut router = RecordingRouter::default();

        presenter.handle(UnitPricesEvent::Earlier, &mut router);
        assert_ne!(window(&presenter), current);
        presenter.handle(UnitPricesEvent::Later, &mut router);

        assert_eq!(window(&presenter), current);
        assert!(!presenter.view_model().can_go_later);
    }

    #[test]
    fn a_unit_with_no_weekly_prices_shows_the_empty_state() {
        let view = View::of(UnitId::SEED_VAS).view();

        assert_eq!(view.empty.as_deref(), Some("VAS has no weekly prices yet."));
        assert!(view.rows.is_empty() && view.chart.is_empty());
        assert_eq!(fact(&view, "Last price"), "—");
        assert_eq!(fact(&view, "Symbol · priced in"), "— · AUD");
    }

    #[test]
    fn a_window_before_the_first_price_says_so() {
        let mut view = View::of(UnitId::SEED_BTC);
        for _ in 0..12 {
            view.send(UnitPricesEvent::Earlier);
        }
        assert_eq!(
            view.view().empty.as_deref(),
            Some("No weekly prices in this window.")
        );
    }

    #[test]
    fn a_close_only_week_draws_as_a_tick_at_its_close() {
        let view = View::of(UnitId::SEED_VAS);
        let mut vas = view
            .ports
            .borrow()
            .units
            .unit(UnitId::SEED_VAS)
            .expect("VAS");
        let at = super::super::test_support::now();
        vas.set_price(
            Money(BigDecimal::from(42)),
            Date::ymd(2026, 10, 12),
            Date::ymd(2026, 10, 21),
            at,
        );
        view.ports.borrow_mut().units.upsert_unit(vas);

        let model = view.view();
        assert_eq!(model.chart.len(), 1);
        let week = &model.chart[0];
        assert!(!week.candle);
        assert_eq!(
            (week.open, week.high, week.low, week.close),
            (42.0, 42.0, 42.0, 42.0)
        );
        assert_eq!(model.rows[0].open, "—");
        assert_eq!(model.rows[0].close, "42.00");
    }

    #[test]
    fn a_unit_on_a_request_less_source_still_shows_a_fetched_weeks_open_high_and_low() {
        let (ports, shared) = sample();
        let pricing = Rc::new(FakeUnitPricing::default());
        pricing.add_source(crate::fake::request_less_source("By hand"));
        ports.borrow_mut().link(UnitId::SEED_BTC, "By hand", "");
        let presenter = UnitPricesPresenter::new(
            shared,
            pricing,
            clock(),
            unit_prices_keymap(&KeyBindingConfig::default()),
            UnitId::SEED_BTC,
        );

        let (week, open, high, low) = {
            let ports = ports.borrow();
            let btc = ports.units.unit(UnitId::SEED_BTC).expect("BTC");
            let quote = ports.units.unit(btc.quote).expect("BTC's quote");
            let week = btc
                .prices
                .iter()
                .max_by_key(|price| price.week)
                .expect("BTC has weeks");
            let stored = |money: &Option<Money>| {
                let money = money
                    .as_ref()
                    .expect("a seeded week has open, high and low");
                format_amount(money, quoted(Some(&quote))).text
            };
            (
                week.week,
                stored(&week.open),
                stored(&week.high),
                stored(&week.low),
            )
        };
        let newest = &presenter.view_model().rows[0];

        assert_eq!(newest.week, week);
        assert_eq!(newest.open, open);
        assert_eq!(newest.high, high);
        assert_eq!(newest.low, low);
    }

    #[test]
    fn the_moves_walk_the_weeks() {
        let mut view = View::of(UnitId::SEED_BTC);
        view.send(UnitPricesEvent::Move(Step::Next));
        assert!(view.view().rows[1].selected);
        view.send(UnitPricesEvent::Move(Step::Last));
        assert!(view.view().rows[51].selected);
        view.send(UnitPricesEvent::Select(LocalDateTime::new(
            Date::ymd(2026, 10, 12),
            TimeOfDay::MIDNIGHT,
        )));
        assert!(view.view().rows[1].selected);
    }

    #[test]
    fn set_price_opens_its_dialog_only_for_a_unit_with_no_source() {
        let mut btc = View::of(UnitId::SEED_BTC);
        assert_eq!(btc.send(UnitPricesEvent::SetPrice), []);
        assert!(!btc.view().hints.iter().any(|hint| hint.chord == "p"));

        let mut vas = View::of(UnitId::SEED_VAS);
        assert_eq!(
            vas.send(UnitPricesEvent::SetPrice),
            [RouterCall::OpenDialog(UnitsDialog::SetPrice(
                UnitId::SEED_VAS
            ))]
        );
        assert!(vas.view().hints.iter().any(|hint| hint.chord == "p"));
    }

    #[test]
    fn set_price_opens_its_dialog_for_a_unit_on_a_request_less_source() {
        let (ports, shared) = sample();
        let pricing = FakeUnitPricing::default();
        pricing.add_source(crate::fake::request_less_source("By hand"));
        ports.borrow_mut().link(UnitId::SEED_BTC, "By hand", "");
        let mut view = View {
            ports,
            presenter: UnitPricesPresenter::new(
                shared,
                Rc::new(pricing),
                clock(),
                unit_prices_keymap(&KeyBindingConfig::default()),
                UnitId::SEED_BTC,
            ),
            router: RecordingRouter::default(),
        };

        assert!(view.view().hints.iter().any(|hint| hint.chord == "p"));
        assert_eq!(
            view.send(UnitPricesEvent::SetPrice),
            [RouterCall::OpenDialog(UnitsDialog::SetPrice(
                UnitId::SEED_BTC
            ))]
        );
    }

    fn grains(view: &UnitPricesViewModel) -> Vec<Grain> {
        view.grains.iter().map(|choice| choice.grain).collect()
    }

    #[test]
    fn with_no_fetching_only_week_is_offered_and_z_asks_nothing() {
        let mut view = View::of(UnitId::SEED_BTC);
        assert_eq!(grains(&view.view()), [], "Week alone draws no switch");

        view.send(UnitPricesEvent::CycleGrain);

        assert_eq!(view.view().grain, Grain::Week);
    }

    #[test]
    fn with_fetching_z_asks_the_sources_finer_grain_and_shows_why_it_failed() {
        let (_, shared) = sample();
        let pricing = Rc::new(FakeUnitPricing::default().fetching());
        let mut presenter = UnitPricesPresenter::new(
            shared,
            pricing.clone(),
            clock(),
            unit_prices_keymap(&KeyBindingConfig::default()),
            UnitId::SEED_BTC,
        );
        let mut router = RecordingRouter::default();
        assert_eq!(
            grains(&presenter.view_model()),
            [Grain::Week, Grain::Day, Grain::Hour]
        );

        presenter.handle(UnitPricesEvent::CycleGrain, &mut router);

        let asks = pricing.fine_asks();
        assert_eq!(asks.len(), 1);
        let (unit, grain, (first, _)) = asks[0];
        assert_eq!((unit, grain), (UnitId::SEED_BTC, Grain::Day));
        pricing.set_fine(
            UnitId::SEED_BTC,
            Grain::Day,
            first,
            FineState::Failed {
                reason: "CoinGecko has no BTC in AUD".into(),
            },
        );
        let empty = presenter.view_model().empty.unwrap_or_default();
        assert!(empty.contains("CoinGecko has no BTC in AUD"), "{empty}");
    }

    #[test]
    fn back_is_left_to_the_page() {
        let mut view = View::of(UnitId::SEED_BTC);
        assert_eq!(view.send(UnitPricesEvent::Back), []);
    }

    #[test]
    fn the_legend_names_the_keymaps_chords() {
        let view = View::of(UnitId::SEED_BTC).view();
        let hints: Vec<_> = view
            .hints
            .iter()
            .map(|hint| (hint.chord.as_str(), hint.action.as_str()))
            .collect();
        assert_eq!(hints, [("j/k", "week"), ("[", "earlier"), ("]", "later")]);
        assert_eq!(view.back, "back");
    }
}
