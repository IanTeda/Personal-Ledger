//! Settings › AI assistants driven by keys (#1755, #1832): the palette's `:settings ai-assistants`
//! and `:assistants …` (`:assistants port` opening Change port), `n`, `x`, `r`, `s` and `L` (Log
//! Access, refused for an Override) on the page
//! (`e` edits nothing: there is no Edit assistant), the Add assistant Dialog through to its token,
//! Revoke, Rotate token through to its new token, an Override refusing both, a refused
//! configuration file, the server coming up at launch, and each Ledger opened, swapped and closed
//! reaching the server's path without a restart, and at X-Large the docked detail pane following
//! `j`/`k` with the outcomes in its ACTIVITY. The server, the file and the switch are fakes
//! installed before the Shell is built, so no test binds a socket or touches a configuration file.

use super::common;
use bin_desktop::{
    Started, WindowSize, persistence::PersistedState, shell::router::SettingsAssistantsSnapshot,
};
use common::{AssistantFakes, Harness, OVERRIDE_FILE, config_for, new_ledger};
use gpui::TestAppContext;
use lib_assistant::presenter::PaneGroup;
use lib_assistant::{AssistantsFile as _, Reason, Refusal, RefusedFile};

/// Settings on AI assistants, the page focused.
fn focused(ui: &mut Harness<'_>) {
    ui.press(": s e t t i n g s space a i - a s s i s t a n t s enter");
    assert_eq!(ui.settings_frame().page, "AiAssistants");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
}

fn page(ui: &mut Harness<'_>) -> SettingsAssistantsSnapshot {
    ui.settings::<SettingsAssistantsSnapshot>()
}

#[gpui::test]
fn the_palette_opens_the_page_on_the_assistants_kept(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);

    focused(&mut ui);

    let assistants = page(&mut ui);
    assert_eq!(assistants.names, ["Claude Code", "Desk"]);
    assert_eq!(assistants.server_status, "Off");
    assert!(!assistants.switch_on);
    assert!(assistants.add_available);
}

#[gpui::test]
fn n_adds_an_assistant_and_shows_its_token_once(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddAssistant"));
    ui.press("D e s k enter");

    assert_eq!(ui.dialog(), Some("AssistantCreated"));
    let token = ui.dialog_value("token").expect("the token is shown");
    assert!(!token.is_empty());
    assert_eq!(
        ui.dialog_value("address").as_deref(),
        Some("http://127.0.0.1:7421/mcp")
    );
    assert!(
        ui.dialog_value("permissions")
            .is_some_and(|line| line.contains("Settings › Permissions")),
        "the token step says where to set what Desk may do: {:?}",
        ui.dialog_value("permissions")
    );
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Desk"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
    assert_eq!(
        fakes.server.handed().last().map(Vec::len),
        Some(1),
        "the server serves the new Assistant"
    );
}

#[gpui::test]
fn e_opens_nothing_as_there_is_no_edit_assistant(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);
    let writes = fakes.file.writes();

    ui.press("e");

    assert_eq!(ui.dialog(), None);
    assert_eq!(fakes.file.writes(), writes);
}

