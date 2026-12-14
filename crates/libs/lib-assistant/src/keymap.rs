//! The AI assistants page's default keys (#1741), built on `lib_viper`'s [`Keymap`]. Movement and
//! `new` are the flat names every module shares; revoke, rotate token and the server switch are the
//! module's own, on `x`, `r` and `s`, Log Access on `L` (`l` steps between Settings' index and
//! page), and Change port is a Command with no key. There is no Edit: a
//! name is fixed once added (ADR-0076).

use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, Argument, ArgumentValue, Binding, END, HALF_PAGE_DOWN, HALF_PAGE_UP,
    HOME, Keymap, MOVE_DOWN, MOVE_FIRST, MOVE_LAST, MOVE_UP, NEW, PAGE_DOWN, PAGE_UP,
};

use crate::msg;
use crate::presenter::{AssistantsPageEvent, PermissionsPageEvent};

/// Revoke the selected Assistant, opening Revoke assistant on it.
pub const REVOKE: &str = "assistants.revoke";
/// Rotate the selected Assistant's token, opening Rotate token on it.
pub const ROTATE: &str = "assistants.rotate";
/// Switch the server on or off.
pub const SERVER: &str = "assistants.server";
/// Turn the selected Assistant's Log Access on or off (ADR-0079). Desktop only: the TUI captures no
/// log, so it takes neither the key nor the Command.
pub const LOG: &str = "assistants.log";
/// Change the port the server binds, opening Change port. No default key: `p` is the Desktop's
/// page picker (ADR-0068).
pub const PORT: &str = "assistants.port";

/// The page's commands, with their default keys. The arrow, Home/End and Page keys move as
/// `j`/`k`, `g g`/`G` and `ctrl+d`/`ctrl+u` do, each under its own name so an override can move it.
pub const ASSISTANTS_PAGE_BINDINGS: &[Binding<AssistantsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", AssistantsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", AssistantsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", AssistantsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", AssistantsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        AssistantsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        AssistantsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", AssistantsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", AssistantsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", AssistantsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", AssistantsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        AssistantsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        AssistantsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::listed(
        NEW,
        "n",
        AssistantsPageEvent::New,
        "assistants new",
        msg::assistant_command_new,
    ),
    Binding::listed_with_argument(
        REVOKE,
        "x",
        AssistantsPageEvent::Revoke,
        revoke_named,
        "assistants revoke",
        msg::assistant_command_revoke,
        ASSISTANT,
    ),
    Binding::listed_with_argument(
        ROTATE,
        "r",
        AssistantsPageEvent::Rotate,
        rotate_named,
        "assistants rotate",
        msg::assistant_command_rotate,
        ASSISTANT,
    ),
    Binding::listed(
        SERVER,
        "s",
        AssistantsPageEvent::ToggleServer,
        "assistants server",
        msg::assistant_command_server,
    ),
    Binding::listed_with_argument(
        LOG,
        "L",
        AssistantsPageEvent::ToggleLogAccess,
        log_named,
        "assistants log",
        msg::assistant_command_log,
        ASSISTANT,
    ),
    Binding::listed(
        PORT,
        "",
        AssistantsPageEvent::ChangePort,
        "assistants port",
        msg::assistant_command_port,
    ),
];

/// The Assistant revoke and rotate take, by name. Assistants belong to the device, not the Ledger,
/// so the palette's record lookup can't complete them: the name is free text the page resolves.
const ASSISTANT: &[Argument] = &[Argument {
    placeholder: "assistant",
    optional: true,
    preview: msg::assistant_argument_assistant_preview,
    values: &[],
    record: None,
}];

/// `assistants revoke`: the Assistant named; none, the selected row.
fn revoke_named(_command: &'static str, arguments: &[ArgumentValue]) -> AssistantsPageEvent {
    match ArgumentValue::first_text(arguments).trim() {
        "" => AssistantsPageEvent::Revoke,
        name => AssistantsPageEvent::RevokeNamed(name.to_owned()),
    }
}

/// `assistants rotate`: the Assistant named; none, the selected row.
fn rotate_named(_command: &'static str, arguments: &[ArgumentValue]) -> AssistantsPageEvent {
    match ArgumentValue::first_text(arguments).trim() {
        "" => AssistantsPageEvent::Rotate,
        name => AssistantsPageEvent::RotateNamed(name.to_owned()),
    }
}

