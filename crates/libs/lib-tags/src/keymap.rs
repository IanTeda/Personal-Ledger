//! The Tags page's default keys, built on `lib_viper`'s [`Keymap`]. Movement, `new` and `edit` are
//! the flat names every module shares (`lib_viper::keymap`). Remove and merge are the module's own:
//! the flat `delete` defaults to `d` in `[keybindings]`, and the page has always removed on `x`.

use lib_core::TagId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, DEACTIVATE, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    REACTIVATE, RecordKind, SELECT,
};

use crate::msg;

use crate::presenter::TagsPageEvent;

/// Remove the selected Tag, opening the Remove Dialog on it.
pub const REMOVE: &str = "tags.remove";
/// Merge the selected Tag into another, opening the Merge Dialog on it.
pub const MERGE: &str = "tags.merge";

/// The Tags page's commands, with today's keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const TAGS_PAGE_BINDINGS: &[Binding<TagsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", TagsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", TagsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", TagsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", TagsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        TagsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        TagsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", TagsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", TagsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", TagsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", TagsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        TagsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(PAGE_UP, "pageup", TagsPageEvent::Move(Step::HalfPageUp)),
    Binding::hidden(SELECT, "enter", TagsPageEvent::OpenTransactions),
    Binding::listed_with_argument(
        NEW,
        "n",
        TagsPageEvent::New,
        |_, _| TagsPageEvent::New,
        "tags new",
        msg::tags_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        TagsPageEvent::Edit,
        edit_named,
        "tags edit",
        msg::tags_command_edit,
        TAG,
    ),
    Binding::listed_with_argument(
        REMOVE,
        "x",
        TagsPageEvent::Remove,
        remove_named,
        "tags remove",
        msg::tags_command_remove,
        TAG,
    ),
    Binding::listed_with_argument(
        MERGE,
        "m",
        TagsPageEvent::Merge(None, None),
        merge_named,
        "tags merge",
        msg::tags_command_merge,
        MERGE_ARGUMENTS,
    ),
    Binding::listed_with_argument(
        DEACTIVATE,
        "a",
        TagsPageEvent::Deactivate,
        |_, _| TagsPageEvent::Deactivate,
        "tags deactivate",
        msg::tags_command_deactivate,
        TAG,
    ),
    Binding::listed_with_argument(
        REACTIVATE,
        "r",
        TagsPageEvent::Reactivate,
        |_, _| TagsPageEvent::Reactivate,
        "tags reactivate",
        msg::tags_command_reactivate,
        TAG,
    ),
];

/// `tags new`'s: the new Tag's name. The palette can't hand it to the Add Dialog yet, so a
/// name typed runs as if left out.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::tags_argument_name_preview,
    values: &[],
    record: None,
}];

/// The Tag the other actions take, by name, which the Shell resolves. `tags deactivate` and
/// `reactivate` aren't built yet, so they run as if the Tag were left out.
const TAG: &[Argument] = &[Argument {
    placeholder: "tag",
    optional: true,
    preview: msg::tags_argument_tag_preview,
    values: &[],
    record: Some(RecordKind::Tag),
}];

/// `tags merge`'s: the Tag merged away, then the one kept, both resolved by the Shell.
const MERGE_ARGUMENTS: &[Argument] = &[
    Argument {
        placeholder: "tag",
        optional: true,
        preview: msg::tags_argument_tag_preview,
        values: &[],
        record: Some(RecordKind::Tag),
    },
    Argument {
        placeholder: "into",
        optional: true,
        preview: msg::tags_argument_into_preview,
        values: &[],
        record: Some(RecordKind::Tag),
    },
];

/// `tags edit`: the Tag named, its row's **edit**; none, the selected row.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> TagsPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => TagsPageEvent::EditRow(TagId::from(id)),
        None => TagsPageEvent::Edit,
    }
}

/// `tags remove`: the Tag named, its row's **remove**; none, the selected row.
fn remove_named(_command: &'static str, arguments: &[ArgumentValue]) -> TagsPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => TagsPageEvent::RemoveRow(TagId::from(id)),
        None => TagsPageEvent::Remove,
    }
}

/// `tags merge`: the Tag merged away and the one it goes into, either `None` when left out. Only
/// the first Argument can be left out with the second given, so a second alone is `into`'s.
fn merge_named(_command: &'static str, arguments: &[ArgumentValue]) -> TagsPageEvent {
    let tag = |at: usize| match arguments.get(at) {
        Some(ArgumentValue::Record(id)) => Some(TagId::from(*id)),
        _ => None,
    };
    TagsPageEvent::Merge(tag(0), tag(1))
}

/// The Tags page's keymap under `config`'s overrides.
pub fn tags_page_keymap(config: &KeyBindingConfig) -> Keymap<TagsPageEvent> {
    Keymap::new(TAGS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = tags_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(TagsPageEvent::New));
        assert_eq!(keymap.event("e"), Some(TagsPageEvent::Edit));
        assert_eq!(keymap.event("x"), Some(TagsPageEvent::Remove));
        assert_eq!(keymap.event("m"), Some(TagsPageEvent::Merge(None, None)));
        assert_eq!(keymap.event("j"), Some(TagsPageEvent::Move(Step::Next)));
        assert_eq!(keymap.event("g g"), Some(TagsPageEvent::Move(Step::First)));
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap = tags_page_keymap(&KeyBindingConfig::overriding("tags.merge", "u"));

        assert_eq!(keymap.event("u"), Some(TagsPageEvent::Merge(None, None)));
        assert_eq!(keymap.event("m"), None, "the default no longer binds");
        // `new` is the flat name every module shares, so one override moves it here too.
        let flat = tags_page_keymap(&KeyBindingConfig::overriding("new", "a"));
        assert_eq!(flat.event("a"), Some(TagsPageEvent::New));
        assert_eq!(flat.chord(NEW), Some("a"));
    }

    #[test]
    fn the_listed_commands_are_the_references() {
        let keymap = tags_page_keymap(&KeyBindingConfig::default());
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
                ("tags new", "n", vec!["name"]),
                ("tags edit", "e", vec!["tag"]),
                ("tags remove", "x", vec!["tag"]),
                ("tags merge", "m", vec!["tag", "into"]),
                ("tags deactivate", "a", vec!["tag"]),
                ("tags reactivate", "r", vec!["tag"]),
            ]
        );
        assert_eq!(keymap.event("enter"), Some(TagsPageEvent::OpenTransactions));
        let (work_trip, travel) = (TagId::seed(3), TagId::seed(4));
        assert_eq!(
            keymap.palette_event(
                MERGE,
                &[
                    ArgumentValue::Record(work_trip.row_id()),
                    ArgumentValue::Record(travel.row_id())
                ]
            ),
            Some(TagsPageEvent::Merge(Some(work_trip), Some(travel))),
            "merge runs on both Tags named"
        );
        assert_eq!(
            keymap.palette_event(MERGE, &[ArgumentValue::Record(work_trip.row_id())]),
            Some(TagsPageEvent::Merge(Some(work_trip), None))
        );
        assert_eq!(
            keymap.palette_event(MERGE, &[]),
            Some(TagsPageEvent::Merge(None, None))
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(work_trip.row_id())]),
            Some(TagsPageEvent::EditRow(work_trip))
        );
        assert_eq!(
            keymap.palette_event(REMOVE, &[ArgumentValue::Record(work_trip.row_id())]),
            Some(TagsPageEvent::RemoveRow(work_trip))
        );
    }
}
