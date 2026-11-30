//! The Quit domain — a single command, exiting the app (`docs/ux/tui-mockups/01-shell/README.md`'s global `Q`).

use crossterm::event::KeyCode;

use super::{Chord, Command, CommandId};

pub const COMMANDS: &[Command] = &[
    Command {
        id: CommandId::Quit,
        name: "quit",
        chord: Chord(&[KeyCode::Char('Q')]),
        description: crate::msg::tui_command_quit_description,
        args: &[],
    },
    // `exit` is an alias of `quit`: same effect and description, no chord of its own.
    Command {
        id: CommandId::QuitAlias,
        name: "exit",
        chord: Chord::NONE,
        description: crate::msg::tui_command_quit_description,
        args: &[],
    },
];
