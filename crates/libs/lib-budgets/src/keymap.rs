//! The Budgets page's default keys, built on `lib_viper`'s [`Keymap`]. The commands every module
//! shares keep their flat names from `lib_viper::keymap`; those only Budgets has are namespaced here
//! (`budgets.fill`). Each is today's key, checked against both Clients' global keys by their clash
//! tests.
//!
//! The tabs share some keys, each to an event of its own: `[`/`]` step the Progress month or the
//! Plan and History range, `h`/`l` the Plan cell or the History month, and `x` clears a Plan cell
//! but exports History. Such a command is bound once per tab under one name, so one override moves
//! it on every tab, and the page takes the event for the tab shown ([`Keymap::events`]). The
//! Budget-wide verbs the palette lists (`budgets duplicate`, `budgets archive`, …) have no key until
//! `[keybindings]` gives them one. The tabs, the period steps and the Plan grid's keys are key
//! rows, hidden from the palette (#1594).

use lib_core::configuration::KeyBindingConfig;
use lib_core::{BudgetId, CategoryId};
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    RecordKind, SELECT,
};

use crate::msg;
use crate::presenter::{BudgetsPageEvent, BudgetsTab, HistoryEvent, PlanEvent, ProgressEvent};

pub const NEXT_TAB: &str = "budgets.next_tab";
pub const SHOW_PROGRESS: &str = "budgets.show_progress";
pub const SHOW_PLAN: &str = "budgets.show_plan";
pub const SHOW_HISTORY: &str = "budgets.show_history";
pub const SWITCH: &str = "budgets.switch";
pub const EDIT_BUDGET: &str = "budgets.edit_budget";
pub const MANAGE: &str = "budgets.manage";
pub const DUPLICATE: &str = "budgets.duplicate";
pub const SET_DEFAULT: &str = "budgets.set_default";
pub const ARCHIVE: &str = "budgets.archive";
pub const RESTORE: &str = "budgets.restore";
pub const PREVIOUS_PERIOD: &str = "budgets.previous_period";
pub const NEXT_PERIOD: &str = "budgets.next_period";
pub const STOP: &str = "budgets.stop";
pub const BUDGET_CATEGORY: &str = "budgets.budget_category";
pub const COLUMN_LEFT: &str = "budgets.column_left";
pub const COLUMN_RIGHT: &str = "budgets.column_right";
pub const ARROW_LEFT: &str = "budgets.arrow_left";
pub const ARROW_RIGHT: &str = "budgets.arrow_right";
pub const EDIT_CELL: &str = "budgets.edit_cell";
pub const ROLLOVER: &str = "budgets.rollover";
pub const FILL: &str = "budgets.fill";
pub const CLEAR: &str = "budgets.clear";
pub const CLEAR_BACKSPACE: &str = "budgets.clear_backspace";
pub const ZERO: &str = "budgets.zero";
pub const EXPORT: &str = "budgets.export";

use BudgetsPageEvent::{History, Plan, Progress};

