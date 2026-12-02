//! The Categories page's default keys, built on `lib_viper`'s [`Keymap`]. Movement, `new`, `edit`
//! and `delete` are the flat names every module shares (`lib_viper::keymap`); the tree's own
//! commands, adding a sub-category and opening and folding a parent, are namespaced by the module.

use lib_core::CategoryId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, DEACTIVATE, DELETE, EDIT, END,
    HALF_PAGE_DOWN, HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW,
    PAGE_DOWN, PAGE_UP, REACTIVATE, RecordKind,
};

use crate::msg;

use crate::presenter::CategoriesPageEvent;

/// Add a sub-category under the selected Category.
pub const NEW_CHILD: &str = "categories.new_child";
/// Open a folded parent, or step into an open one.
pub const EXPAND: &str = "categories.expand";
/// Fold an open parent, or climb from a nested row to its parent.
pub const COLLAPSE: &str = "categories.collapse";
/// Fold the selected Category into another. Not built yet (#1583).
pub const MERGE: &str = "categories.merge";

/// The Categories page's commands, with today's keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const CATEGORIES_PAGE_BINDINGS: &[Binding<CategoriesPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", CategoriesPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", CategoriesPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", CategoriesPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", CategoriesPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        CategoriesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        CategoriesPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", CategoriesPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", CategoriesPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", CategoriesPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", CategoriesPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        CategoriesPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        CategoriesPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::listed_with_argument(
        NEW,
        "n",
        CategoriesPageEvent::New,
        |_, _| CategoriesPageEvent::New,
        "categories new",
        msg::categories_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        CategoriesPageEvent::Edit,
        edit_named,
        "categories edit",
        msg::categories_command_edit,
        CATEGORY,
    ),
    Binding::listed_with_argument(
        DELETE,
        "d",
        CategoriesPageEvent::Delete,
        delete_named,
        "categories delete",
        msg::categories_command_delete,
        CATEGORY,
    ),
    Binding::listed_with_argument(
        NEW_CHILD,
        "N",
        CategoriesPageEvent::NewChild,
        |_, _| CategoriesPageEvent::NewChild,
        "categories new-child",
        msg::categories_command_new_child,
        NAME,
    ),
    Binding::listed_with_argument(
        MERGE,
        "m",
        CategoriesPageEvent::Merge,
        |_, _| CategoriesPageEvent::Merge,
        "categories merge",
        msg::categories_command_merge,
        MERGE_ARGUMENTS,
    ),
    Binding::listed_with_argument(
        DEACTIVATE,
        "a",
        CategoriesPageEvent::Deactivate,
        |_, _| CategoriesPageEvent::Deactivate,
        "categories deactivate",
        msg::categories_command_deactivate,
        CATEGORY,
    ),
    Binding::listed_with_argument(
        REACTIVATE,
        "r",
        CategoriesPageEvent::Reactivate,
        |_, _| CategoriesPageEvent::Reactivate,
        "categories reactivate",
        msg::categories_command_reactivate,
        CATEGORY,
    ),
    Binding::hidden(EXPAND, "right", CategoriesPageEvent::Expand),
    Binding::hidden(COLLAPSE, "left", CategoriesPageEvent::Collapse),
];

/// `categories new`'s: the new Category's name. The palette can't hand it to the Add Dialog yet, so a
/// name typed runs as if left out.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::categories_argument_name_preview,
    values: &[],
    record: None,
}];

/// The Category the other actions take, by name, which the Shell resolves. Only `edit` and
/// `delete` act on it; `deactivate` and `reactivate` aren't built yet and run as if it were left
/// out.
const CATEGORY: &[Argument] = &[Argument {
    placeholder: "category",
    optional: true,
    preview: msg::categories_argument_category_preview,
    values: &[],
    record: Some(RecordKind::Category),
}];

/// `categories edit`: the Category named, its row's **edit**; none, the selected row.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> CategoriesPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => CategoriesPageEvent::EditRow(CategoryId::from(id)),
        None => CategoriesPageEvent::Edit,
    }
}