#[gpui::test]
fn an_override_names_its_file_and_r_and_x_refuse_it_with_an_info_toast(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install_with(app, &["Claude Code"], &["Desk"], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    let writes = fakes.file.writes();
    let assistants = page(&mut ui);
    assert_eq!(assistants.names, ["Claude Code", "Desk"]);
    assert_eq!(
        assistants.overridden,
        [Some(format!("set by {OVERRIDE_FILE}")), None]
    );

    for key in ["r", "x"] {
        ui.press(key);
        assert_eq!(ui.dialog(), None, "{key} opens nothing on an Override");
    }

    let refused = format!(
        "Claude Code is set by {OVERRIDE_FILE}, so it can't be changed here. Change it in that file."
    );
    let toasts = ui.toasts().visible;
    assert!(
        toasts
            .iter()
            .any(|toast| toast.kind == "Info" && toast.text == refused && toast.count == 2),
        "one Info Toast for each, stacked: {toasts:?}"
    );
    assert_eq!(fakes.file.writes(), writes);

    ui.press("j r");
    assert_eq!(
        ui.dialog(),
        Some("RotateToken"),
        "the user's own still rotates"
    );
}

#[gpui::test]
fn a_refused_file_keeps_the_server_off_makes_add_unavailable_and_names_its_fix(
    app: &mut TestAppContext,
) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], true);
    let loose = "/home/me/.config/personal-ledger/personal-ledger.conf";
    fakes.file.refuse_files(vec![RefusedFile {
        path: loose.into(),
        refusal: Refusal::NotRestricted {
            file: true,
            folder: false,
        },
    }]);
    let mut ui = Harness::new(app);

    let toast = ui.toasts().visible.pop().expect("a Toast names the file");
    assert_eq!(toast.kind, "Error");
    assert!(
        toast
            .text
            .contains(&format!("{loose} is open to other users")),
        "{}",
        toast.text
    );
    focused(&mut ui);
    let assistants = page(&mut ui);
    assert_eq!(assistants.server_status, "Not running");
    assert!(
        assistants
            .server_reason
            .is_some_and(|reason| reason.contains(&format!("chmod 600 {loose}"))),
        "the reason names the fix"
    );
    assert!(!assistants.add_available);
    assert!(fakes.server.handed().is_empty(), "the server never starts");

    ui.press("n");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn x_revokes_the_selected_assistant_after_its_confirmation(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press("x");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.press("escape");
    assert_eq!(page(&mut ui).names.len(), 2, "Esc keeps it");

    ui.press("x enter");
    assert_eq!(ui.dialog(), None);
    assert_eq!(page(&mut ui).names, ["Desk"]);
    assert_eq!(fakes.file.read().map(|kept| kept.assistants.len()), Ok(1));
}

#[gpui::test]
fn r_rotates_the_selected_assistants_token_and_shows_the_new_one_once(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    // Below X-Large, so the outcome toasts rather than landing in the docked pane's ACTIVITY.
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    let before = fakes.file.read().expect("the in-memory file reads");

    ui.press("r");
    assert_eq!(ui.dialog(), Some("RotateToken"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        fakes.file.read().as_ref(),
        Ok(&before),
        "Esc writes nothing"
    );

    ui.press("r enter");
    assert_eq!(ui.dialog(), Some("TokenRotated"));
    let token = ui.dialog_value("token").expect("the new token is shown");
    assert!(token.starts_with("plk_"));
    let after = fakes
        .file
        .read()
        .expect("the in-memory file reads")
        .assistants;
    let before = before.assistants;
    assert_eq!(
        after[0].token_sha256,
        lib_assistant::TokenHash::of(&token),
        "the new token's hash replaces the old"
    );
    assert_eq!(after[0].name, before[0].name);
    assert_eq!(after[0].created, before[0].created);
    assert_eq!(after[1], before[1], "the other Assistant keeps its token");
    assert_eq!(
        fakes
            .server
            .handed()
            .last()
            .map(|served| served[0].token_hash.clone()),
        Some(lib_assistant::TokenHash::of(&token)),
        "the server is handed the new hash"
    );

    ui.press("c");
    assert_eq!(
        ui.cx.read_from_clipboard().and_then(|item| item.text()),
        Some(token.clone())
    );
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert!(
        ui.toast_texts()
            .contains(&"Rotated the token for Claude Code".to_string()),
        "{:?}",
        ui.toast_texts()
    );
    assert_eq!(page(&mut ui).names, ["Claude Code", "Desk"]);
}

#[gpui::test]
fn the_palettes_assistants_rotate_opens_rotate_token_on_the_assistant_named(
    app: &mut TestAppContext,
) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press(": a s s i s t a n t s space r o t a t e space d e s k enter");

    assert_eq!(ui.dialog(), Some("RotateToken"));
    assert!(
        ui.dialog_value("warning")
            .is_some_and(|warning| warning.contains("Desk")),
        "{:?}",
        ui.dialog_value("warning")
    );
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
}

