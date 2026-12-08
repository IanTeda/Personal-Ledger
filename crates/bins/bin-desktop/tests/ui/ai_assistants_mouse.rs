//! Settings › AI assistants driven by clicks (#1755): the index row, the server switch, the
//! square **+** and the Add assistant Dialog's buttons and access segments through to Done, a
//! click selecting a row and a double-click editing it, and Revoke's confirm. The server, the file
//! and the switch are fakes, so no test binds a socket or touches `assistants.conf`.

use super::common;
use bin_desktop::shell::router::SettingsAssistantsSnapshot;
use common::{AssistantFakes, Harness};
use gpui::TestAppContext;
use lib_assistant::AssistantsFile as _;

fn on_assistants(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.click("settings-index-page-AiAssistants");
    assert_eq!(ui.settings_frame().page, "AiAssistants");
    ui
}

fn page(ui: &mut Harness<'_>) -> SettingsAssistantsSnapshot {
    ui.settings::<SettingsAssistantsSnapshot>()
}

#[gpui::test]
fn the_switch_turns_the_server_on_and_off(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-switch");
    assert_eq!(page(&mut ui).server_status, "On · 127.0.0.1:7421");
    ui.click("settings-assistants-switch");
    assert_eq!(page(&mut ui).server_status, "Off");
    assert_eq!(fakes.switch.written(), [true, false]);
}

#[gpui::test]
fn the_add_button_opens_the_dialog_and_cancel_closes_it(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-add");
    assert_eq!(ui.dialog(), Some("AddAssistant"));
    ui.click("add-assistant-cancel");
    assert_eq!(ui.dialog(), None);
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(0));
}

#[gpui::test]
fn add_by_click_sets_a_domains_level_and_done_closes_on_the_new_row(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-add");
    ui.click("add-assistant-confirm");
    assert_eq!(ui.dialog(), Some("AddAssistant"), "inert with no name");
    ui.press("D e s k");
    ui.click("assistant-access-accounts-0");
    assert!(
        ui.dialog_value("access")
            .is_some_and(|levels| levels.contains("accounts=Off")),
        "{:?}",
        ui.dialog_value("access")
    );
    ui.click("add-assistant-confirm");
    assert_eq!(ui.dialog(), Some("AssistantCreated"));
    ui.click("assistant-copy-token");
    ui.click("assistant-done");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Desk"]);
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(1));
}

#[gpui::test]
fn a_click_on_dont_ask_does_nothing_while_dim_and_chooses_it_once_a_domain_writes(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);
    ui.click("settings-assistants-add");
    ui.press("D e s k");

    ui.click("assistant-approve-1");
    assert_eq!(ui.dialog_value("approve").as_deref(), Some("Ask"), "dim");
    ui.click("assistant-access-tags-2");
    ui.click("assistant-approve-1");

    assert_eq!(ui.dialog_value("approve").as_deref(), Some("Auto"));
    assert_eq!(ui.dialog_value("approve_warning").as_deref(), Some("true"));
    ui.click("add-assistant-confirm");
    ui.click("assistant-done");
    let kept = fakes.file.read().expect("the in-memory file reads");
    assert_eq!(kept[0].approve, lib_assistant::Approval::Auto);
}

#[gpui::test]
fn a_click_selects_a_row_and_a_double_click_edits_it(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);
    let desk = page(&mut ui).ids[1];

    ui.click(&format!("settings-assistants-row-{}", desk.0));
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    ui.double_click(&format!("settings-assistants-row-{}", desk.0));
    assert_eq!(ui.dialog(), Some("EditAssistant"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Desk"));
    ui.click("edit-assistant-cancel");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn a_right_click_opens_the_rows_menu_whose_edit_opens_the_edit_dialog(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);
    let desk = page(&mut ui).ids[1];

    ui.right_click(&format!("settings-assistants-row-{}", desk.0));
    assert!(ui.is_drawn("settings-assistants-menu"));
    assert_eq!(
        page(&mut ui).menu,
        Some(vec!["edit-assistant", "revoke-assistant"])
    );
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    ui.click("settings-assistants-menu-edit-assistant");

    assert_eq!(page(&mut ui).menu, None);
    assert_eq!(ui.dialog(), Some("EditAssistant"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Desk"));
}

#[gpui::test]
fn the_menus_revoke_confirmed_removes_the_row_and_a_click_elsewhere_closes_the_menu(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);
    let ids = page(&mut ui).ids;

    // The menu opens below the pointer, so the row above is clear of it.
    ui.right_click(&format!("settings-assistants-row-{}", ids[1].0));
    assert!(page(&mut ui).menu.is_some());
    ui.click(&format!("settings-assistants-row-{}", ids[0].0));
    assert_eq!(page(&mut ui).menu, None);

    ui.right_click(&format!("settings-assistants-row-{}", ids[1].0));
    ui.click("settings-assistants-menu-revoke-assistant");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(1));
}

#[gpui::test]
fn revokes_confirm_button_removes_the_assistant(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_assistants(app);

    ui.press("l x");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(ui.dialog(), None);
    assert!(page(&mut ui).names.is_empty());
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(0));
    assert!(ui.is_drawn("settings-assistants-empty"));
}

#[gpui::test]
fn rotate_tokens_cancel_writes_nothing(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_assistants(app);
    let before = fakes.file.read().expect("the in-memory file reads");

    ui.press("l r");
    assert_eq!(ui.dialog(), Some("RotateToken"));
    ui.click("rotate-token-cancel");

    assert_eq!(ui.dialog(), None);
    assert_eq!(fakes.file.read(), Ok(before));
    assert!(fakes.server.handed().is_empty());
}

#[gpui::test]
fn rotate_tokens_buttons_rotate_copy_and_close_on_done(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_assistants(app);
    let before = fakes.file.read().expect("the in-memory file reads");

    ui.press("l r");
    ui.click("rotate-token-confirm");
    assert_eq!(ui.dialog(), Some("TokenRotated"));
    let token = ui.dialog_value("token").expect("the new token is shown");
    ui.click("assistant-copy");
    assert_eq!(
        ui.cx.read_from_clipboard().and_then(|item| item.text()),
        Some(token.clone())
    );
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    ui.click("assistant-copy-token");
    assert_eq!(
        ui.cx.read_from_clipboard().and_then(|item| item.text()),
        Some(token.clone())
    );
    ui.click("assistant-done");

    assert_eq!(ui.dialog(), None);
    let after = fakes.file.read().expect("the in-memory file reads");
    assert_ne!(after[0].token_sha256, before[0].token_sha256);
    assert_eq!(after[0].token_sha256, lib_assistant::TokenHash::of(&token));
    assert!(
        ui.toast_texts()
            .contains(&"Rotated the token for Claude Code".to_string()),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn a_request_dates_last_used_on_the_page_reached_by_clicks(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], true);
    let mut ui = on_assistants(app);
    assert_eq!(page(&mut ui).last_used, ["—"]);

    fakes.uses.used(page(&mut ui).ids[0]);
    ui.cx.run_until_parked();

    assert_eq!(page(&mut ui).last_used, ["Jun 15, 2026"]);
}
