//! The Payees page's default keys, built on `lib_viper`'s [`Keymap`]. Every command is one every
//! module shares, under its flat name from `lib_viper::keymap`; Payees has none of its own.

use lib_core::PayeeId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, DELETE, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    REACTIVATE, RecordKind, SELECT,
};

use crate::msg;

use crate::presenter::PayeesPageEvent;

/// The Payees page's commands, with today's keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const PAYEES_PAGE_BINDINGS: &[Binding<PayeesPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", PayeesPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", PayeesPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", PayeesPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", PayeesPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        PayeesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        PayeesPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", PayeesPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", PayeesPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", PayeesPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", PayeesPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        PayeesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", PayeesPageEvent::Move(Step::HalfPageUp)),
    Binding::hidden(SELECT, "enter", PayeesPageEvent::OpenTransactions),
    Binding::listed_with_argument(
        NEW,
        "n",
        PayeesPageEvent::New,
        |_, _| PayeesPageEvent::New,
        "payees new",
        msg::payees_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        PayeesPageEvent::Edit,
        edit_named,
        "payees edit",
        msg::payees_command_edit,
        PAYEE,
    ),
    Binding::listed_with_argument(
        DELETE,
        "d",
        PayeesPageEvent::Delete,
        delete_named,
        "payees delete",
        msg::payees_command_delete,
        PAYEE,
    ),
    Binding::listed_with_argument(
        REACTIVATE,
        "r",
        PayeesPageEvent::Reactivate,
        |_, _| PayeesPageEvent::Reactivate,
        "payees reactivate",
        msg::payees_command_reactivate,
        PAYEE,
    ),
];

/// `payees new`'s: the new Payee's name. The palette can't hand it to the Add Dialog yet, so a
/// name typed runs as if left out.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::payees_argument_name_preview,
    values: &[],
    record: None,
}];

/// The Payee the other actions take, by name, which the Shell resolves. `payees reactivate` isn't
/// built yet, so it runs as if the Payee were left out.
const PAYEE: &[Argument] = &[Argument {
    placeholder: "payee",
    optional: true,
    preview: msg::payees_argument_payee_preview,
    values: &[],
    record: Some(RecordKind::Payee),
}];

/// `payees edit`: the Payee named, its row's **edit**; none, the selected row.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> PayeesPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => PayeesPageEvent::EditRow(PayeeId::from(id)),
        None => PayeesPageEvent::Edit,
    }
}

/// `payees delete`: the Payee named, its row's **delete**; none, the selected row.
fn delete_named(_command: &'static str, arguments: &[ArgumentValue]) -> PayeesPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => PayeesPageEvent::DeleteRow(PayeeId::from(id)),
        None => PayeesPageEvent::Delete,
    }
}

/// The Payees page's keymap under `config`'s overrides.
pub fn payees_page_keymap(config: &KeyBindingConfig) -> Keymap<PayeesPageEvent> {
    Keymap::new(PAYEES_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = payees_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(PayeesPageEvent::New));
        assert_eq!(keymap.event("e"), Some(PayeesPageEvent::Edit));
        assert_eq!(keymap.event("d"), Some(PayeesPageEvent::Delete));
        assert_eq!(keymap.event("j"), Some(PayeesPageEvent::Move(Step::Next)));
        assert_eq!(
            keymap.event("g g"),
            Some(PayeesPageEvent::Move(Step::First))
        );
        assert_eq!(keymap.event("end"), Some(PayeesPageEvent::Move(Step::Last)));
        assert_eq!(
            keymap.event("r"),
            Some(PayeesPageEvent::Reactivate),
            "r reactivates a deactivated Payee"
        );
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap = payees_page_keymap(&KeyBindingConfig::overriding("new", "a"));

        assert_eq!(keymap.event("a"), Some(PayeesPageEvent::New));
        assert_eq!(keymap.event("n"), None, "the default no longer binds");
        assert_eq!(keymap.chord(NEW), Some("a"));
        // `payees.new` names no Payees command: they all keep their flat names.
        let namespaced = payees_page_keymap(&KeyBindingConfig::overriding("payees.new", "x"));
        assert_eq!(namespaced.event("n"), Some(PayeesPageEvent::New));
    }

    #[test]
    fn the_listed_commands_are_the_references() {
        let keymap = payees_page_keymap(&KeyBindingConfig::default());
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
                ("payees new", "n", vec!["name"]),
                ("payees edit", "e", vec!["payee"]),
                ("payees delete", "d", vec!["payee"]),
                ("payees reactivate", "r", vec!["payee"]),
            ]
        );
        assert_eq!(
            keymap.event("enter"),
            Some(PayeesPageEvent::OpenTransactions)
        );
        let cafe = PayeeId::seed(3);
        assert_eq!(
            keymap.palette_event(DELETE, &[ArgumentValue::Record(cafe.row_id())]),
            Some(PayeesPageEvent::DeleteRow(cafe)),
            "delete runs on the Payee named"
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(cafe.row_id())]),
            Some(PayeesPageEvent::EditRow(cafe))
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(PayeesPageEvent::Edit),
            "with none named, the selected row as the key does"
        );
    }
}
