//! The Bills page's default keys, built on `lib_viper`'s [`Keymap`]. The commands every module
//! shares keep their flat names from `lib_viper::keymap`; those only Bills has are namespaced here
//! (`bills.pay`). The palette lists `new`, `edit`, `pay` and `skip`; the tab, period and filter
//! keys are key rows, hidden from it (#1594). Each is today's key, checked against both Clients' global keys by their clash
//! tests.

use lib_core::BillPlanId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    RecordKind, SELECT,
};

use crate::msg;

use crate::BillStatus;
use crate::presenter::{BillsPageEvent, PlannerEvent, ScheduleEvent};

pub const NEXT_TAB: &str = "bills.next_tab";
pub const PAY: &str = "bills.pay";
pub const SKIP: &str = "bills.skip";
pub const PREVIOUS_PERIOD: &str = "bills.previous_period";
pub const NEXT_PERIOD: &str = "bills.next_period";
pub const ALL: &str = "bills.all";
pub const FILTERS: &str = "bills.filters";
pub const CHIP_PAID: &str = "bills.chip_paid";
pub const CHIP_SKIPPED: &str = "bills.chip_skipped";
pub const CHIP_OVERDUE: &str = "bills.chip_overdue";
pub const CHIP_DUE: &str = "bills.chip_due";
pub const CHIP_UPCOMING: &str = "bills.chip_upcoming";

/// A Schedule command, which the palette lists as `name`.
const fn schedule(
    command: &'static str,
    chord: &'static str,
    event: ScheduleEvent,
    name: &'static str,
    description: fn() -> String,
) -> Binding<BillsPageEvent> {
    Binding::listed(
        command,
        chord,
        BillsPageEvent::Schedule(event),
        name,
        description,
    )
}

/// A Schedule key the palette doesn't list: a tab, period, scope or status toggle only moves around
/// the screen, so it is a key row, not a Command (`docs/commands.md`).
const fn schedule_key(
    command: &'static str,
    chord: &'static str,
    event: ScheduleEvent,
) -> Binding<BillsPageEvent> {
    Binding::hidden(command, chord, BillsPageEvent::Schedule(event))
}

/// The Bills page's commands, with today's keys. A Schedule command does nothing on the Planner,
/// and `edit` nothing on the Schedule. The arrow, Home/End and Page keys move as `j`/`k`, `g g`/`G`
/// and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it; `select` opens the
/// row.
pub const BILLS_PAGE_BINDINGS: &[Binding<BillsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", BillsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", BillsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", BillsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", BillsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        BillsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        BillsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", BillsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", BillsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", BillsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", BillsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        BillsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", BillsPageEvent::Move(Step::HalfPageUp)),
    Binding::hidden(SELECT, "enter", BillsPageEvent::Open),
    Binding::listed_with_argument(
        NEW,
        "n",
        BillsPageEvent::New,
        |_, _| BillsPageEvent::New,
        "bills new",
        msg::bills_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        BillsPageEvent::Planner(PlannerEvent::Edit(None)),
        edit_named,
        "bills edit",
        msg::bills_command_edit,
        BILL_PLAN,
    ),
    Binding::hidden(NEXT_TAB, "tab", BillsPageEvent::NextTab),
    schedule(
        PAY,
        "p",
        ScheduleEvent::Pay,
        "bills pay",
        msg::bills_command_pay,
    ),
    schedule(
        SKIP,
        "s",
        ScheduleEvent::Skip,
        "bills skip",
        msg::bills_command_skip,
    ),
    schedule_key(PREVIOUS_PERIOD, "[", ScheduleEvent::PrevPeriod),
    schedule_key(NEXT_PERIOD, "]", ScheduleEvent::NextPeriod),
    schedule_key(ALL, "0", ScheduleEvent::ToggleAll),
    schedule_key(FILTERS, "f", ScheduleEvent::CycleFilter),
    schedule_key(CHIP_PAID, "1", ScheduleEvent::ToggleChip(BillStatus::Paid)),
    schedule_key(
        CHIP_SKIPPED,
        "2",
        ScheduleEvent::ToggleChip(BillStatus::Skipped),
    ),
    schedule_key(
        CHIP_OVERDUE,
        "3",
        ScheduleEvent::ToggleChip(BillStatus::Overdue),
    ),
    schedule_key(CHIP_DUE, "4", ScheduleEvent::ToggleChip(BillStatus::Due)),
    schedule_key(
        CHIP_UPCOMING,
        "5",
        ScheduleEvent::ToggleChip(BillStatus::Upcoming),
    ),
];

