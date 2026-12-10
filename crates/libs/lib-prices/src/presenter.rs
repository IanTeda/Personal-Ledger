//! One Presenter per Price Sources View: the Price Sources table, each price source Dialog and the
//! Test they run. Each takes events through `handle` and builds a plain-data view model through
//! `view_model` (`lib-viper`'s Presenter contract, ADR-0056), its text already localised from
//! [`crate::msg`], so a View only draws. [`LedgerPrices`] is the price-response input each Client
//! hosts per Open Ledger, and [`LedgerPricing`] and [`DevicePricing`] answer `lib-units`'
//! [`UnitPricing`](lib_units::UnitPricing) port.

mod delete_price_source;
mod device_price_tests;
mod fetch_text;
mod ledger_prices;
mod price_source_form;
mod price_source_test;
mod price_sources_page;
mod price_sources_table;
mod pricing;
mod source_pane;
mod unit_hand_offs;

use lib_core::{Clock, PriceSourceId};
use lib_list_cursor::Step;
use lib_locale::format::format_time_minutes;
use lib_toast::{Notice, Notify, ToastKind};
use lib_units::presenter::{ActivityLine, updates_label};
use lib_units::{UnitRow, UnitsPorts, Updates};
use lib_viper::dialog::DialogKeys;
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT_NEXT, SELECT_PREVIOUS};
use lib_viper::view::{Choice, DialogHint, Hint, count};

pub use delete_price_source::{
    DeletePriceSourceEvent, DeletePriceSourcePresenter, DeletePriceSourceViewModel,
};
pub use device_price_tests::DevicePriceTests;
#[cfg(test)]
pub(crate) use ledger_prices::write_landing;
pub use ledger_prices::{LedgerPrices, PRICE_CHECK, Received};
pub use price_source_form::{
    ApiKeyView, AuthChoice, HistoryFields, HistoryShape, KeyEyeView, KeyHelpView, PriceSourceField,
    PriceSourceFormEvent, PriceSourceFormPresenter, PriceSourceFormViewModel, TestView,
};
pub use price_source_test::{
    HistoryResponseView, ResponseView, TestHistoryView, TestResultView, TestState,
};
pub use price_sources_page::{
    PageColumns, PageLedger, PriceSourceRow, PriceSourcesPageEvent, PriceSourcesPagePresenter,
    PriceSourcesPageViewModel,
};
pub use price_sources_table::{
    PriceSourcesTableEvent, PriceSourcesTablePresenter, PriceSourcesTableViewModel, SourceColumns,
    SourceKind, SourceLine, SourceMenu, source_actions,
};
pub use pricing::{DevicePricing, LedgerPricing};

use crate::msg;
use crate::protocols::{PriceSourcesDialog, PriceSourcesOutcome, SourceCatalogue};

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
fn status_legend(keys: &DialogKeys, hints: &[DialogHint]) -> Vec<Hint> {
    keys.status_legend(lib_locale::msg::dialog_hint_confirm(), hints)
}

impl PriceSourcesOutcome {
    /// The Toast raised while the detail pane isn't docked.
    fn toast(&self) -> String {
        match self {
            Self::SourceSaved { name, .. } => msg::prices_toast_source_saved(name),
            Self::SourceDeleted { name, stranded } => {
                msg::prices_toast_source_deleted(name, count(*stranded))
            }
        }
    }

    /// What History calls the change, from the Dialog it was made in.
    fn changed(&self, dialog: Option<PriceSourcesDialog>) -> String {
        match self {
            Self::SourceSaved { name, .. }
                if matches!(
                    dialog,
                    Some(
                        PriceSourcesDialog::AddPriceSource
                            | PriceSourcesDialog::AddPriceSourceFor(_)
                    )
                ) =>
            {
                msg::prices_changed_source_added(name)
            }
            Self::SourceSaved { name, .. } => msg::prices_changed_source_edited(name),
            Self::SourceDeleted { name, .. } => msg::prices_changed_source_deleted(name),
        }
    }

    /// The line ACTIVITY logs while the detail pane is docked.
    fn activity(&self) -> String {
        match self {
            Self::SourceSaved { name, .. } => msg::prices_activity_source_saved(name),
            Self::SourceDeleted { name, .. } => msg::prices_activity_source_deleted(name),
        }
    }
}

