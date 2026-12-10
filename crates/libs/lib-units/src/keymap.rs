//! The Units page's default keys, built on `lib_viper`'s [`Keymap`]. The commands every module
//! shares keep their flat names from `lib_viper::keymap`; those only Units has are namespaced here
//! (`units.set_base`).

use lib_core::UnitId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, DELETE, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    REACTIVATE, RecordKind,
};

use crate::msg;

use crate::presenter::{UnitPricesEvent, UnitsPageEvent};

pub const TEST_SOURCE: &str = "units.test_source";
pub const NEXT_TABLE: &str = "units.next_table";
pub const SET_BASE: &str = "units.set_base";
pub const SET_PRICE: &str = "units.set_price";
pub const FETCH_NOW: &str = "units.fetch_now";
pub const FETCH_ALL: &str = "units.fetch_all";
pub const OPEN: &str = "units.open";
/// `o`: the selected Unit's Price Source, shown on its page.
pub const OPEN_SOURCE: &str = "units.open_source";
pub const EARLIER: &str = "units.earlier";
pub const LATER: &str = "units.later";
pub const GRAIN: &str = "units.grain";

/// The Units page's commands, with today's keys. The arrow, Home/End and Page keys move as `j`/`k`,
/// `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it. `units.set_base` is new: setting the base Unit
/// was only the General page's select. Its `B` is capital because `b` is the Desktop's rail toggle,
/// and a module's default must not be a Client's global key (each bin's clash test checks).
pub const UNITS_PAGE_BINDINGS: &[Binding<UnitsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", UnitsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", UnitsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", UnitsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", UnitsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        UnitsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        UnitsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", UnitsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", UnitsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", UnitsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", UnitsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        UnitsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", UnitsPageEvent::Move(Step::HalfPageUp)),
    Binding::listed(
        NEW,
        "n",
        UnitsPageEvent::New,
        "units new",
        msg::units_command_new,
    )
    .with_arguments(CODE),
    Binding::listed_with_argument(
        EDIT,
        "e",
        UnitsPageEvent::Edit(None),
        edit_named,
        "units edit",
        msg::units_command_edit,
        UNIT,
    ),
    Binding::listed_with_argument(
        DELETE,
        "d",
        UnitsPageEvent::Delete(None),
        delete_named,
        "units delete",
        msg::units_command_delete,
        UNIT,
    ),
    Binding::listed_with_argument(
        REACTIVATE,
        "r",
        UnitsPageEvent::Reactivate(None),
        reactivate_named,
        "units reactivate",
        msg::units_command_reactivate,
        UNIT,
    ),
    Binding::listed_with_argument(
        SET_BASE,
        "B",
        UnitsPageEvent::SetBase(None),
        set_base_named,
        "units set-base",
        msg::units_command_set_base,
        UNIT,
    ),
    Binding::listed_with_argument(
        SET_PRICE,
        "p",
        UnitsPageEvent::SetPrice(None),
        set_price_named,
        "units set-price",
        msg::units_command_set_price,
        UNIT,
    ),
    Binding::listed_with_argument(
        FETCH_NOW,
        "f",
        UnitsPageEvent::FetchNow(None),
        fetch_named,
        "units fetch",
        msg::units_command_fetch,
        UNIT,
    ),
    // Palette only: unbound until `[keybindings]` gives it a key.
    Binding::listed(
        FETCH_ALL,
        "",
        UnitsPageEvent::FetchAll,
        "units fetch-all",
        msg::units_command_fetch_all,
    ),
    Binding::hidden(OPEN, "enter", UnitsPageEvent::Open),
    Binding::hidden(OPEN_SOURCE, "o", UnitsPageEvent::OpenSource(None)),
    // Last, so the Desktop's page, which has no Price Sources table of its own, keeps the bindings
    // above ([`DESKTOP_UNITS_PAGE_BINDINGS`]).
    Binding::listed(
        TEST_SOURCE,
        "t",
        UnitsPageEvent::Test,
        "units test",
        msg::units_command_test,
    ),
    Binding::hidden(NEXT_TABLE, "tab", UnitsPageEvent::NextTable),
];

/// How many of [`UNITS_PAGE_BINDINGS`] the Desktop keeps: the Price Sources table's `t` and `tab`
/// are the last two, and the TUI keeps both until its redesign (#805).
const DESKTOP_BINDINGS: usize = UNITS_PAGE_BINDINGS.len() - 2;

/// The Desktop's Units page, whose Price Sources live on Settings › Price Sources (#1859): every
/// binding but the table's `t` (`units test`) and `tab`.
pub const DESKTOP_UNITS_PAGE_BINDINGS: &[Binding<UnitsPageEvent>] =
    UNITS_PAGE_BINDINGS.split_at(DESKTOP_BINDINGS).0;

