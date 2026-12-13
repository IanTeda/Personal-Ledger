//! Quitting from the command palette (#1570): `:exit` asks the app to quit, with or without a
//! Ledger open, and is never refused; there is no `:quit`. A test platform's `quit` does nothing, so
//! each test counts the `Quit` the app's one quitting listener answers (`Harness::count_quits`).

use super::common;

use bin_desktop::shell::router::PaletteSnapshot;
use common::Harness;
use gpui::TestAppContext;

fn palette(ui: &mut Harness<'_>) -> Option<PaletteSnapshot> {
    ui.read(|shell| shell.palette_snapshot())
}

/// Runs `:exit` from a freshly opened palette, after checking it is the top match.
fn run_exit(ui: &mut Harness<'_>) {
    ui.press(": e x i t");
    assert_eq!(palette(ui).and_then(|open| open.selected), Some("exit"));
    ui.press("enter");
}

#[gpui::test]
fn exit_quits_with_a_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    run_exit(&mut ui);

    assert_eq!(quits.get(), 1, ":exit asks the app to quit");
    assert_eq!(palette(&mut ui), None);
}

#[gpui::test]
fn exit_quits_with_no_ledger_open_and_is_not_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let quits = ui.count_quits();

    run_exit(&mut ui);

    assert_eq!(quits.get(), 1, ":exit asks the app to quit");
    assert!(!ui.refused_without_ledger());
}

#[gpui::test]
fn closing_the_palette_on_exit_does_not_quit(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    ui.press(": e x i t escape");

    assert_eq!(palette(&mut ui), None);
    assert_eq!(quits.get(), 0);
}

#[gpui::test]
fn quit_is_not_a_command(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press(": q u i t");

    let open = palette(&mut ui);
    assert!(open.is_some(), "`:` opens the palette");
    assert!(
        !open.is_some_and(|open| open.matches.contains(&"quit")),
        "no `quit` row is listed"
    );
}

#[gpui::test]
fn the_windows_close_request_quits_once_with_a_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    let closed = ui.close_window();

    assert!(!closed, "the window stays until the quit runs");
    assert_eq!(
        quits.get(),
        1,
        "the close request is the same quit as :exit"
    );
}

#[gpui::test]
fn the_windows_close_request_quits_once_with_no_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let quits = ui.count_quits();

    let closed = ui.close_window();

    assert!(!closed, "the window stays until the quit runs");
    assert_eq!(quits.get(), 1);
}