/// `bills new`'s: the new Bill Plan's name. The palette can't hand it to the Add Dialog yet, so a
/// name typed runs as if left out.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::bills_argument_name_preview,
    values: &[],
    record: None,
}];

/// `bills edit`'s: the Bill Plan by name, which the Shell resolves.
const BILL_PLAN: &[Argument] = &[Argument {
    placeholder: "bill-plan",
    optional: true,
    preview: msg::bills_argument_bill_plan_preview,
    values: &[],
    record: Some(RecordKind::BillPlan),
}];

/// `bills edit`: the Bill Plan named, `None` for the selected one as the key does.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> BillsPageEvent {
    BillsPageEvent::Planner(PlannerEvent::Edit(
        ArgumentValue::first_record(arguments).map(BillPlanId::from),
    ))
}

/// The Bills page's keymap under `config`'s overrides.
pub fn bills_page_keymap(config: &KeyBindingConfig) -> Keymap<BillsPageEvent> {
    Keymap::new(BILLS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event_for_a_shared_and_a_namespaced_command() {
        let keymap = bills_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(BillsPageEvent::New));
        assert_eq!(
            keymap.event("p"),
            Some(BillsPageEvent::Schedule(ScheduleEvent::Pay))
        );
        assert_eq!(
            keymap.event("3"),
            Some(BillsPageEvent::Schedule(ScheduleEvent::ToggleChip(
                BillStatus::Overdue
            )))
        );
        assert_eq!(keymap.event("q"), None);
    }

    #[test]
    fn the_arrows_move_and_enter_opens() {
        let keymap = bills_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("up"), Some(BillsPageEvent::Move(Step::Prev)));
        assert_eq!(
            keymap.event("home"),
            Some(BillsPageEvent::Move(Step::First))
        );
        assert_eq!(
            keymap.event("pagedown"),
            Some(BillsPageEvent::Move(Step::HalfPageDown))
        );
        assert_eq!(keymap.event("enter"), Some(BillsPageEvent::Open));
        let moved = bills_page_keymap(&KeyBindingConfig::overriding("arrow_up", "ctrl+p"));
        assert_eq!(
            moved.event("ctrl+p"),
            Some(BillsPageEvent::Move(Step::Prev))
        );
        assert_eq!(moved.event("up"), None);
    }

    #[test]
    fn a_keybindings_override_of_a_namespaced_name_moves_only_that_command() {
        let keymap = bills_page_keymap(&KeyBindingConfig::overriding("bills.pay", "P"));

        assert_eq!(
            keymap.event("P"),
            Some(BillsPageEvent::Schedule(ScheduleEvent::Pay))
        );
        assert_eq!(keymap.event("p"), None);
        // `pay` alone names no Bills command, so it can't move this one.
        let flat = bills_page_keymap(&KeyBindingConfig::overriding("pay", "x"));
        assert_eq!(
            flat.event("p"),
            Some(BillsPageEvent::Schedule(ScheduleEvent::Pay))
        );
    }

    #[test]
    fn the_listed_commands_are_the_references_and_the_view_keys_are_hidden() {
        let keymap = bills_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                lib_viper::keymap::Palette::Listed {
                    name, arguments, ..
                } => Some((
                    name,
                    bound.chord,
                    arguments.iter().map(|a| a.placeholder).collect::<Vec<_>>(),
                )),
                lib_viper::keymap::Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("bills new", "n", vec!["name"]),
                ("bills edit", "e", vec!["bill-plan"]),
                ("bills pay", "p", vec![]),
                ("bills skip", "s", vec![]),
            ]
        );
        assert_eq!(keymap.event("tab"), Some(BillsPageEvent::NextTab));
        let rent = BillPlanId::seed(1);
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(rent.row_id())]),
            Some(BillsPageEvent::Planner(PlannerEvent::Edit(Some(rent)))),
            "edit runs on the Bill Plan named"
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(BillsPageEvent::Planner(PlannerEvent::Edit(None)))
        );
    }
}
