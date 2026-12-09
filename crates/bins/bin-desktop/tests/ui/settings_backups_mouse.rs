//! The Settings Backups page driven by clicks: Backup now and Export ledger, and no Remove all API
//! keys, since the keys are the device's (#1855). Both are
//! stand-ins with no OS call behind them, so the test asserts only that each reports in the status
//! line. Only elements tagged with `debug_selector` are clicked.

use super::common;

use common::Harness;
use gpui::TestAppContext;

fn on_page(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.click("settings-index-Backups");
    assert_eq!(ui.settings_frame().page, "Backups");
    assert_eq!(ui.settings_frame().status_message, None);
    ui
}

#[gpui::test]
fn backup_now_reports_in_the_status_line(app: &mut TestAppContext) {
    let mut ui = on_page(app);

    ui.click("settings-backup-now");
    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("backup"), "{message}");
}

#[gpui::test]
fn export_ledger_reports_in_the_status_line(app: &mut TestAppContext) {
    let mut ui = on_page(app);

    ui.click("settings-export-ledger");
    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("export"), "{message}");
}

#[gpui::test]
fn the_page_has_no_remove_all_api_keys_button(app: &mut TestAppContext) {
    let mut ui = on_page(app);

    assert!(!ui.is_drawn("settings-remove-api-keys"));
}
