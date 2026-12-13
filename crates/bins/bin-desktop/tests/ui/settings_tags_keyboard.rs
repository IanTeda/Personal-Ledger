//! The Settings Tags page driven by keys: row selection, the add, edit and remove dialogs and
//! the merge dialog. State is read back from `Root`.

use super::common;
use bin_desktop::shell::router::SettingsTagsSnapshot;
use lib_database::Domain;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

/// Settings on the Tags page (eleven presses down the index) with focus stepped into it.
fn in_tags(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.press("j j j j j j j j j j j");
    assert_eq!(ui.settings_frame().page, "Tags");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui
}

/// The open Merge dialog's chosen `(source, target)` names, once both are chosen.
fn merge_pair(ui: &mut Harness<'_>) -> Option<(String, String)> {
    Some((ui.dialog_value("source")?, ui.dialog_value("target")?))
}

#[gpui::test]
fn slash_is_inert_on_the_page(app: &mut TestAppContext) {
    let mut ui = in_tags(app);

    ui.press("/");
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn rows_move_with_j_k_and_the_ends(app: &mut TestAppContext) {
    let mut ui = in_tags(app);

    let names = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().selected_tag.as_ref(),
        names.first()
    );
    ui.press("j");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().selected_tag.as_ref(),
        names.get(1)
    );
    ui.press("shift-g");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().selected_tag.as_ref(),
        names.last()
    );
    ui.press("g g");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().selected_tag.as_ref(),
        names.first()
    );
}

#[gpui::test]
fn n_opens_add_tag_and_escape_cancels_it(app: &mut TestAppContext) {
    let mut ui = in_tags(app);

    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddTag"));
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn enter_shows_the_selected_tags_transactions_in_one_commit(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let selected = ui
        .settings::<SettingsTagsSnapshot>()
        .selected_tag
        .expect("a sample Tag is selected");

    let before = ui.commits();
    ui.press("enter");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(ui.commits(), before + 1, "the key is one input");
    let page = ui.transactions();
    assert_eq!(page.selected, 0);
    assert!(page.filters_changed, "the list is filtered to the Tag");
    assert!(
        page.chips
            .iter()
            .any(|chip| chip.active && chip.label.contains(&selected)),
        "a chip names {selected}: {:?}",
        page.chips
    );

    // Back on Tags, the same row is still selected.
    ui.press("g s");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().selected_tag,
        Some(selected)
    );
}

#[gpui::test]
fn typing_a_name_and_pressing_enter_adds_and_selects_the_tag(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names.len();

    ui.press("n");
    ui.press("z e b r a");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("zebra"));
    ui.press("enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(tags_page.tag_names.len(), before + 1);
    assert_eq!(tags_page.selected_tag.as_deref(), Some("zebra"));
}

#[gpui::test]
fn enter_on_a_blank_name_keeps_the_dialog_open(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names.len();

    ui.press("n enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), Some("AddTag"));
    assert_eq!(tags_page.tag_names.len(), before);
}

#[gpui::test]
fn e_edits_the_selected_tag_and_enter_saves_the_new_name(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let selected = ui.settings::<SettingsTagsSnapshot>().selected_tag;

    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditTag"));
    assert_eq!(ui.dialog_value("name"), selected);
    ui.press("x");
    assert_eq!(
        ui.dialog_value("name"),
        selected.map(|name| format!("{name}x"))
    );
    ui.press("enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        tags_page.selected_tag,
        tags_page
            .tag_names
            .iter()
            .find(|n| n.ends_with('x'))
            .cloned()
    );
}

#[gpui::test]
fn x_removes_an_unused_tag_without_typing_its_name(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    // A new Tag is unused, so `enter` removes it without its name typed.
    ui.press("n z e b r a enter");
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref(),
        Some("zebra")
    );

    ui.press("x");
    assert_eq!(ui.dialog(), Some("RemoveTag"));
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some(""));
    let commits = ui.commits();
    ui.press("enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.commits(), commits + 1, "the remove lands in one commit");
    assert_eq!(tags_page.tag_names.len(), before.len() - 1);
    assert!(!tags_page.tag_names.iter().any(|name| name == "zebra"));
}

#[gpui::test]
fn a_used_tag_is_removed_only_once_its_name_is_typed(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;
    let used = "shared";
    let position = before.iter().position(|name| name == used);
    assert!(position.is_some());

    ui.press(&vec!["j"; position.unwrap_or(0)].join(" "));
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref(),
        Some(used)
    );
    ui.press("x");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("RemoveTag"));
    ui.press("s h a r e d");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some(used));
    let commits = ui.commits();
    ui.press("enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        commits + 1,
        "the untagging and the delete land in one commit"
    );
    assert!(!tags_page.tag_names.iter().any(|name| name == used));
}

