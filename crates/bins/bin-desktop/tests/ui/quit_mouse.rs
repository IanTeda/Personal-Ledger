//! Quitting with the mouse: the TopBar's close button asks the app to quit, through the same `Quit`
//! as `:exit` (`quit_keyboard.rs`), with or without a Ledger open. Palette rows have no click
//! handler (`palette_mouse.rs`), so the command itself is keyboard-only.

use super::common;

use common::Harness;
use gpui::TestAppContext;

#[gpui::test]
fn the_close_button_quits_with_a_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    ui.click("topbar-window-close");

    assert_eq!(quits.get(), 1);
}

#[gpui::test]
fn the_close_button_quits_with_no_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let quits = ui.count_quits();

    ui.click("topbar-window-close");

    assert_eq!(quits.get(), 1);
}

/// A desktop's own close button, outside the window's drawing, reaches the Desktop as the window
/// manager's close request: the same one `Quit`, the window kept for the quit save (#1928).
#[gpui::test]
fn the_desktops_close_button_quits_once(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let quits = ui.count_quits();

    assert!(!ui.close_window());

    assert_eq!(quits.get(), 1);
}
