//! Keyboard tests for quitting from the command popup (#1570): `:exit` stops the Shell with or
//! without a Ledger open, as `q` does. A hang-up (`SIGHUP` or `SIGTERM`, #1928) quits the same way:
//! the signal listener's event is sent through the Shell's action channel here, not a real signal,
//! then the quit `run` calls runs, flushing the Open Ledger and saving the state file.

mod common;

use common::{
    cold_shell, new_file, remembered, restarted, run_command, screen, shell, state_file, type_text,
};

#[test]
fn exit_stops_the_shell_with_a_ledger_open() {
    let mut shell = shell();

    run_command(&mut shell, "exit");

    assert!(shell.should_quit());
}

#[test]
fn exit_stops_the_shell_with_no_ledger_open() {
    let mut shell = cold_shell(None);

    run_command(&mut shell, "exit");

    assert!(shell.should_quit());
}

#[test]
fn a_hang_up_stops_the_shell_with_a_ledger_open() {
    let mut shell = shell();

    shell.hang_up();
    shell.handle_pending_actions();

    assert!(shell.should_quit());
}

#[test]
fn a_hang_up_stops_the_shell_with_no_ledger_open() {
    let mut shell = cold_shell(None);

    shell.hang_up();
    shell.handle_pending_actions();

    assert!(shell.should_quit());
}

#[test]
fn a_hang_up_keeps_the_last_write_and_reopens_the_ledger() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    let state = state_file(directory.path());
    let mut shell = restarted(&state);
    new_file(&mut shell, &path);
    run_command(&mut shell, "settings units");
    common::press(&mut shell, "n");
    type_text(&mut shell, "XAU");
    common::press(&mut shell, "Tab Tab");
    type_text(&mut shell, "Gold");
    common::press(&mut shell, "Enter");

    shell.hang_up();
    shell.handle_pending_actions();
    assert_eq!(
        bin_tui::state::load_from(&state).last_view,
        None,
        "only the quit saves the View"
    );
    shell.quit();

    assert_eq!(remembered(&state), Some(path.clone()));
    assert_eq!(
        bin_tui::state::load_from(&state).last_view.as_deref(),
        Some("settings"),
        "the quit saved the View showing at the hang-up, Settings › Units"
    );
    let mut shell = restarted(&state);
    let frame = screen(&mut shell);
    assert!(frame.contains("Opened ledger household.pldb"), "{frame}");
    run_command(&mut shell, "settings units");
    let frame = screen(&mut shell);
    assert!(
        frame.contains("XAU"),
        "the Unit added before the hang-up:\n{frame}"
    );
}