/// An outcome landed on the table: into its ACTIVITY, newest first, while its detail pane is
/// docked and so already in view beside the row, else as a Toast (DESKTOP-125).
fn land<N: Notify + ?Sized>(
    activity: &mut Vec<ActivityLine>,
    docked: bool,
    clock: &Clock,
    outcome: &PriceSourcesOutcome,
    notify: &mut N,
) {
    if docked {
        let time = format_time_minutes(clock.local_time(clock.now()).time());
        activity.insert(
            0,
            ActivityLine {
                time,
                text: outcome.activity(),
            },
        );
    } else {
        notify.notify(Notice::Toast(ToastKind::Success, outcome.toast()));
    }
}

/// The codes of the Units source `id` names, in the Ledger's order.
fn linked_codes(
    ports: &dyn UnitsPorts,
    catalogue: &SourceCatalogue,
    id: PriceSourceId,
) -> Vec<String> {
    let Some(source) = catalogue.source(id) else {
        return Vec::new();
    };
    ports
        .units()
        .units()
        .into_iter()
        .filter(|unit| source.is_named_by(&unit.link.source))
        .map(|unit| unit.code)
        .collect()
}

/// The first Unit, by code, source `id` prices: the one a test of the source asks for.
fn first_linked(
    ports: &dyn UnitsPorts,
    catalogue: &SourceCatalogue,
    id: PriceSourceId,
) -> Option<UnitRow> {
    let source = catalogue.source(id)?;
    let units = ports.units().units();
    lib_units::units_by_code(&units)
        .into_iter()
        .find(|unit| source.is_named_by(&unit.link.source))
        .cloned()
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

    use lib_core::{Clock, Date, TimeOfDay, Timestamp};
    use lib_viper::dialog::{DialogKeys, dialog_keymap};
    use lib_viper::keymap::KeyBindingConfig;

    use crate::fake::{InMemoryPorts, InMemoryPriceSourcesFile, LedgerPricesFixture};
    use lib_units::SharedPorts;

    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs: the first explicit `init` wins, so each test calls it before reading any.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[lib_units::msg::LAYER, crate::msg::LAYER]);
    }

    /// The Dialog keys a Dialog's legend reads, bound as `lib-shell`'s defaults bind them.
    pub fn dialog_keys() -> DialogKeys {
        DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()))
    }

    /// The instant the tests' clock reads.
    pub fn now() -> Timestamp {
        Timestamp::at(Date::ymd(2026, 10, 21), TimeOfDay::hms(9, 30, 0))
    }

    /// The day the tests' clock reads, the day of [`now`] in UTC.
    pub fn today() -> Date {
        now().date_utc()
    }

    /// The tests' clock, on [`today`] and [`now`].
    pub fn clock() -> Clock {
        Clock::east_of_utc(now, 0)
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

    /// The sample seed, shared, with the device's Price Sources beside it, holding none but the
    /// built-ins and Manual entry: the handles the test reads them back through.
    pub fn sourced() -> (
        Rc<RefCell<InMemoryPorts>>,
        SharedPorts,
        Rc<InMemoryPriceSourcesFile>,
    ) {
        let (ports, shared) = sample();
        (ports, shared, Rc::new(InMemoryPriceSourcesFile::default()))
    }

    /// The sample seed's price fetching on the tests' clock: the fixture every price-fetching
    /// Presenter test starts from.
    pub fn prices() -> LedgerPricesFixture {
        locale();
        LedgerPricesFixture::new(InMemoryPorts::sample(now()), now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialogs_legend_is_confirm_then_its_frames_keys_read_from_the_dialog_keys() {
        test_support::locale();

        let legend: Vec<String> = status_legend(&test_support::dialog_keys(), &form_hints())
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
    fn same_labels_are_suffixed_in_order() {
        let mut seen = Vec::new();
        let labels: Vec<_> = ["Mine", "Mine", "Other", "Mine"]
            .iter()
            .map(|label| unique_label(label, &mut seen))
            .collect();
        assert_eq!(labels, ["Mine", "Mine (2)", "Other", "Mine (3)"]);
    }
}
