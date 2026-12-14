//! Settings › AI assistants driven by clicks (#1755, #1832): the index row, the server switch, the
//! Port row opening Change port (#1816), the square **+** and the Add assistant Dialog's buttons
//! through to Done, a click selecting a row, its **Rotate token** and **Revoke** links, an
//! Override's row naming its file in their place, a refused configuration file, the row menu, and
//! at X-Large the docked detail pane's groups, buttons and Log access toggle (DESKTOP-148,
//! ADR-0079). The server, the file and
//! the switch are fakes, so no test binds a socket or touches a configuration file.

#![expect(
    clippy::expect_used,
    reason = "test code: a pane missing at X-Large should fail the test loudly"
)]

use super::common;
use bin_desktop::WindowSize;
use bin_desktop::shell::router::SettingsAssistantsSnapshot;
use common::{AssistantFakes, Harness, OVERRIDE_FILE};
use gpui::TestAppContext;
use lib_assistant::presenter::PaneGroup;
use lib_assistant::{AssistantsFile as _, Refusal, RefusedFile};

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
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(0));
}

#[gpui::test]
fn add_by_click_asks_only_the_name_and_done_closes_on_the_new_row(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-add");
    assert!(ui.is_drawn("add-assistant-name-help"));
    assert!(ui.is_drawn("add-assistant-permissions"));
    assert!(!ui.is_drawn("assistant-approve-1"), "no Approve changes");
    ui.click("add-assistant-confirm");
    assert_eq!(ui.dialog(), Some("AddAssistant"), "inert with no name");
    ui.press("D e s k");
    ui.click("add-assistant-confirm");
    assert_eq!(ui.dialog(), Some("AssistantCreated"));
    assert!(ui.is_drawn("assistant-created-permissions"));
    ui.click("assistant-copy-token");
    ui.click("assistant-done");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Desk"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
}

#[gpui::test]
fn a_click_selects_a_row_and_a_double_click_opens_nothing(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);

    ui.click("settings-assistants-row-1");
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    ui.double_click("settings-assistants-row-1");
    assert_eq!(ui.dialog(), None, "there is no Edit assistant");
}

#[gpui::test]
fn a_rows_rotate_token_and_revoke_open_their_dialogs_on_that_assistant(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants_at(app, WindowSize::Large);

    ui.click("settings-assistants-row-1-rotate-token");
    assert_eq!(ui.dialog(), Some("RotateToken"));
    assert!(
        ui.dialog_value("warning")
            .is_some_and(|warning| warning.contains("Desk")),
        "{:?}",
        ui.dialog_value("warning")
    );
    ui.click("rotate-token-cancel");

    ui.click("settings-assistants-row-1-revoke-assistant");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
}

#[gpui::test]
fn an_overrides_row_names_its_file_in_place_of_its_actions(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install_with(app, &["Claude Code"], &["Desk"], false);
    let mut ui = on_assistants_at(app, WindowSize::Large);
    let writes = fakes.file.writes();

    assert!(ui.is_drawn("settings-assistants-override-0"));
    assert!(!ui.is_drawn("settings-assistants-override-1"));
    assert!(!ui.is_drawn("settings-assistants-row-0-rotate-token"));
    assert!(!ui.is_drawn("settings-assistants-row-0-revoke-assistant"));
    assert!(ui.is_drawn("settings-assistants-row-1-rotate-token"));
    assert_eq!(
        page(&mut ui).overridden,
        [Some(format!("set by {OVERRIDE_FILE}")), None]
    );

    ui.right_click("settings-assistants-row-0");
    ui.click("settings-assistants-menu-revoke-assistant");
    assert_eq!(ui.dialog(), None, "the menu's Revoke is refused too");
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.contains(OVERRIDE_FILE)),
        "{:?}",
        ui.toast_texts()
    );
    assert_eq!(fakes.file.writes(), writes);
}