#[gpui::test]
fn m_on_a_flagged_duplicate_opens_merge_with_both_tags_chosen(app: &mut TestAppContext) {
    let mut ui = in_tags(app);

    // Work Trip duplicates work-trip; they sort last.
    ui.press("shift-g");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref(),
        Some("work-trip")
    );
    ui.press("k");
    ui.press("m");
    assert_eq!(ui.dialog(), Some("MergeTags"));
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    assert!(merge_pair(&mut ui).is_some());
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn enter_in_the_merge_dialog_merges_the_duplicate_away(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names.len();

    ui.press("shift-g k m");
    let Some((source, target)) = merge_pair(&mut ui) else {
        panic!("a flagged duplicate opens Merge with both Tags chosen");
    };
    let commits = ui.commits();
    ui.press("enter");
    let tags_page = ui.settings::<SettingsTagsSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        commits + 1,
        "the retagging and the delete land in one commit"
    );
    assert_eq!(tags_page.tag_names.len(), before - 1);
    assert!(!tags_page.tag_names.contains(&source));
    assert_eq!(tags_page.selected_tag.as_ref(), Some(&target));
}

#[gpui::test]
fn question_mark_lists_the_keys_the_status_line_shows(app: &mut TestAppContext) {
    let mut ui = in_tags(app);

    ui.assert_cheat_sheet_matches_status("Settings keys");
}

#[gpui::test]
fn a_failed_write_puts_the_tags_back_with_an_error_toast(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, |fakes| fakes.fails.writes = vec![Domain::Tags]);
    ui.press("g s");
    ui.press("j j j j j j j j j j j");
    ui.press("l");
    let stored = ui.settings::<SettingsTagsSnapshot>().tag_names;

    ui.press("n z e b r a enter");
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>().tag_names.len(),
        stored.len() + 1,
        "memory runs ahead of the file until the failure is heard"
    );
    ui.settle_writes();

    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, stored);
    assert!(ui.toasts().visible.into_iter().any(|toast| {
        toast.kind == "Error"
            && toast.text == "Couldn't save the change to tags, so they are back as last saved"
    }));
}

/// A saved add is undone by the Shell's `u` and redone by `ctrl+r`, the row back under its own id
/// (#1249).
#[gpui::test]
fn u_undoes_an_added_tag_and_ctrl_r_redoes_it(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;
    ui.press("n");
    ui.press("z e b r a");
    ui.press("enter");
    let added = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert_ne!(added, before, "the add changed the page");

    ui.press("u");
    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, before);
    let status = ui.read(|shell| shell.status_message());
    assert_eq!(status.as_deref(), Some("Undid Add tag zebra"));

    ui.press("ctrl-r");
    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, added);
}

/// A removed Tag that Undo restores returns to its A-Z place, not after its siblings (#1261).
#[gpui::test]
fn u_restores_a_removed_tag_to_its_a_to_z_place(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;
    ui.press("n");
    ui.press("b z z");
    ui.press("enter");
    let with_new = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert_eq!(with_new.len(), before.len() + 1);
    for _ in 0..with_new.len() {
        if ui
            .settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref()
            == Some("bzz")
        {
            break;
        }
        ui.press("j");
    }
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref(),
        Some("bzz")
    );
    ui.press("x");
    ui.press("enter");
    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, before);

    ui.press("u");
    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, with_new);
}

fn seed_clipboard(ui: &mut Harness<'_>, text: &str) {
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
}

#[gpui::test]
fn a_pasted_name_fills_the_add_form_and_a_pasted_name_turns_remove_on(app: &mut TestAppContext) {
    let mut ui = in_tags(app);
    ui.press("n");
    seed_clipboard(&mut ui, " zebra\n");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("zebra"));
    assert!(ui.is_drawn("add-tag-name-text"));
    assert_eq!(ui.dialog(), Some("AddTag"), "a paste never submits");
    ui.press("escape");

    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;
    let position = before.iter().position(|name| name == "shared");
    ui.press(&vec!["j"; position.unwrap_or(0)].join(" "));
    ui.press("x");
    assert_eq!(ui.dialog(), Some("RemoveTag"));
    seed_clipboard(&mut ui, "share");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    seed_clipboard(&mut ui, "d");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some("shared"));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
    assert!(ui.is_drawn("remove-tag-confirm-input-text"));
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn the_keys_for_what_is_not_built_open_the_not_yet_built_dialog_titled_with_the_command(
    app: &mut TestAppContext,
) {
    for (key, title) in [("a", "tags deactivate"), ("r", "tags reactivate")] {
        let mut ui = in_tags(app);

        ui.press(key);

        assert_eq!(ui.dialog(), Some("NotYetBuilt"), "{key}");
        assert_eq!(ui.dialog_value("title").as_deref(), Some(title), "{key}");
        ui.press("escape");
        assert_eq!(ui.dialog(), None, "{key}");
    }
}