/// `categories delete`: the Category named, its row's **delete**; none, the selected row.
fn delete_named(_command: &'static str, arguments: &[ArgumentValue]) -> CategoriesPageEvent {
    match ArgumentValue::first_record(arguments) {
        Some(id) => CategoriesPageEvent::DeleteRow(CategoryId::from(id)),
        None => CategoriesPageEvent::Delete,
    }
}

/// `categories merge`'s: the Category merged away, then the one kept, both resolved by the Shell.
/// The Command itself is not built yet (#1583), so it still runs as if both were left out.
const MERGE_ARGUMENTS: &[Argument] = &[
    Argument {
        placeholder: "category",
        optional: true,
        preview: msg::categories_argument_category_preview,
        values: &[],
        record: Some(RecordKind::Category),
    },
    Argument {
        placeholder: "into",
        optional: true,
        preview: msg::categories_argument_into_preview,
        values: &[],
        record: Some(RecordKind::Category),
    },
];

/// The Categories page's keymap under `config`'s overrides.
pub fn categories_page_keymap(config: &KeyBindingConfig) -> Keymap<CategoriesPageEvent> {
    Keymap::new(CATEGORIES_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = categories_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(CategoriesPageEvent::New));
        assert_eq!(keymap.event("N"), Some(CategoriesPageEvent::NewChild));
        assert_eq!(keymap.event("e"), Some(CategoriesPageEvent::Edit));
        assert_eq!(keymap.event("d"), Some(CategoriesPageEvent::Delete));
        assert_eq!(keymap.event("right"), Some(CategoriesPageEvent::Expand));
        assert_eq!(keymap.event("left"), Some(CategoriesPageEvent::Collapse));
        assert_eq!(
            keymap.event("j"),
            Some(CategoriesPageEvent::Move(Step::Next))
        );
        assert_eq!(
            keymap.event("g g"),
            Some(CategoriesPageEvent::Move(Step::First))
        );
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap =
            categories_page_keymap(&KeyBindingConfig::overriding("categories.new_child", "s"));

        assert_eq!(keymap.event("s"), Some(CategoriesPageEvent::NewChild));
        assert_eq!(keymap.event("N"), None, "the default no longer binds");
        // `new` is the flat name every module shares, so one override moves it here too.
        let flat = categories_page_keymap(&KeyBindingConfig::overriding("new", "a"));
        assert_eq!(flat.event("a"), Some(CategoriesPageEvent::New));
        assert_eq!(flat.chord(NEW), Some("a"));
    }

    #[test]
    fn the_listed_commands_are_the_references() {
        let keymap = categories_page_keymap(&KeyBindingConfig::default());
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
                ("categories new", "n", vec!["name"]),
                ("categories edit", "e", vec!["category"]),
                ("categories delete", "d", vec!["category"]),
                ("categories new-child", "N", vec!["name"]),
                ("categories merge", "m", vec!["category", "into"]),
                ("categories deactivate", "a", vec!["category"]),
                ("categories reactivate", "r", vec!["category"]),
            ]
        );
        assert_eq!(keymap.event("m"), Some(CategoriesPageEvent::Merge));
        let food = CategoryId::seed(2);
        assert_eq!(
            keymap.palette_event(MERGE, &[ArgumentValue::Record(food.row_id())]),
            Some(CategoriesPageEvent::Merge),
            "merge isn't built, so it runs as if left out"
        );
        assert_eq!(
            keymap.palette_event(DELETE, &[ArgumentValue::Record(food.row_id())]),
            Some(CategoriesPageEvent::DeleteRow(food)),
            "delete runs on the Category named"
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(food.row_id())]),
            Some(CategoriesPageEvent::EditRow(food))
        );
        assert_eq!(
            keymap.palette_event(EDIT, &[]),
            Some(CategoriesPageEvent::Edit),
            "with none named, the selected row as the key does"
        );
    }
}
