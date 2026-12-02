//! The Inventory page's default keys, built on `lib_viper`'s [`Keymap`]. Movement, `new` and `edit`
//! are the flat names every module shares (`lib_viper::keymap`). Remove is the module's own: the
//! flat `delete` defaults to `d` in `[keybindings]`, and the page has always removed on `x`. So are
//! the tree's own commands, adding and reordering an Area and opening and folding a Location.

use lib_core::LocationId;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, EDIT, END, HALF_PAGE_DOWN,
    HALF_PAGE_UP, HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
    RecordKind,
};

use crate::msg;

use crate::InventoryRow;
use crate::presenter::InventoryPageEvent;

/// Remove the selected Location or Area, opening the Remove Dialog on it.
pub const REMOVE: &str = "inventory.remove";
/// Add an Area to the selected Location (or the selected Area's), opening the Location.
pub const ADD_AREA: &str = "inventory.add_area";
/// Edit the selected Area, on the same `e` as editing a Location: the row says which.
pub const EDIT_AREA: &str = "inventory.edit_area";
/// Remove the selected Area, on the same `x` as removing a Location.
pub const REMOVE_AREA: &str = "inventory.remove_area";
/// Move the selected Area a place down its Location's tabs; inert on a Location.
pub const MOVE_AREA_DOWN: &str = "inventory.move_area_down";
/// Move the selected Area a place up its Location's tabs; inert on a Location.
pub const MOVE_AREA_UP: &str = "inventory.move_area_up";
/// Open a closed Location, or step into an open one's first Area.
pub const EXPAND: &str = "inventory.expand";
/// Close an open Location, or climb from an Area to its Location.
pub const COLLAPSE: &str = "inventory.collapse";

/// The Inventory page's commands, with today's keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const INVENTORY_PAGE_BINDINGS: &[Binding<InventoryPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", InventoryPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", InventoryPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", InventoryPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", InventoryPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        InventoryPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        InventoryPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", InventoryPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", InventoryPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", InventoryPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", InventoryPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        InventoryPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        InventoryPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::listed_with_argument(
        NEW,
        "n",
        InventoryPageEvent::New,
        |_, _| InventoryPageEvent::New,
        "locations new",
        msg::inventory_command_new,
        NAME,
    ),
    Binding::listed_with_argument(
        EDIT,
        "e",
        InventoryPageEvent::Edit,
        edit_named,
        "locations edit",
        msg::inventory_command_edit,
        LOCATION,
    ),
    Binding::listed_with_argument(
        REMOVE,
        "x",
        InventoryPageEvent::Remove(None),
        remove_named,
        "locations remove",
        msg::inventory_command_remove,
        LOCATION,
    ),
    Binding::listed_with_argument(
        ADD_AREA,
        "a",
        InventoryPageEvent::AddArea(None),
        add_area_named,
        "areas new",
        msg::inventory_command_add_area,
        LOCATION,
    ),
    // `e` and `x` stay one key each, acting on the selected row, whether it is a Location or an
    // Area, so the Area Commands share their chords and events.
    Binding::listed(
        EDIT_AREA,
        "e",
        InventoryPageEvent::Edit,
        "areas edit",
        msg::inventory_command_edit_area,
    ),
    Binding::listed(
        REMOVE_AREA,
        "x",
        InventoryPageEvent::Remove(None),
        "areas remove",
        msg::inventory_command_remove_area,
    ),
    Binding::hidden(MOVE_AREA_DOWN, "J", InventoryPageEvent::MoveArea(1)),
    Binding::hidden(MOVE_AREA_UP, "K", InventoryPageEvent::MoveArea(-1)),
    Binding::hidden(EXPAND, "right", InventoryPageEvent::Expand),
    Binding::hidden(COLLAPSE, "left", InventoryPageEvent::Collapse),
];

/// `locations new`'s: the new Location's name. The palette can't hand it to the Add Dialog yet, so a
/// name typed runs as if left out.
const NAME: &[Argument] = &[Argument {
    placeholder: "name",
    optional: true,
    preview: msg::inventory_argument_name_preview,
    values: &[],
    record: None,
}];

/// The Location the Commands that take one name, which the Shell resolves.
const LOCATION: &[Argument] = &[Argument {
    placeholder: "location",
    optional: true,
    preview: msg::inventory_argument_location_preview,
    values: &[],
    record: Some(RecordKind::Location),
}];