/// Settings on the Tags page of a new Ledger file, with an Assistant named "Claude Code" kept, and
/// the server's end of the channel its writes reach the Shell on.
#[expect(
    clippy::expect_used,
    reason = "a test whose Ledger file didn't open can't run"
)]
fn in_a_ledger_files_tags<'a>(
    app: &'a mut TestAppContext,
    dir: &std::path::Path,
) -> (Harness<'a>, common::AssistantFakes, std::path::PathBuf) {
    let fakes = common::AssistantFakes::install(app, &["Claude Code"], false);
    let config = common::new_ledger(&dir.join("ledger.pldb"));
    let started = bin_desktop::start_on(
        &config,
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
    let mut ui = Harness::starting(
        app,
        started,
        bin_desktop::persistence::PersistedState::default(),
    );
    ui.press("g s");
    ui.press("j j j j j j j j j j j");
    assert_eq!(ui.settings_frame().page, "Tags");
    ui.press("l");
    let path = ui.ledger_path().expect("a Ledger file is open");
    (ui, fakes, path)
}

/// Sends `add_tag` for `name` as the MCP server does, on the Ledger file `ledger`, and lets the
/// Shell run it; the answer it sent back.
#[expect(
    clippy::expect_used,
    clippy::unwrap_in_result,
    reason = "a call the Shell never answered fails the test; the answer is the call's own Result"
)]
fn assistant_adds(
    ui: &mut Harness<'_>,
    fakes: &common::AssistantFakes,
    ledger: std::path::PathBuf,
    name: &str,
) -> lib_viper::assistant::WriteAnswer {
    let (call, mut answer) = lib_mcp::WriteCall::new(
        "add_tag",
        serde_json::json!({ "name": name }),
        ledger,
        "Claude Code",
    );
    assert!(
        fakes.writes.try_send(call).is_ok(),
        "the channel has room for the call"
    );
    ui.cx.run_until_parked();
    answer.try_recv().expect("the Shell answered the call")
}

/// An Assistant's `add_tag` runs as one input on the Open Ledger (ADR-0074): the Tags page repaints
/// with the Tag, an Info Toast names the Assistant, and it is one History entry `u` undoes, labelled
/// for the Assistant, which cleared the Redo the user had (ADR-0075).
#[gpui::test]
fn an_assistants_add_repaints_the_page_toasts_and_u_undoes_it(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut ui, fakes, path) = in_a_ledger_files_tags(app, dir.path());
    ui.press("n z e b r a enter");
    ui.press("u");
    assert!(
        !ui.settings::<SettingsTagsSnapshot>()
            .tag_names
            .contains(&"zebra".to_string())
    );

    let answer = assistant_adds(&mut ui, &fakes, path, "holiday");

    let Ok(row) = answer else {
        panic!("the add is written: {answer:?}");
    };
    assert_eq!(row["name"], serde_json::json!("holiday"));
    assert_eq!(row["changed"], serde_json::json!(true));
    let names = ui.settings::<SettingsTagsSnapshot>().tag_names;
    assert!(names.contains(&"holiday".to_string()), "{names:?}");
    assert!(
        ui.toast_texts()
            .contains(&"Claude Code added Tag holiday".to_string()),
        "{:?}",
        ui.toast_texts()
    );

    ui.press("ctrl-r");
    assert!(
        !ui.settings::<SettingsTagsSnapshot>()
            .tag_names
            .contains(&"zebra".to_string()),
        "the Assistant's change cleared Redo"
    );
    ui.press("u");
    assert!(
        !ui.settings::<SettingsTagsSnapshot>()
            .tag_names
            .contains(&"holiday".to_string())
    );
    let status = ui.read(|shell| shell.status_message());
    assert_eq!(
        status.as_deref(),
        Some("Undid Claude Code added Tag holiday")
    );
}

/// A call for a Ledger file other than the one open is refused, and nothing is written.
#[gpui::test]
fn an_assistants_add_for_another_ledger_is_refused(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut ui, fakes, _path) = in_a_ledger_files_tags(app, dir.path());
    let before = ui.settings::<SettingsTagsSnapshot>().tag_names;

    let answer = assistant_adds(&mut ui, &fakes, dir.path().join("other.pldb"), "holiday");

    assert_eq!(
        answer,
        Err(lib_viper::assistant::ToolFailure::LedgerChanged)
    );
    assert_eq!(ui.settings::<SettingsTagsSnapshot>().tag_names, before);
}
