//! Settings › AI assistants driven by clicks (#1755): the index row, the server switch, the Port
//! row opening Change port (#1816), the
//! square **+** and the Add assistant Dialog's buttons and access segments through to Done, a
//! click selecting a row and a double-click editing it, Revoke's confirm, Edit's **Revoke
//! assistant…** handing over to Revoke, and at X-Large the docked detail pane's groups and buttons
//! (DESKTOP-148). The server, the file and the switch are fakes, so no test binds a socket or
//! touches `assistants.conf`.

#![expect(
    clippy::expect_used,
    reason = "test code: a pane missing at X-Large should fail the test loudly"
)]

use super::common;
use bin_desktop::WindowSize;
use bin_desktop::shell::router::SettingsAssistantsSnapshot;
use common::{AssistantFakes, Harness};
use gpui::TestAppContext;
use lib_assistant::AssistantsFile as _;
use lib_assistant::presenter::PaneGroup;

/// The page at the window's opening size, X-Large.
fn on_assistants(app: &mut TestAppContext) -> Harness<'_> {
    to_assistants(Harness::new(app))
}

fn on_assistants_at(app: &mut TestAppContext, size: WindowSize) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.resize_to(size);
    to_assistants(ui)
}

fn to_assistants(mut ui: Harness<'_>) -> Harness<'_> {
    ui.press("g s");
    ui.click("settings-index-page-AiAssistants");
    assert_eq!(ui.settings_frame().page, "AiAssistants");
    ui
}

fn page(ui: &mut Harness<'_>) -> SettingsAssistantsSnapshot {
    ui.settings::<SettingsAssistantsSnapshot>()
}

#[gpui::test]
fn an_overridden_switch_shows_its_note_and_a_click_writes_nothing(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    fakes
        .switch
        .override_enabled("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED");
    let mut ui = on_assistants(app);
    assert!(page(&mut ui).server_overridden.is_some());
    let _ = ui.bounds("settings-assistants-switch-override");

    ui.click("settings-assistants-switch");

    assert!(fakes.switch.written().is_empty());
    let assistants = page(&mut ui);
    assert!(!assistants.switch_on);
    assert_eq!(assistants.server_status, "Off");
}

#[gpui::test]
fn the_switch_turns_the_server_on_and_off(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-switch");
    assert_eq!(page(&mut ui).server_status, "On");
    ui.click("settings-assistants-switch");
    assert_eq!(page(&mut ui).server_status, "Off");
    assert_eq!(fakes.switch.written(), [true, false]);
}

#[gpui::test]
fn a_click_on_port_opens_change_port_whose_save_moves_the_server(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants_at(app, WindowSize::Large);
    ui.click("settings-assistants-switch");

    ui.click("settings-assistants-port");
    assert_eq!(ui.dialog(), Some("ChangePort"));
    ui.press("backspace 0");
    ui.click("change-port-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(fakes.switch.ports(), [7420]);
    assert_eq!(
        lib_assistant::AssistantServer::status(&*fakes.server),
        lib_assistant::ServerStatus::On { port: 7420 }
    );
    assert_eq!(page(&mut ui).port, "7420");
    assert!(
        ui.toast_texts().contains(
            &"Moved the server to port 7420. Update each Assistant's address to \
              http://127.0.0.1:7420/mcp."
                .to_string()
        ),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn change_ports_cancel_writes_nothing(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-port");
    ui.press("backspace 0");
    ui.click("change-port-cancel");

    assert_eq!(ui.dialog(), None);
    assert!(fakes.switch.ports().is_empty());
    assert_eq!(page(&mut ui).port, "7421");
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
fn edits_revoke_button_opens_revoke_on_the_assistant_whose_confirm_removes_the_row(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);
    let desk = page(&mut ui).ids[1];

    ui.double_click(&format!("settings-assistants-row-{}", desk.0));
    assert_eq!(
        ui.dialog_value("revoke").as_deref(),
        Some("Revoke assistant…")
    );
    ui.press("x");
    ui.click("edit-assistant-revoke");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    assert!(
        ui.dialog_value("warning")
            .is_some_and(|warning| warning.contains("Desk")),
        "{:?}",
        ui.dialog_value("warning")
    );
    ui.click("revoke-assistant-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(1));
}

#[gpui::test]
fn revoke_from_edit_cancelled_returns_to_the_page_with_nothing_changed(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);
    let desk = page(&mut ui).ids[1];

    ui.double_click(&format!("settings-assistants-row-{}", desk.0));
    ui.press("x");
    ui.click("edit-assistant-revoke");
    ui.click("revoke-assistant-cancel");

    assert_eq!(ui.dialog(), None, "back on the page, not in Edit");
    assert_eq!(
        page(&mut ui).names,
        ["Claude Code", "Desk"],
        "Edit's x dropped"
    );
    let kept = fakes.file.read().expect("the in-memory file reads");
    assert_eq!(kept.len(), 2);
}

#[gpui::test]
fn add_assistant_has_no_revoke_button(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-add");

    assert_eq!(ui.dialog_value("revoke").as_deref(), Some(""));
    assert!(!ui.is_drawn("edit-assistant-revoke"));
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
    // Below X-Large, so the outcome toasts rather than landing in the docked pane's ACTIVITY.
    let mut ui = on_assistants_at(app, WindowSize::Large);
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
fn a_request_leaves_last_used_on_the_page_reached_by_clicks(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], true);
    let mut ui = on_assistants(app);
    assert_eq!(page(&mut ui).last_used, ["—"]);

    fakes.uses.used("Claude Code");
    ui.cx.run_until_parked();

    assert_eq!(
        page(&mut ui).last_used,
        ["—"],
        "a use dates the Open Ledger's Permission, not the page (ADR-0076)"
    );
}

/// The docked pane's group slugs and the ASSISTANT group's title.
fn pane(ui: &mut Harness<'_>) -> (Vec<&'static str>, Option<String>) {
    let groups = page(ui).pane.expect("docked at X-Large").groups;
    let title = groups.iter().find_map(|group| match group {
        PaneGroup::Assistant(assistant) => Some(assistant.title.clone()),
        _ => None,
    });
    (groups.iter().map(PaneGroup::slug).collect(), title)
}

/// The docked pane's ACTIVITY lines' text, newest first.
fn activity(ui: &mut Harness<'_>) -> Vec<String> {
    page(ui)
        .pane
        .expect("docked at X-Large")
        .groups
        .into_iter()
        .find_map(|group| match group {
            PaneGroup::Activity(activity) => Some(activity.lines),
            _ => None,
        })
        .expect("an ACTIVITY group")
        .into_iter()
        .map(|line| line.text)
        .collect()
}

#[gpui::test]
fn below_x_large_no_pane_is_drawn(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_assistants_at(app, WindowSize::Large);

    assert!(!ui.is_drawn("settings-assistants-pane"));
    assert_eq!(page(&mut ui).pane, None);
}

#[gpui::test]
fn at_x_large_the_pane_draws_its_groups_and_follows_a_click(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);

    assert!(ui.is_drawn("settings-assistants-pane"));
    for group in ["assistant", "access", "activity"] {
        assert!(
            ui.is_drawn(&format!("settings-assistants-pane-{group}")),
            "{group}"
        );
    }
    assert_eq!(
        pane(&mut ui),
        (
            vec!["assistant", "access", "activity"],
            Some("Claude Code".to_string())
        )
    );

    let desk = page(&mut ui).ids[1];
    ui.click(&format!("settings-assistants-row-{}", desk.0));
    assert_eq!(pane(&mut ui).1.as_deref(), Some("Desk"));
}

#[gpui::test]
fn the_panes_edit_and_revoke_open_their_dialogs_and_revoke_lands_in_activity(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);
    let desk = page(&mut ui).ids[1];
    ui.click(&format!("settings-assistants-row-{}", desk.0));

    ui.click("settings-assistants-pane-edit-assistant");
    assert_eq!(ui.dialog(), Some("EditAssistant"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Desk"));
    ui.click("edit-assistant-cancel");

    ui.click("settings-assistants-pane-revoke-assistant");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.len()), Ok(1));
    assert_eq!(activity(&mut ui), ["Revoked Desk"]);
    assert!(
        ui.toast_texts().is_empty(),
        "docked, it raises no Toast: {:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn with_no_assistants_the_panes_add_opens_add_assistant(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);

    assert!(ui.is_drawn("settings-assistants-pane-server"));
    assert_eq!(pane(&mut ui).0, ["server", "activity"]);
    ui.click("settings-assistants-pane-add-assistant");

    assert_eq!(ui.dialog(), Some("AddAssistant"));
}
