//! Quitting from the command palette (#1570): `:quit` and its alias `:exit` ask the app to quit,
//! with or without a Ledger open, and are never refused. A test platform's `quit` does nothing, so
//! each test counts the `Quit` the app's one quitting listener answers (`Harness::count_quits`).

use super::common;

use bin_desktop::shell::router::PaletteSnapshot;
use common::Harness;
use gpui::TestAppContext;

fn palette(ui: &mut Harness<'_>) -> Option<PaletteSnapshot> {
    ui.read(|shell| shell.palette_snapshot())
}

/// Runs `command` from a freshly opened palette, after checking it is the top match.
fn run(ui: &mut Harness<'_>, command: &str) {
    ui.press(":");
    for ch in command.chars() {
        ui.press(&ch.to_string());
    }
    assert_eq!(
        palette(ui).and_then(|open| open.selected),
        Some(command),
        "{command} is the top match"
    );
    ui.press("enter");
}

#[gpui::test]
fn quit_and_exit_quit_with_a_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    run(&mut ui, "quit");
    assert_eq!(quits.get(), 1, ":quit asks the app to quit");
    assert_eq!(palette(&mut ui), None);

    run(&mut ui, "exit");
    assert_eq!(quits.get(), 2, ":exit asks the app to quit");
    assert_eq!(palette(&mut ui), None);
}

#[gpui::test]
fn quit_and_exit_quit_with_no_ledger_open_and_are_not_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let quits = ui.count_quits();

    run(&mut ui, "quit");
    assert_eq!(quits.get(), 1, ":quit asks the app to quit");
    assert!(!ui.refused_without_ledger());

    run(&mut ui, "exit");
    assert_eq!(quits.get(), 2, ":exit asks the app to quit");
    assert!(!ui.refused_without_ledger());
}

#[gpui::test]
fn closing_the_palette_on_quit_does_not_quit(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    ui.press(": q u i t escape");

    assert_eq!(palette(&mut ui), None);
    assert_eq!(quits.get(), 0);
}
