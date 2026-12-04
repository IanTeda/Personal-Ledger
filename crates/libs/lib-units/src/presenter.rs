//! One Presenter per Units View: the Settings page, the Unit prices view and each Dialog. Each
//! takes events through `handle` and builds a plain-data view model through `view_model`
//! (`lib-viper`'s Presenter contract, ADR-0056), its text
//! already localised from [`crate::msg`], so a View only draws. They share one set of ports
//! ([`SharedPorts`](crate::protocols::SharedPorts)) and ask for navigation through the
//! [`UnitsRouter`](crate::protocols::UnitsRouter) the Client passes in.
//!
//! The Presenters hold field values, focus and which fields show, and build their forms from
//! `lib_viper::view`'s field, select and Dialog views.

mod delete_price_source;
mod delete_unit;
mod fetch_text;
pub(crate) mod ledger_prices;
mod price_history;
mod price_source_form;
mod price_source_test;
mod set_base_unit;
mod set_price;
mod unit_form;
mod unit_prices;
mod units_page;
mod units_pane;

use chrono::{DateTime, Utc};
use lib_core::PriceSourceId;
use lib_list_cursor::Step;
use lib_viper::dialog::DialogKeys;
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT, SELECT_NEXT, SELECT_PREVIOUS};
use lib_viper::view::{Choice, DialogHint, Hint, count};

pub use delete_price_source::{
    DeletePriceSourceEvent, DeletePriceSourcePresenter, DeletePriceSourceViewModel,
};
pub use delete_unit::{
    DeleteUnitEvent, DeleteUnitPresenter, DeleteUnitViewModel, InUseView, NewBaseView,
    active_unit_choices, delete_refusal,
};
pub use ledger_prices::{LedgerPrices, PRICE_CHECK, Received};
pub use price_history::{HISTORY_WEEKS, HistoryRow, PriceHistory, Trend};
pub use price_source_form::{
    ApiKeyView, AuthChoice, HistoryFields, HistoryShape, KeyEyeView, KeyHelpView, PriceSourceField,
    PriceSourceFormEvent, PriceSourceFormPresenter, PriceSourceFormViewModel, TestView,
};
pub use price_source_test::{
    HistoryResponseView, ResponseView, TestHistoryView, TestResultView, TestState,
};
pub use set_base_unit::{SetBaseUnitEvent, SetBaseUnitPresenter, SetBaseUnitViewModel};
pub use set_price::{SetPriceEvent, SetPriceField, SetPricePresenter, SetPriceViewModel};
pub use unit_form::{UnitField, UnitFormEvent, UnitFormPresenter, UnitFormViewModel};
pub use unit_prices::{
    ChartWeek, GrainChoice, PriceColumns, PriceRow, UnitPricesEvent, UnitPricesPresenter,
    UnitPricesViewModel,
};
pub use units_page::{
    ActivityLine, MenuAction, MenuEntry, RowMenu, SourceColumns, SourceKind, SourceLine,
    UnitColumns, UnitLine, UnitsPageEvent, UnitsPagePresenter, UnitsPageViewModel, UnitsRow,
};
pub use units_pane::{
    AccountLine, AccountsGroup, ActivityGroup, DetailPane, Fact, NOT_FETCHED_GLYPH, PaneButton,
    PaneGroup, PriceGroup, SourceGroup, UnitGroup, ValueLine, ValuesGroup,
};

use crate::protocols::UnitsPorts;
pub use crate::protocols::{UnitChange, UnitsOutcome};
use crate::{UnitUse, UnitsDialog, Updates, msg};

/// A form Dialog's keys besides its submit: next field, choose and cancel.
fn form_hints() -> Vec<DialogHint> {
    vec![next_field_hint(), choose_hint(), cancel_hint()]
}

fn next_field_hint() -> DialogHint {
    DialogHint::new(&[NEXT_FIELD], lib_locale::msg::dialog_hint_next_field())
}

/// Steps a select, for a Dialog that has one.
fn choose_hint() -> DialogHint {
    DialogHint::new(
        &[SELECT_PREVIOUS, SELECT_NEXT],
        lib_locale::msg::dialog_hint_choose(),
    )
}

fn cancel_hint() -> DialogHint {
    DialogHint::new(&[BACK], lib_locale::msg::dialog_hint_cancel())
}

