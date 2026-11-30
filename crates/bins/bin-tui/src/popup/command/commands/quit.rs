//! The Quit domain — a single command, `exit`, quitting the app (`docs/ux/tui-mockups/01-shell/README.md`'s global `Q`).

use crossterm::event::KeyCode;

use super::{Chord, Command, CommandId};

pub const COMMANDS: &[Command] = &[Command {
    id: CommandId::Quit,
    name: "exit",
    chord: Chord(&[KeyCode::Char('Q')]),
    description: crate::msg::tui_command_quit_description,
    args: &[],
}];