/// `assistants log`: the Assistant named; none, the selected row.
fn log_named(_command: &'static str, arguments: &[ArgumentValue]) -> AssistantsPageEvent {
    match ArgumentValue::first_text(arguments).trim() {
        "" => AssistantsPageEvent::ToggleLogAccess,
        name => AssistantsPageEvent::ToggleLogAccessNamed(name.to_owned()),
    }
}

/// Settings › Permissions: the selected Assistant's Approve changes, Ask each time ⇄ Don't ask.
pub const PERMISSIONS_APPROVE: &str = "permissions.approve";
/// Settings › Permissions: Remove from this Ledger on the selected Assistant, or the one named.
pub const PERMISSIONS_REMOVE: &str = "permissions.remove";
/// Settings › Permissions: the keyboard between the Assistants and the selected one's domains.
pub const PERMISSIONS_FOCUS: &str = "permissions.focus";
/// Settings › Permissions: the focused domain's level one step down or up, on `h`/`l` and the
/// arrows, as General's and Display's choices step.
pub const PERMISSIONS_LEVEL_PREV: &str = "permissions.level_prev";
pub const PERMISSIONS_LEVEL_NEXT: &str = "permissions.level_next";
pub const PERMISSIONS_LEVEL_LEFT: &str = "permissions.level_left";
pub const PERMISSIONS_LEVEL_RIGHT: &str = "permissions.level_right";