/// `locations edit`: the Location named, its row's **edit**; none, the selected row.
fn edit_named(_command: &'static str, arguments: &[ArgumentValue]) -> InventoryPageEvent {
    match named(arguments) {
        Some(id) => InventoryPageEvent::EditRow(InventoryRow::Location(id)),
        None => InventoryPageEvent::Edit,
    }
}

/// `locations remove`: the Location named, `None` for the selected row as the key does.
fn remove_named(_command: &'static str, arguments: &[ArgumentValue]) -> InventoryPageEvent {
    InventoryPageEvent::Remove(named(arguments))
}

/// `areas new`: the Location the Area goes in, `None` for the selected row's.
fn add_area_named(_command: &'static str, arguments: &[ArgumentValue]) -> InventoryPageEvent {
    InventoryPageEvent::AddArea(named(arguments))
}

fn named(arguments: &[ArgumentValue]) -> Option<LocationId> {
    ArgumentValue::first_record(arguments).map(LocationId::from)
}

/// The Inventory page's keymap under `config`'s overrides.
pub fn inventory_page_keymap(config: &KeyBindingConfig) -> Keymap<InventoryPageEvent> {
    Keymap::new(INVENTORY_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_chord_reaches_its_event() {
        let keymap = inventory_page_keymap(&KeyBindingConfig::default());

        assert_eq!(keymap.event("n"), Some(InventoryPageEvent::New));
        assert_eq!(keymap.event("e"), Some(InventoryPageEvent::Edit));
        assert_eq!(keymap.event("x"), Some(InventoryPageEvent::Remove(None)));
        assert_eq!(keymap.event("a"), Some(InventoryPageEvent::AddArea(None)));
        assert_eq!(keymap.event("J"), Some(InventoryPageEvent::MoveArea(1)));
        assert_eq!(keymap.event("K"), Some(InventoryPageEvent::MoveArea(-1)));
        assert_eq!(keymap.event("right"), Some(InventoryPageEvent::Expand));
        assert_eq!(keymap.event("left"), Some(InventoryPageEvent::Collapse));
        assert_eq!(
            keymap.event("j"),
            Some(InventoryPageEvent::Move(Step::Next))
        );
        assert_eq!(
            keymap.event("g g"),
            Some(InventoryPageEvent::Move(Step::First))
        );
    }

    #[test]
    fn a_keybindings_override_moves_the_event_to_the_new_chord() {
        let keymap =
            inventory_page_keymap(&KeyBindingConfig::overriding("inventory.add_area", "s"));

        assert_eq!(keymap.event("s"), Some(InventoryPageEvent::AddArea(None)));
        assert_eq!(keymap.event("a"), None, "the default no longer binds");
        // `new` is the flat name every module shares, so one override moves it here too.
        let flat = inventory_page_keymap(&KeyBindingConfig::overriding("new", "c"));
        assert_eq!(flat.event("c"), Some(InventoryPageEvent::New));
        assert_eq!(flat.chord(NEW), Some("c"));
    }

    #[test]
    fn the_listed_commands_are_the_references() {
        let keymap = inventory_page_keymap(&KeyBindingConfig::default());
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
                ("locations new", "n", vec!["name"]),
                ("locations edit", "e", vec!["location"]),
                ("locations remove", "x", vec!["location"]),
                ("areas new", "a", vec!["location"]),
                ("areas edit", "e", vec![]),
                ("areas remove", "x", vec![]),
            ]
        );
        let elm = LocationId::seed(1);
        assert_eq!(
            keymap.palette_event(EDIT, &[ArgumentValue::Record(elm.row_id())]),
            Some(InventoryPageEvent::EditRow(InventoryRow::Location(elm))),
            "edit runs on the Location named"
        );
        assert_eq!(
            keymap.palette_event(REMOVE, &[ArgumentValue::Record(elm.row_id())]),
            Some(InventoryPageEvent::Remove(Some(elm)))
        );
        assert_eq!(
            keymap.palette_event(ADD_AREA, &[ArgumentValue::Record(elm.row_id())]),
            Some(InventoryPageEvent::AddArea(Some(elm)))
        );
        assert_eq!(
            keymap.palette_event(ADD_AREA, &[]),
            Some(InventoryPageEvent::AddArea(None))
        );
        assert_eq!(
            keymap.event_for(EDIT_AREA),
            Some(InventoryPageEvent::Edit),
            "an Area Command runs by the selected row"
        );
    }
}