/// `units new`'s: the new Unit's code. The palette can't hand it to the Add Dialog yet, so a code
/// typed runs as if left out.
const CODE: &[Argument] = &[Argument {
    placeholder: "code",
    optional: true,
    preview: msg::units_argument_code_preview,
    values: &[],
    record: None,
}];

/// The Unit the other actions take, by code, which the Shell resolves.
const UNIT: &[Argument] = &[Argument {
    placeholder: "unit",
    optional: true,
    preview: msg::units_argument_unit_preview,
    values: &[],
    record: Some(RecordKind::Unit),
}];

/// `units edit`: the Unit named, selected, `None` for the selected row as the key does.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::Edit(named(arguments))
}

/// `units reactivate`: the Unit named, `None` for the selected row.
fn reactivate_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::Reactivate(named(arguments))
}

/// `units set-base`: the Dialog with the Unit named chosen, `None` for the base Unit.
fn set_base_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::SetBase(named(arguments))
}

/// `units set-price`: the Unit named, `None` for the selected row.
fn set_price_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::SetPrice(named(arguments))
}

/// `units fetch`: the Unit named, `None` for the selected row.
fn fetch_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::FetchNow(named(arguments))
}

/// The Unit the first Argument named, if it did.
fn named(arguments: &[ArgumentValue]) -> Option<UnitId> {
    ArgumentValue::first_record(arguments).map(UnitId::from)
}

/// `units delete`: the Unit named, `None` for the selected row as the key does.
fn delete_named(_command: &'static str, arguments: &[ArgumentValue]) -> UnitsPageEvent {
    UnitsPageEvent::Delete(named(arguments))
}

/// The Units page's keymap under `config`'s overrides.
pub fn units_page_keymap(config: &KeyBindingConfig) -> Keymap<UnitsPageEvent> {
    Keymap::new(UNITS_PAGE_BINDINGS, config)
}

/// The Desktop's Units page's keymap under `config`'s overrides: [`units_page_keymap`] without the
/// Price Sources table's `t` and `tab`.
pub fn desktop_units_page_keymap(config: &KeyBindingConfig) -> Keymap<UnitsPageEvent> {
    Keymap::new(DESKTOP_UNITS_PAGE_BINDINGS, config)
}

