//! The "not yet built" Dialog a Command the Desktop hasn't built opens over a built View, by its
//! key and by Enter on its palette row (ADR-0065's 2026-12-02 amendment). Each test marks `units
//! set-base` not yet built, the one test-only binding; the real unbuilt ones (`sync-server edit`,
//! `backups edit-git`) are covered with their pages. Assertions read the Dialog and `NavState` back from `Root`, never pixels.

use super::common;

use bin_desktop::navigation::mark_not_yet_built;
use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;
use lib_settings::SettingsPage;
use lib_shell::ActiveView;

/// A Harness with `units set-base` listed not yet built.
fn with_set_base_unbuilt(app: &mut TestAppContext) -> Harness<'_> {
    mark_not_yet_built(
        ActiveView::Settings(SettingsPage::Units),
        lib_units::keymap::SET_BASE,
    );
    Harness::new(app)
}

/// Takes `ui` to the Units page, with keyboard focus on it.
fn to_units(ui: &mut Harness<'_>) {
    ui.press("g s");
    ui.press("j j j j j");
    assert_eq!(ui.settings_frame().page, "Units");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn its_key_opens_the_dialog_titled_with_its_command_and_esc_closes_it(app: &mut TestAppContext) {
    let mut ui = with_set_base_unbuilt(app);
    to_units(&mut ui);
    let base = ui.base_unit_code();

    ui.press("B");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(ui.dialog_value("title").as_deref(), Some("units set-base"));
    assert_eq!(
        ui.dialog_value("body").as_deref(),
        Some("This part of the ledger is not built yet.")
    );
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Dialog);
    assert_eq!(ui.noun(), Noun::Settings, "over the View you're on");

    ui.press("escape");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    assert_eq!(ui.base_unit_code(), base, "the event was never sent");
}

#[gpui::test]
fn enter_on_its_palette_row_opens_the_dialog_over_the_view_and_enter_closes_it(
    app: &mut TestAppContext,
) {
    let mut ui = with_set_base_unbuilt(app);
    assert_eq!(ui.noun(), Noun::Dashboard);
    ui.press(":");
    ui.press("u n i t s space s e t - b a s e");
    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("units set-base"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );

    ui.press("enter");

    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(ui.dialog_value("title").as_deref(), Some("units set-base"));
    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "it doesn't go to the Units page"
    );

    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}
