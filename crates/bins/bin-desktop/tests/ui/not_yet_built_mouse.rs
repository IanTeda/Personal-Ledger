//! The "not yet built" Dialog closed by its Close button, opened from a palette opened by a click
//! on the status line's `:` hint. The palette runs `categories merge`, which the Desktop lists not
//! yet built.

use super::common;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

#[gpui::test]
fn the_close_button_closes_the_dialog(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");
    ui.press("c a t e g o r i e s space m e r g e enter");
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));

    ui.click("not-yet-built-close");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}
