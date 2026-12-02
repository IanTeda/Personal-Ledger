//! The "not yet built" Dialog closed by its Close button, opened from a palette opened by a click
//! on the status line's `:` hint. `units set-base` is marked not yet built, the one test-only
//! binding, since no Command in a built View is unbuilt yet.

use super::common;

use bin_desktop::navigation::mark_not_yet_built;
use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;
use lib_settings::SettingsPage;
use lib_shell::ActiveView;

#[gpui::test]
fn the_close_button_closes_the_dialog(app: &mut TestAppContext) {
    mark_not_yet_built(
        ActiveView::Settings(SettingsPage::Units),
        lib_units::keymap::SET_BASE,
    );
    let mut ui = Harness::new(app);
    ui.click("hint-command");
    ui.press("u n i t s space s e t - b a s e enter");
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));

    ui.click("not-yet-built-close");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}