/// A Dialog's status-line legend: confirm, then the keys its frame lists, each chord read from the
/// Dialog `keys` it was opened with.
pub fn dialog_legend(keys: &DialogKeys, hints: &[DialogHint]) -> Vec<Hint> {
    let mut legend = vec![keys.hint(SELECT, lib_locale::msg::dialog_hint_confirm())];
    legend.extend(keys.legend(hints));
    legend
}

impl UnitsOutcome {
    /// The Toast raised while the detail pane isn't docked; a saved Unit or a new base raises none.
    fn toast(&self) -> Option<String> {
        Some(match self {
            Self::Unit { change, code } => match change {
                UnitChange::Saved | UnitChange::BaseSet => return None,
                UnitChange::Deleted => msg::units_toast_deleted(code),
                UnitChange::Deactivated => msg::units_toast_deactivated(code),
                UnitChange::Reactivated => msg::units_toast_reactivated(code),
            },
            Self::PriceSet { code, week } => msg::units_toast_price_set(code, &week_text(*week)),
            Self::SourceSaved { name, .. } => msg::units_toast_source_saved(name),
            Self::SourceDeleted { name, moved } => {
                msg::units_toast_source_deleted(name, count(*moved))
            }
        })
    }

    /// What History calls the change, from the Dialog it was made in: `None` for a Unit or Price
    /// Source saved with no Dialog open, which only a Dialog saves (#1247).
    fn changed(&self, dialog: Option<UnitsDialog>) -> String {
        match self {
            Self::Unit { change, code } => match change {
                UnitChange::Saved if dialog == Some(UnitsDialog::AddUnit) => {
                    msg::units_changed_added(code)
                }
                UnitChange::Saved => msg::units_changed_edited(code),
                UnitChange::Deleted => msg::units_changed_deleted(code),
                UnitChange::Deactivated => msg::units_changed_deactivated(code),
                UnitChange::Reactivated => msg::units_changed_reactivated(code),
                UnitChange::BaseSet => msg::units_changed_base_set(code),
            },
            Self::PriceSet { code, week } => msg::units_changed_price_set(code, &week_text(*week)),
            Self::SourceSaved { name, .. } if dialog == Some(UnitsDialog::AddPriceSource) => {
                msg::units_changed_source_added(name)
            }
            Self::SourceSaved { name, .. } => msg::units_changed_source_edited(name),
            Self::SourceDeleted { name, .. } => msg::units_changed_source_deleted(name),
        }
    }

    /// The line ACTIVITY logs while the detail pane is docked.
    fn activity(&self) -> String {
        match self {
            Self::Unit { change, code } => match change {
                UnitChange::Saved => msg::units_activity_saved(code),
                UnitChange::Deleted => msg::units_activity_deleted(code),
                UnitChange::Deactivated => msg::units_activity_deactivated(code),
                UnitChange::Reactivated => msg::units_activity_reactivated(code),
                UnitChange::BaseSet => msg::units_activity_base_set(code),
            },
            Self::PriceSet { code, week } => msg::units_activity_price_set(code, &week_text(*week)),
            Self::SourceSaved { name, .. } => msg::units_activity_source_saved(name),
            Self::SourceDeleted { name, .. } => msg::units_activity_source_deleted(name),
        }
    }
}

/// A Weekly Price's week, as its Monday in the Locale's medium form.
fn week_text(week: chrono::NaiveDate) -> String {
    lib_locale::format::format_date(week.into(), None)
}

/// The codes of the Units source `id` prices, in the Ledger's order.
fn linked_codes(ports: &dyn UnitsPorts, id: PriceSourceId) -> Vec<String> {
    ports
        .units()
        .units()
        .into_iter()
        .filter(|unit| unit.link.source_id == id)
        .map(|unit| unit.code)
        .collect()
}

/// The first Unit, by code, source `id` prices: the one a test of the source asks for.
fn first_linked(ports: &dyn UnitsPorts, id: PriceSourceId) -> Option<crate::UnitRow> {
    let units = ports.units().units();
    crate::units_by_code(&units)
        .into_iter()
        .find(|unit| unit.link.source_id == id)
        .cloned()
}