/// The Budgets page's commands, with today's keys. The moves and `select` act on the tab shown;
/// the arrow, Home/End and Page keys move as `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each
/// under its own name so an override can move it.
pub const BUDGETS_PAGE_BINDINGS: &[Binding<BudgetsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", BudgetsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", BudgetsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", BudgetsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", BudgetsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        BudgetsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        BudgetsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", BudgetsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", BudgetsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", BudgetsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", BudgetsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        BudgetsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", BudgetsPageEvent::Move(Step::HalfPageUp)),
    Binding::hidden(SELECT, "enter", BudgetsPageEvent::Open),
    Binding::hidden(NEXT_TAB, "tab", BudgetsPageEvent::NextTab),
    Binding::hidden(
        SHOW_PROGRESS,
        "1",
        BudgetsPageEvent::ShowTab(BudgetsTab::Progress),
    ),
    Binding::hidden(SHOW_PLAN, "2", BudgetsPageEvent::ShowTab(BudgetsTab::Plan)),
    Binding::hidden(
        SHOW_HISTORY,
        "3",
        BudgetsPageEvent::ShowTab(BudgetsTab::History),
    ),
    Binding::listed_with_argument(
        NEW,
        "n",
        BudgetsPageEvent::New,
        new_named,
        "budgets new",
        msg::budgets_command_new,
        NAME,
    ),
    Binding::listed(
        EDIT_BUDGET,
        "",
        BudgetsPageEvent::EditBudget,
        "budgets edit",
        msg::budgets_command_edit,
    ),
    // Bare `b` is the Shell's rail toggle, so the Switcher takes the shifted key (#400).
    Binding::listed_with_argument(
        SWITCH,
        "B",
        BudgetsPageEvent::Switch(None),
        switch_named,
        "budgets switch",
        msg::budgets_command_switch,
        BUDGET,
    ),
    Binding::listed(
        MANAGE,
        "",
        BudgetsPageEvent::Manage,
        "budgets manage",
        msg::budgets_command_manage,
    ),
    Binding::listed(
        DUPLICATE,
        "",
        BudgetsPageEvent::Duplicate,
        "budgets duplicate",
        msg::budgets_command_duplicate,
    ),
    Binding::listed(
        SET_DEFAULT,
        "",
        BudgetsPageEvent::SetDefault,
        "budgets set-default",
        msg::budgets_command_set_default,
    ),
    Binding::listed(
        ARCHIVE,
        "",
        BudgetsPageEvent::Archive,
        "budgets archive",
        msg::budgets_command_archive,
    ),
    Binding::listed(
        RESTORE,
        "",
        BudgetsPageEvent::Restore,
        "budgets restore",
        msg::budgets_command_restore,
    ),
    // Progress.
    Binding::hidden(
        PREVIOUS_PERIOD,
        "[",
        Progress(ProgressEvent::PreviousPeriod),
    ),
    Binding::hidden(NEXT_PERIOD, "]", Progress(ProgressEvent::NextPeriod)),
    Binding::listed_with_argument(
        BUDGET_CATEGORY,
        "c",
        Progress(ProgressEvent::BudgetCategory(None, None)),
        budget_category_named,
        "budgets budget-category",
        msg::budgets_command_budget_category,
        CATEGORY_AMOUNT,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        Progress(ProgressEvent::EditAmount(None, None)),
        set_amount_named,
        "budgets set-amount",
        msg::budgets_command_set_amount,
        CATEGORY_AMOUNT,
    ),
    Binding::listed_with_argument(
        STOP,
        "s",
        Progress(ProgressEvent::Stop(None)),
        stop_named,
        "budgets stop",
        msg::budgets_command_stop,
        CATEGORY,
    ),
    // Plan.
    Binding::hidden(PREVIOUS_PERIOD, "[", Plan(PlanEvent::PreviousRange)),
    Binding::hidden(NEXT_PERIOD, "]", Plan(PlanEvent::NextRange)),
    Binding::hidden(BUDGET_CATEGORY, "c", Plan(PlanEvent::BudgetCategory)),
    Binding::hidden(COLUMN_LEFT, "h", Plan(PlanEvent::ColumnLeft)),
    Binding::hidden(COLUMN_RIGHT, "l", Plan(PlanEvent::ColumnRight)),
    Binding::hidden(ARROW_LEFT, "left", Plan(PlanEvent::ColumnLeft)),
    Binding::hidden(ARROW_RIGHT, "right", Plan(PlanEvent::ColumnRight)),
    Binding::hidden(EDIT_CELL, "i", Plan(PlanEvent::StartEdit)),
    Binding::hidden(ROLLOVER, "r", Plan(PlanEvent::CycleRollover)),
    Binding::listed(
        FILL,
        "f",
        Plan(PlanEvent::Fill),
        "budgets fill",
        msg::budgets_command_fill,
    ),
    Binding::hidden(CLEAR, "x", Plan(PlanEvent::Clear)),
    Binding::hidden(CLEAR_BACKSPACE, "backspace", Plan(PlanEvent::Clear)),
    Binding::hidden(ZERO, "0", Plan(PlanEvent::Zero)),
    // History.
    Binding::hidden(PREVIOUS_PERIOD, "[", History(HistoryEvent::PreviousRange)),
    Binding::hidden(NEXT_PERIOD, "]", History(HistoryEvent::NextRange)),
    Binding::hidden(COLUMN_LEFT, "h", History(HistoryEvent::MonthLeft)),
    Binding::hidden(COLUMN_RIGHT, "l", History(HistoryEvent::MonthRight)),
    Binding::hidden(ARROW_LEFT, "left", History(HistoryEvent::MonthLeft)),
    Binding::hidden(ARROW_RIGHT, "right", History(HistoryEvent::MonthRight)),
    Binding::listed(
        EXPORT,
        "x",
        History(HistoryEvent::Export),
        "budgets export",
        msg::budgets_command_export,
    ),
];

/// `budgets new`'s: the new Budget's name.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::budgets_argument_name_preview,
    values: &[],
    record: None,
}];

/// `budgets switch`'s: the Budget to switch to, by name, which the Shell resolves.
const BUDGET: &[Argument] = &[Argument {
    placeholder: "budget",
    optional: true,
    preview: msg::budgets_argument_budget_preview,
    values: &[],
    record: Some(RecordKind::Budget),
}];

