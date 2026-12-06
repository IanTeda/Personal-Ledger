//! The `?` Help Dialog driven by keys: `?` opens it over the View and `Esc` closes it. State is
//! read back from `Root`.

use super::common;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

#[gpui::test]
fn help_opens_with_question_mark_and_escape_closes_it(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("?");
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    assert!(ui.read(|s| s.help_open()));
    assert_eq!(ui.help_group(), None, "the Dashboard adds no page group");
    ui.press("escape");
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert_eq!(ui.noun(), Noun::Dashboard);
}

#[gpui::test]
fn help_lists_the_text_box_keys(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("?");
    assert_eq!(
        ui.dialog_value("text_keys").as_deref(),
        Some(
            "Paste ctrl+v | Copy ctrl+c | Cut ctrl+x | Select all ctrl+a | Move the caret \
             left/right | Select shift+left/right | Start / end home/end | Delete forward delete \
             | Move a line (import paths) up/down | Select by line (import paths) shift+up/down \
             | Start / end of the text (import paths) ctrl+home/end | Move by word ctrl+left/right | Delete a word ctrl+backspace/delete"
        )
    );
}
