//! The Settings Backups page driven by keys: paging to it and the focus behaviour. State is
//! read back from `Root`.

use super::common;

use bin_desktop::shell::router::SettingsBackupsSnapshot;
use common::Harness;
use gpui::TestAppContext;

fn on_page(app: &mut TestAppContext) -> Harness<'_> {
    to_page(Harness::new(app))
}

fn to_page(mut ui: Harness<'_>) -> Harness<'_> {
    ui.press("g s");
    ui.press(&["j"; 16].join(" "));
    assert_eq!(ui.settings_frame().page, "Backups");
    ui
}

#[gpui::test]
fn backups_is_the_last_page_after_sync_server(app: &mut TestAppContext) {
    let mut ui = on_page(app);

    ui.press("k");
    assert_eq!(ui.settings_frame().page, "SyncServer");
    ui.press("j j");
    assert_eq!(ui.settings_frame().page, "Backups");
}

#[gpui::test]
fn backups_takes_focus_with_l_and_escape_returns(app: &mut TestAppContext) {
    let mut ui = on_page(app);

    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui.press("escape");
    assert!(!ui.settings_frame().page_focused);
}

#[gpui::test]
fn keys_alone_do_not_trigger_the_buttons(app: &mut TestAppContext) {
    let mut ui = on_page(app);
    ui.press("l");

    ui.press("j k enter");
    assert_eq!(ui.settings_frame().status_message, None);
}

/// The Price Source API keys are the device's, in `personal-ledger.conf` (#1855), so no backup
/// holds one: the page has no Encryption key row, and `x` removes nothing.
#[gpui::test]
fn the_page_shows_no_api_key_fact_and_x_does_nothing(app: &mut TestAppContext) {
    let mut ui = on_page(app);
    ui.press("l");

    assert_eq!(
        ui.settings::<SettingsBackupsSnapshot>()
            .rows
            .into_iter()
            .map(|(label, _)| label)
            .collect::<Vec<_>>(),
        ["Store location", "Last backup"]
    );
    ui.press("x");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.settings_frame().status_message, None);
}

#[gpui::test]
fn capital_b_and_x_back_up_and_export_and_say_so_on_the_status_line(app: &mut TestAppContext) {
    let mut ui = on_page(app);
    ui.press("l");

    ui.press("B");
    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("backup"), "{message}");

    ui.press("X");
    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("export"), "{message}");
}

#[gpui::test]
fn lower_case_b_is_the_sidebar_toggle_not_a_backup(app: &mut TestAppContext) {
    let mut ui = on_page(app);
    ui.press("l");

    ui.press("b");

    assert_eq!(ui.settings_frame().status_message, None);
}

#[gpui::test]
fn e_is_not_yet_built_so_it_opens_the_dialog_over_the_page(app: &mut TestAppContext) {
    let mut ui = on_page(app);
    ui.press("l");

    ui.press("e");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("backups edit-git")
    );
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}