#[gpui::test]
fn s_switches_the_server_on_and_off_saving_the_switch(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press("s");
    let assistants = page(&mut ui);
    assert!(assistants.switch_on);
    assert_eq!(assistants.server_status, "On");
    ui.press("s");
    assert_eq!(page(&mut ui).server_status, "Off");
    assert_eq!(fakes.switch.written(), [true, false]);
}

#[gpui::test]
fn an_overridden_switch_shows_its_note_and_s_writes_nothing(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    fakes
        .switch
        .override_enabled("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED");
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    assert!(
        page(&mut ui)
            .server_overridden
            .is_some_and(|note| note.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED"))
    );

    ui.press("s");

    assert!(fakes.switch.written().is_empty());
    let assistants = page(&mut ui);
    assert!(!assistants.switch_on);
    assert_eq!(assistants.server_status, "Off");
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.contains("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED")),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_palettes_assistants_port_opens_change_port_and_enter_saves_it(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    let assistants = page(&mut ui);
    assert_eq!(assistants.reachable, "This device only");
    assert_eq!(assistants.port, "7421");
    assert_eq!(assistants.address, "http://127.0.0.1:7421/mcp");

    ui.press(": a s s i s t a n t s space p o r t enter");
    assert_eq!(ui.dialog(), Some("ChangePort"));
    assert_eq!(ui.dialog_value("port").as_deref(), Some("7421"));

    ui.press("enter");
    assert_eq!(
        ui.dialog_value("refusal").as_deref(),
        Some("The server already uses port 7421."),
        "the current port is refused in place"
    );
    ui.press("backspace 0 enter");
    assert_eq!(ui.dialog(), None);

    assert_eq!(fakes.switch.ports(), [7420]);
    let assistants = page(&mut ui);
    assert_eq!(assistants.port, "7420");
    assert_eq!(assistants.address, "http://127.0.0.1:7420/mcp");
    assert!(
        ui.toast_texts().contains(
            &"Saved port 7420. Update each Assistant's address to http://127.0.0.1:7420/mcp."
                .to_string()
        ),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_palettes_assistants_commands_run_on_the_page(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press(": a s s i s t a n t s space s e r v e r enter");
    assert!(page(&mut ui).switch_on);
    assert_eq!(fakes.switch.written(), [true]);

    ui.press(": a s s i s t a n t s space n e w enter");
    assert_eq!(ui.dialog(), Some("AddAssistant"));
}

#[gpui::test]
fn switched_on_the_server_comes_up_at_launch(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], true);
    let mut ui = Harness::new(app);

    focused(&mut ui);
    assert_eq!(page(&mut ui).server_status, "On");
    assert!(fakes.switch.written().is_empty(), "start-up writes nothing");
}

#[gpui::test]
fn a_server_that_wont_come_up_at_launch_is_an_error_toast(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &[], true);
    fakes.server.answer(Some(Reason::AddrInUse));
    let mut ui = Harness::new(app);

    let toast = ui.toasts().visible.pop().expect("a Toast says why");
    assert_eq!(toast.kind, "Error");
    assert!(
        toast.text.starts_with("The Assistant server isn't running"),
        "{}",
        toast.text
    );
    focused(&mut ui);
    let assistants = page(&mut ui);
    assert_eq!(assistants.server_status, "Not running");
    assert!(assistants.server_reason.is_some());
}

#[gpui::test]
fn each_ledger_opened_swapped_and_closed_reaches_the_server(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let household = dir.path().join("a-household.pldb");
    let business = dir.path().join("b-business.pldb");
    new_ledger(&household);
    new_ledger(&business);
    let fakes = AssistantFakes::install(app, &[], true);
    let started = common::start(&config_for(&household));
    assert!(matches!(started, Started::Opened { .. }));
    let mut ui = Harness::starting(app, started, PersistedState::default());
    ui.browse_from(dir.path());
    assert_eq!(fakes.server.ledgers(), [Some(household.clone())]);
    focused(&mut ui);
    assert_eq!(page(&mut ui).no_ledger, None, "a Ledger is open");

    ui.press(": o p e n enter");
    ui.click("explorer-row-1");
    ui.click("explorer-open");
    assert_eq!(ui.ledger_path(), Some(business.clone()));
    ui.press(": c l o s e enter");

    assert_eq!(
        fakes.server.ledgers(),
        [Some(household), Some(business), None],
        "each open and close reaches the running server"
    );
    assert_eq!(page(&mut ui).server_status, "On", "no restart");
    focused(&mut ui);
    assert!(
        page(&mut ui).no_ledger.is_some(),
        "the page says none is open"
    );
}

