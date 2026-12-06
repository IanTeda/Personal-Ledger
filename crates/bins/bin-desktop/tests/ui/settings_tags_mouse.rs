//! The Settings Tags page driven by clicks: the add button, row selection, the row actions and
//! the dialogs' buttons. Only elements tagged with `debug_selector` are clicked.

use super::common;
use bin_desktop::shell::router::SettingsTagsSnapshot;
use lib_core::TagId;

use bin_desktop::navigation::nav::InputMode;
use common::Harness;
use gpui::TestAppContext;

fn on_tags(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.click("settings-index-Tags");
    assert_eq!(ui.settings_frame().page, "Tags");
    ui
}

/// The open Merge dialog's chosen `(source, target)` names, once both are chosen.
fn merge_pair(ui: &mut Harness<'_>) -> Option<(String, String)> {
    Some((ui.dialog_value("source")?, ui.dialog_value("target")?))
}

#[gpui::test]
fn the_add_button_opens_the_dialog_and_cancel_closes_it(app: &mut TestAppContext) {
    let mut ui = on_tags(app);

    ui.click("settings-tags-add");
    assert_eq!(ui.dialog(), Some("AddTag"));
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Dialog);
    ui.click("add-tag-cancel");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.read(|shell| shell.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn the_add_dialog_confirm_is_inert_until_a_name_is_typed(app: &mut TestAppContext) {
    let mut ui = on_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names.len();

    ui.click("settings-tags-add");
    ui.click("add-tag-confirm");
    assert_eq!(ui.dialog(), Some("AddTag"));
    ui.press("z e b r a");
    ui.click("add-tag-confirm");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(tags_page.tag_names.len(), before + 1);
    assert_eq!(tags_page.selected_tag.as_deref(), Some("zebra"));
}

#[gpui::test]
fn clicking_a_row_selects_it(app: &mut TestAppContext) {
    let mut ui = on_tags(app);

    let first = ui.settings::<SettingsTagsSnapshot>().selected_tag;
    ui.click(&format!("settings-tags-row-{}", TagId::seed(2)));
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(tags_page.selected_tag.as_deref(), Some("shared"));
    assert_ne!(first, tags_page.selected_tag);
}

#[gpui::test]
fn the_edit_action_opens_its_dialog_with_the_name(app: &mut TestAppContext) {
    let mut ui = on_tags(app);

    ui.click(&format!("settings-tags-edit-{}", TagId::seed(2)));
    assert_eq!(ui.dialog(), Some("EditTag"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("shared"));
    ui.click("edit-tag-cancel");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn the_remove_action_opens_its_dialog_and_removes_an_unused_tag(app: &mut TestAppContext) {
    let mut ui = on_tags(app);
    // A new Tag is unused, so Remove needs no typed name.
    ui.press("l n z e b r a enter");
    let snapshot = ui.settings::<SettingsTagsSnapshot>();
    let before = snapshot.tag_names.len();
    let zebra = snapshot
        .tag_names
        .iter()
        .position(|name| name == "zebra")
        .map(|at| snapshot.tag_ids[at])
        .expect("the added Tag");

    ui.click(&format!("settings-tags-remove-{zebra}"));
    assert_eq!(ui.dialog(), Some("RemoveTag"));
    ui.click("remove-tag-cancel");
    assert_eq!(ui.dialog(), None);
    ui.click(&format!("settings-tags-remove-{zebra}"));
    let commits = ui.commits();
    ui.click("remove-tag-confirm");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.commits(), commits + 1, "the click is one input");
    assert_eq!(tags_page.tag_names.len(), before - 1);
    assert!(!tags_page.tag_names.iter().any(|name| name == "zebra"));
}

#[gpui::test]
fn the_merge_action_on_a_flagged_duplicate_merges_it_away(app: &mut TestAppContext) {
    let mut ui = on_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names.len();

    ui.click(&format!("settings-tags-merge-{}", TagId::seed(9)));
    assert_eq!(ui.dialog(), Some("MergeTags"));
    assert!(merge_pair(&mut ui).is_some());
    ui.click("merge-tags-cancel");
    assert_eq!(ui.dialog(), None);
    ui.click(&format!("settings-tags-merge-{}", TagId::seed(9)));
    let commits = ui.commits();
    ui.click("merge-tags-confirm");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        commits + 1,
        "the retagging and the delete land in one commit"
    );
    assert_eq!(tags_page.tag_names.len(), before - 1);
}

/// A click in the Name box places the caret at the click: the next character typed lands there.
#[gpui::test]
fn a_click_in_the_name_box_places_the_caret_there(app: &mut TestAppContext) {
    let mut ui = on_tags(app);
    ui.click("settings-tags-add");
    ui.click("add-tag-name");
    ui.press("a b c d");
    let at = ui.text_point("add-tag-name", "abcd", 2);
    ui.press_at(at);
    ui.press("x");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("abxcd"));
}

/// A drag in the Name box selects what it crosses: the next character typed replaces it.
#[gpui::test]
fn a_drag_in_the_name_box_selects_what_it_crosses(app: &mut TestAppContext) {
    let mut ui = on_tags(app);
    ui.click("settings-tags-add");
    ui.click("add-tag-name");
    ui.press("a b c d");
    let (from, to) = (
        ui.text_point("add-tag-name", "abcd", 1),
        ui.text_point("add-tag-name", "abcd", 3),
    );
    ui.drag(from, to);
    ui.press("x");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("axd"));
}
