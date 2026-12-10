//! The "not yet built" Dialog a Command the Desktop hasn't built opens over a built View, by its
//! key and by Enter on its palette row (ADR-0065's 2026-12-02 amendment). Each test drives
//! `categories merge`, which the Desktop lists not yet built (its event has no run yet). Assertions
//! read the Dialog and `NavState` back from `Root`, never pixels.

use super::common;

use bin_desktop::navigation::nav::{InputMode, Noun};
use bin_desktop::shell::router::SettingsCategoriesSnapshot;
use common::Harness;
use gpui::TestAppContext;

/// Settings on the Categories page with focus stepped into it.
fn in_categories(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.press("j j j j j j j j j j");
    assert_eq!(ui.settings_frame().page, "Categories");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui
}

#[gpui::test]
fn its_key_opens_the_dialog_titled_with_its_command_and_esc_closes_it(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let selected = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_category;

    ui.press("m");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("categories merge")
    );
    assert_eq!(
        ui.dialog_value("body").as_deref(),
        Some("This part of the ledger is not built yet.")
    );
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Dialog);
    assert_eq!(ui.noun(), Noun::Settings, "over the View you're on");

    ui.press("escape");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category,
        selected,
        "the event was never sent"
    );
}

#[gpui::test]
fn enter_on_its_palette_row_opens_the_dialog_over_the_view_and_enter_closes_it(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    assert_eq!(ui.noun(), Noun::Dashboard);
    ui.press(":");
    ui.press("c a t e g o r i e s space m e r g e");
    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("categories merge"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );

    ui.press("enter");

    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("categories merge")
    );
    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "it doesn't go to the Categories page"
    );

    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}