/// `budgets stop`'s: the Category to stop budgeting, by name, which the Shell resolves.
const CATEGORY: &[Argument] = &[Argument {
    placeholder: "category",
    optional: true,
    preview: msg::budgets_argument_category_preview,
    values: &[],
    record: Some(RecordKind::Category),
}];

/// `budgets budget-category`'s and `budgets set-amount`'s: the Category, which the Shell resolves,
/// then its Budget Amount as typed, which the Dialog's amount field judges.
const CATEGORY_AMOUNT: &[Argument] = &[
    Argument {
        placeholder: "category",
        optional: true,
        preview: msg::budgets_argument_category_preview,
        values: &[],
        record: Some(RecordKind::Category),
    },
    Argument {
        placeholder: "amount",
        optional: true,
        preview: msg::budgets_argument_amount_preview,
        values: &[],
        record: None,
    },
];

/// `budgets new`: the name typed isn't handed to the New budget Dialog yet, so it runs as if left
/// out.
fn new_named(_command: &'static str, _arguments: &[ArgumentValue]) -> BudgetsPageEvent {
    BudgetsPageEvent::New
}

/// `budgets switch`: the Budget named, shown; `None` for the Switcher.
fn switch_named(_command: &'static str, arguments: &[ArgumentValue]) -> BudgetsPageEvent {
    BudgetsPageEvent::Switch(ArgumentValue::first_record(arguments).map(BudgetId::from))
}

/// `budgets budget-category`: the Category named and the amount typed after it.
fn budget_category_named(_command: &'static str, arguments: &[ArgumentValue]) -> BudgetsPageEvent {
    Progress(ProgressEvent::BudgetCategory(
        category(arguments),
        amount(arguments),
    ))
}

/// `budgets set-amount`: the Category named and the amount typed after it.
fn set_amount_named(_command: &'static str, arguments: &[ArgumentValue]) -> BudgetsPageEvent {
    Progress(ProgressEvent::EditAmount(
        category(arguments),
        amount(arguments),
    ))
}

/// `budgets stop`: the Category named.
fn stop_named(_command: &'static str, arguments: &[ArgumentValue]) -> BudgetsPageEvent {
    Progress(ProgressEvent::Stop(category(arguments)))
}

fn category(arguments: &[ArgumentValue]) -> Option<CategoryId> {
    ArgumentValue::first_record(arguments).map(CategoryId::from)
}

