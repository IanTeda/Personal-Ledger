//! The Institutions page's default keys, built on `lib_viper`'s [`Keymap`]. Every command is one
//! every module shares, under its flat name from `lib_viper::keymap`; Institutions has none of its
//! own. `new`, `edit` and `delete` are listed with an optional Argument, which runs as if left out
//! until the palette can name a record (#1613).

use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, Binding, DELETE, EDIT, END, HALF_PAGE_DOWN, HALF_PAGE_UP, HOME,
    Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
};

use crate::msg;

use crate::presenter::InstitutionsPageEvent;

/// The Institutions page's commands, with today's keys for the shared ones. The arrow, Home/End and
/// Page keys move as `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an
/// override can move it.
pub const INSTITUTIONS_PAGE_BINDINGS: &[Binding<InstitutionsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", InstitutionsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", InstitutionsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", InstitutionsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", InstitutionsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        InstitutionsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        InstitutionsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", InstitutionsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", InstitutionsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", InstitutionsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", InstitutionsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        InstitutionsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        InstitutionsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::listed_with_argument(
        NEW,
        "n",
        InstitutionsPageEvent::New,
        |_, _| InstitutionsPageEvent::New,
        "institutions new",
        msg::institutions_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        InstitutionsPageEvent::Edit,
        |_, _| InstitutionsPageEvent::Edit,
        "institutions edit",
        msg::institutions_command_edit,
        INSTITUTION,
    ),
    Binding::listed_with_argument(
        DELETE,
        "d",
        InstitutionsPageEvent::Delete,
        |_, _| InstitutionsPageEvent::Delete,
        "institutions delete",
        msg::institutions_command_delete,
        INSTITUTION,
    ),
];

/// `institutions new`'s: the new Institution's name. The palette can't hand it to the Add Dialog
/// yet, so a name typed runs as if left out until `Arguments that name a record` (#1613).
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::institutions_argument_name_preview,
    values: &[],
    record: None,
}];

/// `institutions edit`'s and `delete`'s: the Institution by name, run as if left out for now.
const INSTITUTION: &[Argument] = &[Argument {
    placeholder: "institution",
    optional: true,
    preview: msg::institutions_argument_institution_preview,
    values: &[],
    record: None,
}];

/// The Institutions page's keymap under `config`'s overrides.
pub fn institutions_page_keymap(config: &KeyBindingConfig) -> Keymap<InstitutionsPageEvent> {
    Keymap::new(INSTITUTIONS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = institutions_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(InstitutionsPageEvent::New));
        assert_eq!(keymap.event("e"), Some(InstitutionsPageEvent::Edit));
        assert_eq!(keymap.event("d"), Some(InstitutionsPageEvent::Delete));
        assert_eq!(
            keymap.event("j"),
            Some(InstitutionsPageEvent::Move(Step::Next))
        );
        assert_eq!(
            keymap.event("g g"),
            Some(InstitutionsPageEvent::Move(Step::First))
        );
        assert_eq!(
            keymap.event("end"),
            Some(InstitutionsPageEvent::Move(Step::Last))
        );
        assert_eq!(keymap.event("r"), None);
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap = institutions_page_keymap(&KeyBindingConfig::overriding("new", "a"));

        assert_eq!(keymap.event("a"), Some(InstitutionsPageEvent::New));
        assert_eq!(keymap.event("n"), None, "the default no longer binds");
        assert_eq!(keymap.chord(NEW), Some("a"));
        // `institutions.new` names no Institutions command: they all keep their flat names.
        let namespaced =
            institutions_page_keymap(&KeyBindingConfig::overriding("institutions.new", "x"));
        assert_eq!(namespaced.event("n"), Some(InstitutionsPageEvent::New));
    }

    #[test]
    fn the_verbs_are_listed_as_the_reference_gives_them() {
        crate::presenter::test_support::locale();
        let keymap = institutions_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                lib_viper::keymap::Palette::Listed {
                    name,
                    description,
                    arguments,
                    ..
                } => Some((
                    name,
                    bound.chord,
                    description(),
                    arguments.iter().map(|a| a.placeholder).collect::<Vec<_>>(),
                )),
                lib_viper::keymap::Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    "institutions new",
                    "n",
                    "add an Institution".to_string(),
                    vec!["name"]
                ),
                (
                    "institutions edit",
                    "e",
                    "edit an Institution".to_string(),
                    vec!["institution"]
                ),
                (
                    "institutions delete",
                    "d",
                    "delete an Institution".to_string(),
                    vec!["institution"]
                ),
            ]
        );
        assert_eq!(
            keymap.palette_event(
                EDIT,
                &[lib_viper::keymap::ArgumentValue::Text(
                    "Everyday".to_string()
                )]
            ),
            Some(InstitutionsPageEvent::Edit),
            "a record Argument runs as if left out"
        );
    }
}