/// What names the Unit, as one phrase: `2 accounts, 1 bill plan, 3 budgets, 1 location`.
pub(super) fn uses_text(uses: UnitUse) -> String {
    let parts: Vec<String> = [
        (
            uses.accounts,
            msg::units_in_use_accounts as fn(i64) -> String,
        ),
        (uses.bill_plans, msg::units_in_use_bill_plans),
        (uses.budgets, msg::units_in_use_budgets),
        (uses.locations, msg::units_in_use_locations),
        (uses.institutions, msg::units_in_use_institutions),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, text)| text(count(n)))
    .collect();
    parts.join(", ")
}

fn updates_label(updates: Updates) -> String {
    match updates {
        Updates::Every15Minutes => msg::units_price_source_updates_every_15_minutes(),
        Updates::Hourly => msg::units_price_source_updates_hourly(),
        Updates::Daily => msg::units_price_source_updates_daily(),
        Updates::ManualOnly => msg::units_price_source_updates_manual_only(),
    }
}

/// The Updates options, in the control's order.
fn updates_choices() -> Vec<Choice<Updates>> {
    [
        Updates::Every15Minutes,
        Updates::Hourly,
        Updates::Daily,
        Updates::ManualOnly,
    ]
    .into_iter()
    .map(|value| Choice {
        value,
        label: updates_label(value),
    })
    .collect()
}

/// How long before `now` something happened, in the largest whole unit: `5 minutes ago`.
fn ago(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let elapsed = (now - at).num_seconds().max(0);
    let whole = |unit: i64| elapsed / unit;
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    match elapsed {
        _ if elapsed < MINUTE => msg::units_ago_just_now(),
        _ if elapsed < HOUR => msg::units_ago_minutes(whole(MINUTE)),
        _ if elapsed < DAY => msg::units_ago_hours(whole(HOUR)),
        _ if elapsed < 7 * DAY => msg::units_ago_days(whole(DAY)),
        _ if elapsed < 30 * DAY => msg::units_ago_weeks(whole(7 * DAY)),
        _ if elapsed < 365 * DAY => msg::units_ago_months(whole(30 * DAY)),
        _ => msg::units_ago_years(whole(365 * DAY)),
    }
}

/// `parts` joined into one line through `units-joined`, `Currency · base · inactive`; empty for
/// none.
fn joined(parts: impl IntoIterator<Item = String>) -> String {
    parts
        .into_iter()
        .reduce(|head, tail| msg::units_joined(&head, &tail))
        .unwrap_or_default()
}

/// `label`, suffixed ` (2)`, ` (3)`... when an earlier option already shows it, so two Custom
/// sources sharing a name can still be told apart in a select.
fn unique_label(label: &str, seen: &mut Vec<String>) -> String {
    let mut candidate = label.to_string();
    let mut n = 1;
    while seen.contains(&candidate) {
        n += 1;
        candidate = format!("{label} ({n})");
    }
    seen.push(candidate.clone());
    candidate
}

/// The `n`th field of `order` after (or, `backward`, before) `current`, skipping any `shows`
/// refuses, wrapping at either end.
fn cycle<T: Copy + PartialEq>(
    order: &[T],
    current: T,
    backward: bool,
    shows: impl Fn(T) -> bool,
) -> T {
    let count = order.len();
    let mut index = order
        .iter()
        .position(|field| *field == current)
        .unwrap_or(0);
    for _ in 0..count {
        index = if backward {
            (index + count - 1) % count
        } else {
            (index + 1) % count
        };
        if shows(order[index]) {
            return order[index];
        }
    }
    current
}