/// The text typed as the Argument after the Category, `None` when nothing was.
fn amount(arguments: &[ArgumentValue]) -> Option<String> {
    match arguments.get(1) {
        Some(ArgumentValue::Text(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

/// The Budgets page's keymap under `config`'s overrides.
pub fn budgets_page_keymap(config: &KeyBindingConfig) -> Keymap<BudgetsPageEvent> {
    Keymap::new(BUDGETS_PAGE_BINDINGS, config)
}

/// The keymap on `tab`: a chord reaches the tab's own bindings and those every tab takes, so a key
/// another tab binds goes on to the Shell, while the palette finds every command by name, `tab`'s
/// own binding of it first and else its first, whose tab the page shows first.
pub fn tab_keymap(keymap: &Keymap<BudgetsPageEvent>, tab: BudgetsTab) -> Keymap<BudgetsPageEvent> {
    keymap.scoped(|event| event.tab().is_none_or(|own| own == tab))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Keymap<BudgetsPageEvent> {
        budgets_page_keymap(&KeyBindingConfig::default())
    }

    #[test]
    fn a_shared_chord_reaches_the_event_of_the_tab_shown() {
        let keymap = defaults();

        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Plan).event("x"),
            Some(Plan(PlanEvent::Clear))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::History).event("x"),
            Some(History(HistoryEvent::Export))
        );
        assert_eq!(tab_keymap(&keymap, BudgetsTab::Progress).event("x"), None);
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Progress).event("["),
            Some(Progress(ProgressEvent::PreviousPeriod))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::History).event("j"),
            Some(BudgetsPageEvent::Move(Step::Next))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::History).event("c"),
            None,
            "History budgets no Category"
        );
    }

    #[test]
    fn the_budget_verbs_declare_their_arguments_and_the_palette_runs_them_as_their_keys() {
        let keymap = defaults();
        let placeholders = |command: &str| {
            keymap.bindings().find_map(|bound| match bound.palette {
                lib_viper::keymap::Palette::Listed { arguments, .. }
                    if bound.command == command =>
                {
                    Some(
                        arguments
                            .iter()
                            .map(|argument| argument.placeholder)
                            .collect::<Vec<_>>(),
                    )
                }
                _ => None,
            })
        };

        assert_eq!(placeholders(NEW), Some(vec!["name"]));
        assert_eq!(placeholders(SWITCH), Some(vec!["budget"]));
        assert_eq!(
            placeholders(BUDGET_CATEGORY),
            Some(vec!["category", "amount"])
        );
        assert_eq!(placeholders(ARCHIVE), Some(vec![]));
        assert_eq!(
            keymap.palette_event(NEW, &[ArgumentValue::Text("Holiday".to_string())]),
            Some(BudgetsPageEvent::New)
        );
        let dining = CategoryId::seed(4);
        let named = ArgumentValue::Record(dining.row_id());
        assert_eq!(
            keymap.palette_event(
                BUDGET_CATEGORY,
                &[named.clone(), ArgumentValue::Text("300".to_string())]
            ),
            Some(Progress(ProgressEvent::BudgetCategory(
                Some(dining),
                Some("300".to_string())
            )))
        );
        assert_eq!(
            keymap.palette_event(
                EDIT,
                &[named.clone(), ArgumentValue::Text("abc".to_string())]
            ),
            Some(Progress(ProgressEvent::EditAmount(
                Some(dining),
                Some("abc".to_string())
            ))),
            "the amount goes to the Dialog as typed, for its own validation"
        );
        assert_eq!(
            keymap.palette_event(EDIT, std::slice::from_ref(&named)),
            Some(Progress(ProgressEvent::EditAmount(Some(dining), None)))
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(Progress(ProgressEvent::EditAmount(None, None)))
        );
        let budget = BudgetId::seed(1);
        assert_eq!(
            keymap.palette_event(SWITCH, &[ArgumentValue::Record(budget.row_id())]),
            Some(BudgetsPageEvent::Switch(Some(budget)))
        );
    }

    #[test]
    fn the_palette_runs_a_shared_command_on_the_tab_shown_or_its_first_tab() {
        let keymap = defaults();

        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::History).event_for(NEXT_PERIOD),
            Some(History(HistoryEvent::NextRange))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Progress).event_for(FILL),
            Some(Plan(PlanEvent::Fill))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Plan).event_for(ARCHIVE),
            Some(BudgetsPageEvent::Archive)
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Plan).event_for("budgets.nothing"),
            None
        );
    }

    #[test]
    fn an_override_moves_a_command_on_every_tab_that_binds_it() {
        let keymap = budgets_page_keymap(&KeyBindingConfig::overriding(NEXT_PERIOD, "ctrl+n"));

        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Plan).event("ctrl+n"),
            Some(Plan(PlanEvent::NextRange))
        );
        assert_eq!(
            tab_keymap(&keymap, BudgetsTab::Progress).event("ctrl+n"),
            Some(Progress(ProgressEvent::NextPeriod))
        );
        assert_eq!(tab_keymap(&keymap, BudgetsTab::Plan).event("]"), None);
        let bound = budgets_page_keymap(&KeyBindingConfig::overriding(ARCHIVE, "A"));
        assert_eq!(
            tab_keymap(&bound, BudgetsTab::Progress).event("A"),
            Some(BudgetsPageEvent::Archive)
        );
    }

    #[test]
    fn the_budget_wide_verbs_have_no_key_until_one_is_bound() {
        let keymap = defaults();
        for command in [
            EDIT_BUDGET,
            MANAGE,
            DUPLICATE,
            SET_DEFAULT,
            ARCHIVE,
            RESTORE,
        ] {
            assert_eq!(keymap.chord(command), Some(""), "{command}");
        }
        assert_eq!(keymap.event(""), None);
    }

    #[test]
    fn the_listed_commands_are_the_references_and_the_view_keys_are_hidden() {
        let keymap = defaults();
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
                ("budgets new", "n", vec!["name"]),
                ("budgets edit", "", vec![]),
                ("budgets switch", "B", vec!["budget"]),
                ("budgets manage", "", vec![]),
                ("budgets duplicate", "", vec![]),
                ("budgets set-default", "", vec![]),
                ("budgets archive", "", vec![]),
                ("budgets restore", "", vec![]),
                ("budgets budget-category", "c", vec!["category", "amount"]),
                ("budgets set-amount", "e", vec!["category", "amount"]),
                ("budgets stop", "s", vec!["category"]),
                ("budgets fill", "f", vec![]),
                ("budgets export", "x", vec![]),
            ]
        );
        assert_eq!(
            keymap.palette_event(STOP, &[ArgumentValue::Record(CategoryId::seed(4).row_id())]),
            Some(Progress(ProgressEvent::Stop(Some(CategoryId::seed(4))))),
            "stop runs on the Category named"
        );
    }
}