/// The Unit prices view's commands. The moves walk the weeks as the page's walk its rows, and
/// `units.set_price` is the page's own command, so one override moves both. `back` is not here:
/// `esc` is a key the Shell keeps, which each Client hands the view as [`UnitPricesEvent::Back`].
pub const UNIT_PRICES_BINDINGS: &[Binding<UnitPricesEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", UnitPricesEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", UnitPricesEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", UnitPricesEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", UnitPricesEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        UnitPricesEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        UnitPricesEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", UnitPricesEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", UnitPricesEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", UnitPricesEvent::Move(Step::First)),
    Binding::hidden(END, "end", UnitPricesEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        UnitPricesEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", UnitPricesEvent::Move(Step::HalfPageUp)),
    Binding::hidden(EARLIER, "[", UnitPricesEvent::Earlier),
    Binding::hidden(LATER, "]", UnitPricesEvent::Later),
    Binding::hidden(GRAIN, "z", UnitPricesEvent::CycleGrain),
    Binding::hidden(SET_PRICE, "p", UnitPricesEvent::SetPrice),
];

/// The Unit prices view's keymap under `config`'s overrides.
pub fn unit_prices_keymap(config: &KeyBindingConfig) -> Keymap<UnitPricesEvent> {
    Keymap::new(UNIT_PRICES_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event_for_a_shared_and_a_namespaced_command() {
        let keymap = units_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("d"), Some(UnitsPageEvent::Delete(None)));
        assert_eq!(keymap.event("B"), Some(UnitsPageEvent::SetBase(None)));
        assert_eq!(keymap.event("p"), Some(UnitsPageEvent::SetPrice(None)));
        assert_eq!(keymap.event("f"), Some(UnitsPageEvent::FetchNow(None)));
        assert_eq!(keymap.event("g g"), Some(UnitsPageEvent::Move(Step::First)));
        assert_eq!(keymap.event("down"), Some(UnitsPageEvent::Move(Step::Next)));
        assert_eq!(keymap.event("end"), Some(UnitsPageEvent::Move(Step::Last)));
        assert_eq!(
            keymap.event("pageup"),
            Some(UnitsPageEvent::Move(Step::HalfPageUp))
        );
        assert_eq!(keymap.event("enter"), Some(UnitsPageEvent::Open));
        assert_eq!(keymap.event("q"), None);
    }

    #[test]
    fn the_tui_keeps_the_price_sources_tables_t_and_tab_which_the_desktops_keymap_drops() {
        let config = KeyBindingConfig::default();
        let tui = units_page_keymap(&config);
        let desktop = desktop_units_page_keymap(&config);

        assert_eq!(tui.event("t"), Some(UnitsPageEvent::Test));
        assert_eq!(tui.event("tab"), Some(UnitsPageEvent::NextTable));
        assert_eq!(desktop.event("t"), None);
        assert_eq!(desktop.event("tab"), None);
        let dropped: Vec<_> = UNITS_PAGE_BINDINGS[DESKTOP_BINDINGS..]
            .iter()
            .map(|binding| binding.command)
            .collect();
        assert_eq!(dropped, [TEST_SOURCE, NEXT_TABLE]);
    }

    #[test]
    fn the_unit_prices_keys_step_the_window_and_share_set_price_with_the_page() {
        let keymap = unit_prices_keymap(&KeyBindingConfig::default());
        assert_eq!(keymap.event("["), Some(UnitPricesEvent::Earlier));
        assert_eq!(keymap.event("]"), Some(UnitPricesEvent::Later));
        assert_eq!(keymap.event("z"), Some(UnitPricesEvent::CycleGrain));
        assert_eq!(keymap.event("j"), Some(UnitPricesEvent::Move(Step::Next)));

        let config = KeyBindingConfig::overriding("units.set_price", "P");
        assert_eq!(
            unit_prices_keymap(&config).event("P"),
            Some(UnitPricesEvent::SetPrice)
        );
        assert_eq!(
            units_page_keymap(&config).event("P"),
            Some(UnitsPageEvent::SetPrice(None))
        );
    }

    #[test]
    fn a_keybindings_override_of_a_shared_name_moves_its_event_to_the_new_chord() {
        let keymap = units_page_keymap(&KeyBindingConfig::overriding("delete", "ctrl+x"));

        assert_eq!(keymap.event("ctrl+x"), Some(UnitsPageEvent::Delete(None)));
        assert_eq!(keymap.event("d"), None, "the default no longer binds");
        assert_eq!(keymap.chord(DELETE), Some("ctrl+x"));
    }

    #[test]
    fn a_keybindings_override_of_a_namespaced_name_moves_only_that_command() {
        let keymap = units_page_keymap(&KeyBindingConfig::overriding("units.set_base", "S"));

        assert_eq!(keymap.event("S"), Some(UnitsPageEvent::SetBase(None)));
        assert_eq!(keymap.event("B"), None);
        // `set_base` alone names no Units command, so it can't move this one.
        let flat = units_page_keymap(&KeyBindingConfig::overriding("set_base", "x"));
        assert_eq!(flat.event("B"), Some(UnitsPageEvent::SetBase(None)));
    }

    #[test]
    fn the_listed_commands_are_the_references_and_the_desktop_has_no_test_or_tab() {
        let keymap = desktop_units_page_keymap(&KeyBindingConfig::default());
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
                ("units new", "n", vec!["code"]),
                ("units edit", "e", vec!["unit"]),
                ("units delete", "d", vec!["unit"]),
                ("units reactivate", "r", vec!["unit"]),
                ("units set-base", "B", vec!["unit"]),
                ("units set-price", "p", vec!["unit"]),
                ("units fetch", "f", vec!["unit"]),
                ("units fetch-all", "", vec![]),
            ]
        );
        assert_eq!(keymap.event("tab"), None);
        assert_eq!(keymap.event("t"), None);
        assert_eq!(keymap.event("o"), Some(UnitsPageEvent::OpenSource(None)));
        let vas = ArgumentValue::Record(UnitId::SEED_VAS.row_id());
        for (command, event) in [
            (SET_BASE, UnitsPageEvent::SetBase(Some(UnitId::SEED_VAS))),
            (EDIT, UnitsPageEvent::Edit(Some(UnitId::SEED_VAS))),
            (
                REACTIVATE,
                UnitsPageEvent::Reactivate(Some(UnitId::SEED_VAS)),
            ),
            (SET_PRICE, UnitsPageEvent::SetPrice(Some(UnitId::SEED_VAS))),
            (FETCH_NOW, UnitsPageEvent::FetchNow(Some(UnitId::SEED_VAS))),
        ] {
            assert_eq!(
                keymap.palette_event(command, std::slice::from_ref(&vas)),
                Some(event),
                "{command} runs on the Unit named"
            );
        }
        assert_eq!(
            keymap.palette_event(SET_BASE, &[]),
            Some(UnitsPageEvent::SetBase(None))
        );
        assert_eq!(
            keymap.palette_event(DELETE, &[ArgumentValue::Record(UnitId::SEED_VAS.row_id())]),
            Some(UnitsPageEvent::Delete(Some(UnitId::SEED_VAS))),
            "units delete runs on the Unit named"
        );
        assert_eq!(
            keymap.palette_event(DELETE, &[]),
            Some(UnitsPageEvent::Delete(None))
        );
    }
}