/// Settings › Permissions' commands (DESKTOP-227, TUI-100): `j`/`k` the Assistant or, after `tab`,
/// the domain, `←`/`→` the level, `a` Approve changes and `x` Remove from this Ledger.
pub const PERMISSIONS_PAGE_BINDINGS: &[Binding<PermissionsPageEvent>] = &[
    Binding::hidden(MOVE_DOWN, "j", PermissionsPageEvent::Move(Step::Next)),
    Binding::hidden(MOVE_UP, "k", PermissionsPageEvent::Move(Step::Prev)),
    Binding::hidden(MOVE_FIRST, "g g", PermissionsPageEvent::Move(Step::First)),
    Binding::hidden(MOVE_LAST, "G", PermissionsPageEvent::Move(Step::Last)),
    Binding::hidden(
        HALF_PAGE_DOWN,
        "ctrl+d",
        PermissionsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        HALF_PAGE_UP,
        "ctrl+u",
        PermissionsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(ARROW_DOWN, "down", PermissionsPageEvent::Move(Step::Next)),
    Binding::hidden(ARROW_UP, "up", PermissionsPageEvent::Move(Step::Prev)),
    Binding::hidden(HOME, "home", PermissionsPageEvent::Move(Step::First)),
    Binding::hidden(END, "end", PermissionsPageEvent::Move(Step::Last)),
    Binding::hidden(
        PAGE_DOWN,
        "pagedown",
        PermissionsPageEvent::Move(Step::HalfPageDown),
    ),
    Binding::hidden(
        PAGE_UP,
        "pageup",
        PermissionsPageEvent::Move(Step::HalfPageUp),
    ),
    Binding::hidden(PERMISSIONS_FOCUS, "tab", PermissionsPageEvent::ToggleFocus),
    Binding::hidden(
        PERMISSIONS_LEVEL_PREV,
        "h",
        PermissionsPageEvent::Level(Step::Prev),
    ),
    Binding::hidden(
        PERMISSIONS_LEVEL_NEXT,
        "l",
        PermissionsPageEvent::Level(Step::Next),
    ),
    Binding::hidden(
        PERMISSIONS_LEVEL_LEFT,
        "left",
        PermissionsPageEvent::Level(Step::Prev),
    ),
    Binding::hidden(
        PERMISSIONS_LEVEL_RIGHT,
        "right",
        PermissionsPageEvent::Level(Step::Next),
    ),
    Binding::listed(
        PERMISSIONS_APPROVE,
        "a",
        PermissionsPageEvent::ToggleApprove,
        "permissions approve",
        msg::assistant_permissions_command_approve,
    ),
    Binding::listed_with_argument(
        PERMISSIONS_REMOVE,
        "x",
        PermissionsPageEvent::Remove,
        remove_named,
        "permissions remove",
        msg::assistant_permissions_command_remove,
        ASSISTANT,
    ),
];

/// `permissions remove`: the Assistant named; none, the selected row.
fn remove_named(_command: &'static str, arguments: &[ArgumentValue]) -> PermissionsPageEvent {
    match ArgumentValue::first_text(arguments).trim() {
        "" => PermissionsPageEvent::Remove,
        name => PermissionsPageEvent::RemoveNamed(name.to_owned()),
    }
}

/// Settings › Permissions' keymap under `config`'s overrides.
pub fn permissions_page_keymap(config: &KeyBindingConfig) -> Keymap<PermissionsPageEvent> {
    Keymap::new(PERMISSIONS_PAGE_BINDINGS, config)
}

/// The page's keymap under `config`'s overrides.
pub fn assistants_page_keymap(config: &KeyBindingConfig) -> Keymap<AssistantsPageEvent> {
    Keymap::new(ASSISTANTS_PAGE_BINDINGS, config)
}

#[cfg(test)]
mod tests {
    use lib_viper::keymap::Palette;

    use super::*;

    #[test]
    fn the_listed_commands_are_the_decided_ones_on_n_x_r_s_l_and_port_on_no_key() {
        let keymap = assistants_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                Palette::Listed {
                    name, arguments, ..
                } => Some((
                    name,
                    bound.chord,
                    arguments.iter().map(|a| a.placeholder).collect::<Vec<_>>(),
                )),
                Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("assistants new", "n", vec![]),
                ("assistants revoke", "x", vec!["assistant"]),
                ("assistants rotate", "r", vec!["assistant"]),
                ("assistants server", "s", vec![]),
                ("assistants log", "L", vec!["assistant"]),
                ("assistants port", "", vec![]),
            ]
        );
        assert_eq!(keymap.event("s"), Some(AssistantsPageEvent::ToggleServer));
        assert_eq!(
            keymap.palette_event(PORT, &[]),
            Some(AssistantsPageEvent::ChangePort)
        );
        assert_eq!(
            keymap.event("j"),
            Some(AssistantsPageEvent::Move(Step::Next))
        );
    }

    #[test]
    fn a_named_assistant_reaches_its_event_and_none_the_selected_rows() {
        let keymap = assistants_page_keymap(&KeyBindingConfig::default());
        let named = [ArgumentValue::Text("Claude Code".into())];

        assert_eq!(keymap.event("e"), None, "there is no Edit assistant");
        assert_eq!(
            keymap.palette_event(REVOKE, &named),
            Some(AssistantsPageEvent::RevokeNamed("Claude Code".into()))
        );
        assert_eq!(
            keymap.palette_event(ROTATE, &named),
            Some(AssistantsPageEvent::RotateNamed("Claude Code".into()))
        );
        assert_eq!(
            keymap.palette_event(ROTATE, &[]),
            Some(AssistantsPageEvent::Rotate)
        );
        assert_eq!(keymap.event("r"), Some(AssistantsPageEvent::Rotate));
        assert_eq!(
            keymap.event("L"),
            Some(AssistantsPageEvent::ToggleLogAccess)
        );
        assert_eq!(
            keymap.palette_event(LOG, &named),
            Some(AssistantsPageEvent::ToggleLogAccessNamed(
                "Claude Code".into()
            ))
        );
        assert_eq!(
            keymap.palette_event(REVOKE, &[]),
            Some(AssistantsPageEvent::Revoke)
        );
    }

    #[test]
    fn permissions_lists_approve_on_a_and_remove_on_x_with_the_assistant_named() {
        let keymap = permissions_page_keymap(&KeyBindingConfig::default());
        let listed: Vec<_> = keymap
            .bindings()
            .filter_map(|bound| match bound.palette {
                Palette::Listed { name, .. } => Some((name, bound.chord)),
                Palette::Hidden => None,
            })
            .collect();
        assert_eq!(
            listed,
            [("permissions approve", "a"), ("permissions remove", "x")]
        );
        assert_eq!(keymap.event("tab"), Some(PermissionsPageEvent::ToggleFocus));
        assert_eq!(
            keymap.event("right"),
            Some(PermissionsPageEvent::Level(Step::Next))
        );
        assert_eq!(
            keymap.palette_event(
                PERMISSIONS_REMOVE,
                &[ArgumentValue::Text("Claude Code".into())]
            ),
            Some(PermissionsPageEvent::RemoveNamed("Claude Code".into()))
        );
        assert_eq!(
            keymap.palette_event(PERMISSIONS_REMOVE, &[]),
            Some(PermissionsPageEvent::Remove)
        );
    }

    #[test]
    fn an_override_moves_the_server_switch() {
        let keymap = assistants_page_keymap(&KeyBindingConfig::overriding(SERVER, "S"));

        assert_eq!(keymap.event("S"), Some(AssistantsPageEvent::ToggleServer));
        assert_eq!(keymap.event("s"), None);
    }
}