/// The option `delta` places from `current`, stopping at either end.
fn step<T: Copy + PartialEq>(options: &[T], current: T, delta: isize) -> T {
    let index = options
        .iter()
        .position(|option| *option == current)
        .unwrap_or(0);
    let direction = match delta.signum() {
        1 => Step::Next,
        -1 => Step::Prev,
        _ => return current,
    };
    let next = (0..delta.unsigned_abs()).fold(index, |at, _| {
        lib_list_cursor::step(at, options.len(), direction)
    });
    options.get(next).copied().unwrap_or(current)
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chrono::{DateTime, NaiveDate, TimeZone, Utc};
    use lib_core::Clock;
    use lib_viper::dialog::{DialogKeys, dialog_keymap};
    use lib_viper::keymap::KeyBindingConfig;

    use crate::fake::{InMemoryPorts, LedgerPricesFixture};
    use crate::protocols::SharedPorts;

    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs: the first explicit `init` wins, so each test calls it before reading any.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[crate::msg::LAYER]);
    }

    /// The Dialog keys a Dialog's legend reads, bound as `lib-shell`'s defaults bind them.
    pub fn dialog_keys() -> DialogKeys {
        DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()))
    }

    /// The instant the tests' clock reads.
    pub fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, 21, 9, 30, 0)
            .single()
            .expect("a valid, unambiguous instant")
    }

    /// The day the tests' clock reads, the day of [`now`] in UTC.
    pub fn today() -> NaiveDate {
        now().date_naive()
    }

    /// The tests' clock, on [`today`] and [`now`].
    pub fn clock() -> Clock {
        Clock::new(|| now().into(), |at| at.to_local_with_offset(0))
    }

    /// `frame`'s hints as `(commands, action)`, the commands joined by `/`, for asserting which
    /// keys a Dialog takes.
    pub fn hints(frame: &lib_viper::view::DialogFrame) -> Vec<(String, String)> {
        frame
            .hints
            .iter()
            .map(|hint| (hint.commands.join("/"), hint.action.clone()))
            .collect()
    }

    /// `(commands, action)` pairs as [`hints`] returns them.
    pub fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(commands, action)| (commands.to_string(), action.to_string()))
            .collect()
    }

    /// The sample seed, shared, with the handle the test reads it back through.
    pub fn sample() -> (Rc<RefCell<InMemoryPorts>>, SharedPorts) {
        locale();
        InMemoryPorts::sample(now()).shared()
    }

    /// The sample seed's price fetching on the tests' clock: the fixture every price-fetching
    /// Presenter test starts from.
    pub fn prices() -> LedgerPricesFixture {
        locale();
        LedgerPricesFixture::new(InMemoryPorts::sample(now()), now())
    }

    /// Prices every other sample Unit in itself, so nothing is quoted in aud and the base can be
    /// deleted; the sample's btc and vas are quoted in aud, which a delete refuses.
    pub fn unquote_aud(ports: &mut InMemoryPorts) {
        for unit in &mut ports.units.units {
            if unit.link.quote == crate::UnitId::SEED_AUD {
                unit.link.quote = unit.id;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn a_dialogs_legend_is_confirm_then_its_frames_keys_read_from_the_dialog_keys() {
        test_support::locale();

        let legend: Vec<String> = dialog_legend(&test_support::dialog_keys(), &form_hints())
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();

        assert_eq!(
            legend,
            [
                "enter confirm",
                "tab next field",
                "up/down choose",
                "esc cancel"
            ]
        );
    }

    #[test]
    fn joined_puts_each_part_after_the_last_and_is_empty_for_none() {
        test_support::locale();
        let parts = |parts: &[&str]| joined(parts.iter().map(ToString::to_string));
        assert_eq!(parts(&[]), "");
        assert_eq!(parts(&["Currency"]), "Currency");
        assert_eq!(
            parts(&["Currency", "base", "inactive"]),
            "Currency · base · inactive"
        );
    }

    #[test]
    fn ago_is_the_largest_whole_unit_since() {
        test_support::locale();
        let now = test_support::now();
        let cases = [
            (Duration::seconds(30), "just now"),
            (Duration::minutes(5), "5 minutes ago"),
            (Duration::minutes(61), "1 hour ago"),
            (Duration::days(2), "2 days ago"),
            (Duration::days(14), "2 weeks ago"),
            (Duration::days(90), "3 months ago"),
            (Duration::days(800), "2 years ago"),
        ];
        for (before, text) in cases {
            assert_eq!(ago(now - before, now), text);
        }
    }

    #[test]
    fn same_labels_are_suffixed_in_order() {
        let mut seen = Vec::new();
        let labels: Vec<_> = ["Mine", "Mine", "Other", "Mine"]
            .iter()
            .map(|label| unique_label(label, &mut seen))
            .collect();
        assert_eq!(labels, ["Mine", "Mine (2)", "Other", "Mine (3)"]);
    }
}
