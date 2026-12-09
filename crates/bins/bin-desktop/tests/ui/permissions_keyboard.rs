//! Settings › Permissions driven by keys (#1831): `:settings permissions` on the Sample Ledger,
//! whose Claude Code reads every served domain, `j`/`k` the Assistant, `tab` into the domains and
//! `←`/`→` their level, `a` Approve changes (refused while no domain is on Read & write), `x`
//! Remove from this Ledger, `u` undoing each change as one History entry, a name the device
//! doesn't know tagged not on this device, and the page refused with no Ledger open. The device's
//! Assistants are fakes, so nothing touches a configuration file.

use super::common;
use bin_desktop::shell::router::SettingsPermissionsSnapshot;
use common::{AssistantFakes, Harness};
use gpui::TestAppContext;

/// Settings on Permissions, the page focused.
fn focused(ui: &mut Harness<'_>) {
    ui.press(": s e t t i n g s space p e r m i s s i o n s enter");
    assert_eq!(ui.settings_frame().page, "Permissions");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
}

fn page(ui: &mut Harness<'_>) -> SettingsPermissionsSnapshot {
    ui.settings::<SettingsPermissionsSnapshot>()
}

fn level(snapshot: &SettingsPermissionsSnapshot, domain: &str) -> Option<String> {
    snapshot
        .levels
        .iter()
        .find_map(|level| level.strip_prefix(&format!("{domain}=")))
        .map(str::to_owned)
}

#[gpui::test]
fn the_palette_opens_the_devices_assistants_with_the_ledgers_levels(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    let permissions = page(&mut ui);
    assert_eq!(permissions.names, ["Claude Code", "Desk"]);
    assert_eq!(permissions.summaries, ["read · all", "no access"]);
    assert_eq!(permissions.not_on_device, [false, false]);
    assert_eq!(permissions.selected.as_deref(), Some("Claude Code"));
    assert!(permissions.remove);
    assert_eq!(permissions.count, "1 of 2 assistants have access");
}

#[gpui::test]
fn a_level_set_on_an_assistant_with_no_permission_creates_it_and_u_undoes_it(
    app: &mut TestAppContext,
) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);
    ui.press("j");
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    assert!(!page(&mut ui).remove, "Desk has no Permission yet");

    ui.press("tab");
    let permissions = page(&mut ui);
    assert_eq!(permissions.focus, "Domains");
    let first = permissions
        .focused_domain
        .clone()
        .expect("a domain is focused");
    ui.press("right");

    let permissions = page(&mut ui);
    assert_eq!(level(&permissions, &first).as_deref(), Some("Read"));
    assert!(permissions.remove, "the level made a Permission");
    assert_eq!(permissions.summaries[1], "read · 1 of 7");

    ui.press("escape");
    assert_eq!(page(&mut ui).focus, "Assistants");
    ui.press("u");
    let permissions = page(&mut ui);
    assert_eq!(permissions.summaries[1], "no access");
    assert!(!permissions.remove);
}

#[gpui::test]
fn approve_changes_is_refused_until_a_domain_is_read_and_write(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);
    assert!(page(&mut ui).approve_dim);

    ui.press("a");
    assert_eq!(page(&mut ui).approve, Some(lib_assistant::Approval::Ask));

    // Step down the domains to one with a write tool and raise it to Read & write.
    ui.press("tab");
    let domains = page(&mut ui).levels.len();
    for _ in 0..domains {
        ui.press("right");
        if !page(&mut ui).approve_dim {
            break;
        }
        ui.press("j");
    }
    assert!(!page(&mut ui).approve_dim, "some served domain writes");
    ui.press("a");
    assert_eq!(page(&mut ui).approve, Some(lib_assistant::Approval::Auto));
    assert!(page(&mut ui).summaries[0].ends_with(" · no ask"));

    ui.press("u");
    assert_eq!(page(&mut ui).approve, Some(lib_assistant::Approval::Ask));
}

#[gpui::test]
fn x_removes_the_selected_assistants_permission_and_u_brings_it_back(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    ui.press("x");
    assert_eq!(ui.dialog(), Some("RemovePermission"));
    ui.press("escape");
    assert!(page(&mut ui).remove, "Esc keeps it");

    ui.press("x enter");
    assert_eq!(ui.dialog(), None);
    let permissions = page(&mut ui);
    assert_eq!(permissions.summaries, ["no access"]);
    assert!(!permissions.remove);
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.starts_with("Removed Claude Code from"))
    );

    ui.press("u");
    let permissions = page(&mut ui);
    assert_eq!(permissions.summaries, ["read · all"]);
    assert!(permissions.remove);
}

#[gpui::test]
fn a_permission_this_device_doesnt_know_is_tagged_and_leaves_once_removed(
    app: &mut TestAppContext,
) {
    let _fakes = AssistantFakes::install(app, &["Desk"], false);
    let mut ui = Harness::new(app);
    focused(&mut ui);

    let permissions = page(&mut ui);
    assert_eq!(permissions.names, ["Claude Code", "Desk"]);
    assert_eq!(permissions.not_on_device, [true, false]);

    ui.press(": p e r m i s s i o n s space r e m o v e space c l a u d e space c o d e enter");
    assert_eq!(ui.dialog(), Some("RemovePermission"));
    ui.press("enter");
    assert_eq!(page(&mut ui).names, ["Desk"]);
}

#[gpui::test]
fn with_no_ledger_open_the_page_is_refused(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = Harness::without_ledger(app);
    ui.press("g s");

    ui.press(": s e t t i n g s space p e r m i s s i o n s enter");
    ui.press("escape");
    let settings = ui.settings_frame();
    assert_eq!(settings.page, "General");
    assert!(!settings.page_focused);
}