/// The Last used of each Assistant Permission in the Open Ledger, by name.
fn permissions_last_used(ui: &Harness<'_>) -> Vec<(String, Option<lib_core::Date>)> {
    ui.stores(|stores| {
        stores
            .assistant_permissions
            .borrow()
            .permissions()
            .iter()
            .map(|row| (row.permission.name.clone(), row.permission.last_used))
            .collect()
    })
}

#[gpui::test]
fn a_request_dates_its_permission_in_the_open_ledger_once_a_day(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], true);
    let mut ui = Harness::new(app);
    focused(&mut ui);
    assert_eq!(
        permissions_last_used(&ui),
        [("Claude Code".to_string(), None)],
        "the Sample Ledger gives only Claude Code a Permission"
    );
    let before = ui.commits();

    fakes.uses.used("Claude Code");
    ui.cx.run_until_parked();

    assert_eq!(
        permissions_last_used(&ui),
        [("Claude Code".to_string(), Some(common::today()))]
    );
    assert_eq!(ui.commits(), before + 1, "the use is one input's commit");

    fakes.uses.used("Claude Code");
    ui.cx.run_until_parked();
    assert_eq!(
        ui.commits(),
        before + 1,
        "a second use the same day writes nothing"
    );

    fakes.uses.used("Desk");
    ui.cx.run_until_parked();
    assert_eq!(
        ui.commits(),
        before + 1,
        "no Permission, so nothing is written"
    );
    assert_eq!(
        permissions_last_used(&ui).len(),
        1,
        "a use never grants one"
    );
    assert!(ui.toast_texts().is_empty(), "{:?}", ui.toast_texts());
}

#[gpui::test]
fn with_no_ledger_open_a_use_writes_nothing(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], true);
    let mut ui = Harness::without_ledger(app);
    let before = ui.commits();

    fakes.uses.used("Claude Code");
    ui.cx.run_until_parked();

    assert_eq!(ui.commits(), before);
    assert!(ui.toast_texts().is_empty(), "{:?}", ui.toast_texts());
}

/// The docked pane's ASSISTANT title and ACTIVITY lines, `None` while undocked.
fn pane(ui: &mut Harness<'_>) -> Option<(Option<String>, Vec<String>)> {
    let groups = page(ui).pane?.groups;
    let title = groups.iter().find_map(|group| match group {
        PaneGroup::Assistant(assistant) => Some(assistant.title.clone()),
        _ => None,
    });
    let activity = groups
        .into_iter()
        .find_map(|group| match group {
            PaneGroup::Activity(activity) => Some(activity.lines),
            _ => None,
        })
        .unwrap_or_default()
        .into_iter()
        .map(|line| line.text)
        .collect();
    Some((title, activity))
}

#[gpui::test]
fn at_x_large_the_pane_follows_j_and_k_and_the_switch_lands_in_activity(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::XLarge);
    focused(&mut ui);
    assert!(ui.is_drawn("settings-assistants-pane"));
    assert_eq!(
        pane(&mut ui).and_then(|(title, _)| title).as_deref(),
        Some("Claude Code")
    );

    ui.press("j");
    assert_eq!(
        pane(&mut ui).and_then(|(title, _)| title).as_deref(),
        Some("Desk")
    );
    ui.press("k");
    assert_eq!(
        pane(&mut ui).and_then(|(title, _)| title).as_deref(),
        Some("Claude Code")
    );

    ui.press("s");
    ui.press("s");
    assert_eq!(
        pane(&mut ui).map(|(_, activity)| activity),
        Some(vec![
            "Assistant server off".to_string(),
            "Assistant server on at 127.0.0.1:7421".to_string(),
        ])
    );
    assert!(ui.toast_texts().is_empty(), "{:?}", ui.toast_texts());
}

