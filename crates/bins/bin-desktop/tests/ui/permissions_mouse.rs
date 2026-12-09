//! Settings › Permissions driven by clicks (#1831): a click selecting an
//! Assistant, a level's segment setting it (Read & write refused on a domain with no write tool),
//! Approve changes' segments, and **Remove from this Ledger…** through its Dialog's buttons.

use super::common;
use bin_desktop::shell::router::SettingsPermissionsSnapshot;
use common::{AssistantFakes, Harness};
use gpui::TestAppContext;

fn on_permissions(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    // The index page's Permissions row is below its fold at the opening size, so the palette
    // opens the page and every click after is on the page itself.
    ui.press(": s e t t i n g s space p e r m i s s i o n s enter");
    assert_eq!(ui.settings_frame().page, "Permissions");
    ui
}

fn page(ui: &mut Harness<'_>) -> SettingsPermissionsSnapshot {
    ui.settings::<SettingsPermissionsSnapshot>()
}

#[gpui::test]
fn a_click_on_a_row_then_a_segment_sets_that_assistants_level(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code", "Desk"], false);
    let mut ui = on_permissions(app);

    ui.click("settings-permissions-row-desk");
    assert_eq!(page(&mut ui).selected.as_deref(), Some("Desk"));
    let domain = page(&mut ui).levels[0]
        .split('=')
        .next()
        .map(str::to_owned)
        .unwrap_or_default();
    ui.click(&format!("settings-permissions-level-{domain}-1"));

    let permissions = page(&mut ui);
    assert_eq!(permissions.levels[0], format!("{domain}=Read"));
    assert!(permissions.remove);
}

#[gpui::test]
fn approve_changes_segments_take_a_click_once_a_domain_writes(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_permissions(app);
    ui.click("settings-permissions-approve-1");
    assert_eq!(page(&mut ui).approve, Some(lib_assistant::Approval::Ask));

    let domains: Vec<String> = page(&mut ui)
        .levels
        .iter()
        .filter_map(|level| level.split('=').next().map(str::to_owned))
        .collect();
    for domain in domains {
        ui.click(&format!("settings-permissions-level-{domain}-2"));
        if !page(&mut ui).approve_dim {
            break;
        }
    }
    assert!(!page(&mut ui).approve_dim, "some served domain writes");
    ui.click("settings-permissions-approve-1");
    assert_eq!(page(&mut ui).approve, Some(lib_assistant::Approval::Auto));
}

#[gpui::test]
fn remove_from_this_ledger_confirms_in_its_dialog(app: &mut TestAppContext) {
    let _fakes = AssistantFakes::install(app, &["Claude Code"], false);
    let mut ui = on_permissions(app);

    ui.click("settings-permissions-remove");
    assert_eq!(ui.dialog(), Some("RemovePermission"));
    ui.click("remove-permission-cancel");
    assert_eq!(ui.dialog(), None);
    assert!(page(&mut ui).remove);

    ui.click("settings-permissions-remove");
    ui.click("remove-permission-confirm");
    assert_eq!(ui.dialog(), None);
    let permissions = page(&mut ui);
    assert!(!permissions.remove);
    assert_eq!(permissions.summaries, ["no access"]);
}
