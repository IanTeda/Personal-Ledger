//! The Settings Logs page driven by clicks: the level radios, Clear logs and its confirm, and
//! the empty states. Only elements tagged with `debug_selector` are clicked.

use super::common;
use bin_desktop::shell::router::SettingsLogsSnapshot;

use common::{Harness, log_entry};
use gpui::TestAppContext;
use lib_tracing::{LOG_CAPACITY, Levels, LogBuffer};
use tracing::Level;

fn on_page(mut ui: Harness<'_>) -> Harness<'_> {
    ui.press("g s");
    ui.click("settings-index-Logs");
    assert_eq!(ui.settings_frame().page, "Logs");
    ui
}

fn captured() -> LogBuffer {
    let logs = LogBuffer::new(LOG_CAPACITY);
    logs.push(log_entry(Level::DEBUG, "lib_locale", "negotiated en-AU"));
    logs.push(log_entry(Level::WARN, "bin_desktop::sync", "retrying push"));
    logs
}

#[gpui::test]
fn clicking_a_level_radio_filters_the_box(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::with_logs(app, captured(), Some(Levels::INFO)));
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().log_line_count, 1);

    ui.click("logs-level-debug");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().logs_level, "Debug");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().log_line_count, 2);
    ui.click("logs-level-error");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().logs_level, "Error");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().log_line_count, 0);
    ui.click("logs-level-warn");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().log_line_count, 1);
    ui.click("logs-level-info");
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().logs_level, "Info");
}

#[gpui::test]
fn the_box_draws_a_row_per_shown_entry(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::with_logs(app, captured(), Some(Levels::DEBUG)));
    assert!(ui.is_drawn("logs-log-box"));
    assert!(ui.is_drawn("logs-log-row-0"));
    assert!(ui.is_drawn("logs-log-row-1"));
    assert!(!ui.is_drawn("logs-log-empty"));
}

#[gpui::test]
fn an_empty_capture_shows_the_empty_state(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::new(app));
    assert!(ui.is_drawn("logs-log-empty"));
    assert!(!ui.is_drawn("logs-log-row-0"));
}

#[gpui::test]
fn a_filter_hiding_everything_shows_the_empty_state(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::with_logs(app, captured(), Some(Levels::ERROR)));
    assert!(ui.is_drawn("logs-log-empty"));
    assert_eq!(ui.settings::<SettingsLogsSnapshot>().log_hidden_count, 2);
}

#[gpui::test]
fn clear_logs_asks_and_cancel_keeps_the_entries(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::with_logs(app, captured(), Some(Levels::DEBUG)));

    ui.click("settings-clear-logs");
    assert_eq!(ui.dialog(), Some("ClearLogs"));
    ui.click("clear-logs-cancel");

    let logs_page = ui.settings::<SettingsLogsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(logs_page.log_line_count, 2);
}

#[gpui::test]
fn confirming_clear_logs_empties_the_box(app: &mut TestAppContext) {
    let mut ui = on_page(Harness::with_logs(app, captured(), Some(Levels::DEBUG)));

    ui.click("settings-clear-logs");
    ui.click("clear-logs-confirm");

    let logs_page = ui.settings::<SettingsLogsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(logs_page.log_line_count, 0);
    assert_eq!(logs_page.logs_level, "Debug", "clearing keeps the level");
    assert!(ui.is_drawn("logs-log-empty"));
}
