//! Keyboard tests for quitting from the command popup (#1570): `:quit` and its alias `:exit` stop
//! the Shell with or without a Ledger open, as `q` does. What the Shell remembers as it quits is
//! the unit tests' (`quitting_remembers_*` in `shell.rs`), since `Shell::quit` is `run`'s own.

mod common;

use common::{cold_shell, run_command, shell};

#[test]
fn quit_and_exit_stop_the_shell_with_a_ledger_open() {
    for command in ["quit", "exit"] {
        let mut shell = shell();

        run_command(&mut shell, command);

        assert!(shell.should_quit(), ":{command} stops the Shell");
    }
}

#[test]
fn quit_and_exit_stop_the_shell_with_no_ledger_open() {
    for command in ["quit", "exit"] {
        let mut shell = cold_shell(None);

        run_command(&mut shell, command);

        assert!(shell.should_quit(), ":{command} stops the Shell");
    }
}