#[gpui::test]
fn below_x_large_there_is_no_pane_and_the_switch_toasts(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);

    ui.press("s");

    assert_eq!(pane(&mut ui), None);
    assert!(!ui.is_drawn("settings-assistants-pane"));
    assert!(
        ui.toast_texts()
            .contains(&"Assistant server on at 127.0.0.1:7421".to_string()),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_panes_revoke_opens_revoke_assistant_by_keys_at_x_large(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::XLarge);
    focused(&mut ui);

    ui.press("j x");
    assert_eq!(ui.dialog(), Some("RevokeAssistant"));
    ui.press("enter");

    assert_eq!(page(&mut ui).names, ["Claude Code"]);
    assert_eq!(
        pane(&mut ui).map(|(_, activity)| activity),
        Some(vec!["Revoked Desk".to_string()])
    );
    assert!(ui.toast_texts().is_empty(), "{:?}", ui.toast_texts());
}

/// Each Assistant's name and Log Access as the device's file holds them.
fn log_access(fakes: &AssistantFakes) -> Vec<(String, bool)> {
    fakes
        .file
        .read()
        .map(|device| {
            device
                .assistants
                .into_iter()
                .map(|kept| (kept.name, kept.log_access))
                .collect()
        })
        .unwrap_or_default()
}

#[gpui::test]
fn capital_l_turns_the_selected_assistants_log_access_on_then_off(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    assert_eq!(
        log_access(&fakes),
        [("Claude Code".into(), false), ("Desk".into(), false)],
        "a new Assistant has no Log Access"
    );

    ui.press("j L");
    assert_eq!(
        log_access(&fakes),
        [("Claude Code".into(), false), ("Desk".into(), true)]
    );
    assert!(
        ui.toast_texts()
            .contains(&"Desk can now read this device's log".to_string()),
        "{:?}",
        ui.toast_texts()
    );

    ui.press("L");
    assert_eq!(
        log_access(&fakes),
        [("Claude Code".into(), false), ("Desk".into(), false)]
    );
}

#[gpui::test]
fn the_palettes_assistants_log_sets_the_assistant_named(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press(": a s s i s t a n t s space l o g space d e s k enter");

    assert_eq!(
        log_access(&fakes),
        [("Claude Code".into(), false), ("Desk".into(), true)]
    );
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
}

#[gpui::test]
fn capital_l_refuses_an_overrides_log_access_with_an_info_toast(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install_with(app, &["Desk"], &[], false);
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    focused(&mut ui);
    let writes = fakes.file.writes();

    ui.press("L");

    assert_eq!(fakes.file.writes(), writes);
    let toasts = ui.toasts().visible;
    assert!(
        toasts
            .iter()
            .any(|toast| toast.kind == "Info" && toast.text.contains(OVERRIDE_FILE)),
        "{toasts:?}"
    );
}

#[gpui::test]
fn at_x_large_capital_l_shows_in_the_panes_row_and_lands_in_activity(app: &mut TestAppContext) {
    let fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press("L");

    assert_eq!(log_access(&fakes), [("Claude Code".into(), true)]);
    let groups = page(&mut ui).pane.expect("docked at X-Large").groups;
    let row = groups
        .iter()
        .find_map(|group| match group {
            PaneGroup::Assistant(assistant) => Some(assistant.log_access.clone()),
            _ => None,
        })
        .expect("an ASSISTANT group")
        .expect("the Desktop serves the log");
    assert!(row.on);
    assert_eq!(row.value, "On");
    let activity: Vec<_> = groups
        .into_iter()
        .find_map(|group| match group {
            PaneGroup::Activity(activity) => Some(activity.lines),
            _ => None,
        })
        .expect("an ACTIVITY group")
        .into_iter()
        .map(|line| line.text)
        .collect();
    assert_eq!(activity, ["Claude Code can now read this device's log"]);
    assert!(ui.toast_texts().is_empty(), "{:?}", ui.toast_texts());
}
