//! The Settings Sync server page driven by keys: paging to it, stepping into and out of it, and its
//! `s` and `e` Commands. The page is a read-only column with one stand-in button. State is read
//! back from `Root`.

use super::common;
use lib_core::configuration::KeyBindingConfig;

use common::Harness;
use gpui::TestAppContext;

fn on_sync_server(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.press(&["j"; 16].join(" "));
    assert_eq!(ui.settings_frame().page, "SyncServer");
    ui
}

#[gpui::test]
fn j_and_k_page_past_sync_server_to_its_neighbours(app: &mut TestAppContext) {
    let mut ui = on_sync_server(app);

    ui.press("j");
    assert_eq!(ui.settings_frame().page, "Backups");
    ui.press("k k");
    assert_eq!(ui.settings_frame().page, "Permissions");
}

#[gpui::test]
fn l_steps_into_sync_server_and_escape_steps_back_out(app: &mut TestAppContext) {
    let mut ui = on_sync_server(app);

    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui.press("escape");
    let page = ui.settings_frame();
    assert!(!page.page_focused);
    assert_eq!(page.page, "SyncServer");
}

/// The plain pages' legend reads the frame's keys under `[keybindings]`: a rebound move and
/// focus-index key show their new chords where the defaults `j/k` and `h` stood.
#[gpui::test]
fn a_rebound_frame_key_shows_in_the_plain_page_legend(app: &mut TestAppContext) {
    let mut config = KeyBindingConfig::overriding("move_down", "ctrl+j");
    config
        .bindings
        .insert("settings.focus_index".to_string(), "H".to_string());
    let mut ui = Harness::with_keybindings(app, config);
    ui.press("g s");
    ui.press(&["ctrl-j"; 16].join(" "));
    assert_eq!(ui.settings_frame().page, "SyncServer");

    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    let keys: Vec<String> = ui
        .status()
        .map(|status| status.hints.into_iter().map(|(key, _)| key).collect())
        .unwrap_or_default();
    assert_eq!(keys, ["ctrl+j/k", "H", "esc"]);
}

#[gpui::test]
fn s_syncs_now_and_says_so_on_the_status_line(app: &mut TestAppContext) {
    let mut ui = on_sync_server(app);
    ui.press("l");

    ui.press("s");

    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("sync"), "{message}");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn e_is_not_yet_built_so_it_opens_the_dialog_over_the_page(app: &mut TestAppContext) {
    let mut ui = on_sync_server(app);
    ui.press("l");

    ui.press("e");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("sync-server edit")
    );
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.settings_frame().page, "SyncServer");
}