#[gpui::test]
fn a_refused_file_makes_the_add_button_unavailable(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    fakes.file.refuse_files(vec![RefusedFile {
        path: "/home/me/.config/personal-ledger/personal-ledger.conf".into(),
        refusal: Refusal::Garbled { line: 4 },
    }]);
    let mut ui = on_assistants(app);

    assert!(
        page(&mut ui)
            .load_error
            .is_some_and(|error| error.contains("line 4")),
        "switched off, the reason shows over the table"
    );
    ui.click("settings-assistants-add");

    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn a_right_click_opens_the_rows_menu_whose_rotate_token_opens_rotate_token(
    app: &mut TestAppContext,
) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);

    ui.right_click("settings-assistants-row-1");
    assert!(ui.is_drawn("settings-assistants-menu"));
    assert_eq!(
        page(&mut ui).menu,
        Some(vec!["rotate-token", "revoke-assistant"])
    );
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    ui.click("settings-assistants-menu-rotate-token");

    assert_eq!(page(&mut ui).menu, None);
    assert_eq!(ui.dialog(), Some("RotateToken"));
}

#[gpui::test]
fn the_menus_revoke_confirmed_removes_the_row_and_a_click_elsewhere_closes_the_menu(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants(app);

    // The menu opens below the pointer, so the row above is clear of it.
    ui.right_click("settings-assistants-row-1");
    assert!(page(&mut ui).menu.is_some());
    ui.click("settings-assistants-row-0");
    assert_eq!(page(&mut ui).menu, None);

    ui.right_click("settings-assistants-row-1");
    ui.click("settings-assistants-menu-revoke-assistant");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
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
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(0));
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
    let after = fakes
        .file
        .read()
        .expect("the in-memory file reads")
        .assistants;
    let before = before.assistants;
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
fn a_request_leaves_the_page_as_it_was_reached_by_clicks(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], true);
    let mut ui = on_assistants(app);
    let before = page(&mut ui);

    fakes.uses.used("Claude Code");
    ui.cx.run_until_parked();

    assert_eq!(
        page(&mut ui),
        before,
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
    assert!(ui.is_drawn("settings-assistants-pane-permissions"));
    for group in ["assistant", "activity"] {
        assert!(
            ui.is_drawn(&format!("settings-assistants-pane-{group}")),
            "{group}"
        );
    }
    assert_eq!(
        pane(&mut ui),
        (
            vec!["assistant", "activity"],
            Some("Claude Code".to_string())
        )
    );

    ui.click("settings-assistants-row-1");
    assert_eq!(pane(&mut ui).1.as_deref(), Some("Desk"));
}

#[gpui::test]
fn the_panes_rotate_token_and_revoke_open_their_dialogs_and_revoke_lands_in_activity(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);
    ui.click("settings-assistants-row-1");

    ui.click("settings-assistants-pane-rotate-token");
    assert_eq!(ui.dialog(), Some("RotateToken"));
    ui.click("rotate-token-cancel");

    ui.click("settings-assistants-pane-revoke-assistant");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.click("revoke-assistant-confirm");

    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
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

#[gpui::test]
fn an_overrides_pane_has_no_buttons(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install_with(app, &["Claude Code"], &[], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);

    assert!(ui.is_drawn("settings-assistants-pane-assistant"));
    assert!(!ui.is_drawn("settings-assistants-pane-rotate-token"));
    assert!(!ui.is_drawn("settings-assistants-pane-revoke-assistant"));
}

#[gpui::test]
fn the_panes_log_access_toggle_turns_it_on_and_off_and_lands_in_activity(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);
    let log_access = || {
        fakes
            .file
            .read()
            .map(|device| device.assistants[0].log_access)
            .expect("the in-memory file reads")
    };
    assert!(ui.is_drawn("settings-assistants-pane-log"));
    assert!(!log_access(), "a new Assistant has no Log Access");

    ui.click("settings-assistants-pane-log-access");
    assert!(log_access());
    assert_eq!(
        activity(&mut ui),
        ["Claude Code can now read this device's log"]
    );

    ui.click("settings-assistants-pane-log-access");
    assert!(!log_access());
    assert_eq!(
        activity(&mut ui),
        [
            "Claude Code can no longer read this device's log",
            "Claude Code can now read this device's log"
        ]
    );
}

#[gpui::test]
fn an_overrides_log_access_row_has_no_toggle(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install_with(app, &["Claude Code"], &[], false);
    let mut ui = on_assistants_at(app, WindowSize::XLarge);

    assert!(ui.is_drawn("settings-assistants-pane-log"));
    assert!(!ui.is_drawn("settings-assistants-pane-log-access"));
}
