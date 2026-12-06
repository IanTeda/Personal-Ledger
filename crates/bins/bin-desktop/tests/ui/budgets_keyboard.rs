//! The Budgets page driven by keys: tabs, the period and range navs, row selection, the Plan grid
//! and its cell editor, and the detail, limit, stop, fill, switcher and new-budget dialogs. State
//! is read back from `Root`.

use super::common;
use lib_database::Domain;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

fn on_budgets(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g b");
    assert_eq!(ui.noun(), Noun::Budgets);
    ui
}

#[gpui::test]
fn opens_on_progress_for_the_current_month(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    let page = ui.budgets();
    assert_eq!(page.tab, "Progress");
    assert_eq!(page.budget, "Personal spending");
    assert_eq!(page.period, (2026, 6));
    assert_eq!(page.rows.len(), 10);
    assert_eq!(page.rows[0].category, "Food");
    assert!(page.rows[0].is_parent);
    assert_eq!(page.selected, 0);
    assert_eq!(page.dialog, None);
}

#[gpui::test]
fn digits_pick_the_tab(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2");
    assert_eq!(ui.budgets().tab, "Plan");
    ui.press("3");
    assert_eq!(ui.budgets().tab, "History");
    ui.press("1");
    assert_eq!(ui.budgets().tab, "Progress");
}

#[gpui::test]
fn brackets_step_the_period_and_reset_the_selection(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("j j");
    ui.press("]");
    let page = ui.budgets();
    assert_eq!(page.period, (2026, 7));
    assert_eq!(page.selected, 0);
    ui.press("[ [");
    assert_eq!(ui.budgets().period, (2026, 5));
}

#[gpui::test]
fn j_k_g_and_capital_g_move_the_selection(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("j j");
    assert_eq!(ui.budgets().selected, 2);
    ui.press("k");
    assert_eq!(ui.budgets().selected, 1);
    ui.press("shift-g");
    assert_eq!(ui.budgets().selected, 9);
    ui.press("g g");
    assert_eq!(ui.budgets().selected, 0);
}

#[gpui::test]
fn enter_opens_the_category_detail_and_escape_closes_it(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("j enter");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Detail"));
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn the_detail_transactions_key_shows_the_category_s_transactions_in_one_commit(
    app: &mut TestAppContext,
) {
    let mut ui = on_budgets(app);
    ui.press("j enter");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Detail"));

    let before = ui.commits();
    ui.press("t");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(ui.budgets().dialog, None, "the hand-off closes the detail");
    let page = ui.transactions();
    assert_eq!(page.selected, 0);
    assert!(page.filters_changed, "the list is filtered to the Category");
    assert!(
        page.chips
            .iter()
            .any(|chip| chip.active && chip.label.starts_with("category")),
        "the Category chip is active: {:?}",
        page.chips
    );
    assert_eq!(ui.commits(), before + 1, "the key is one input");
}

#[gpui::test]
fn the_detail_edit_key_opens_the_limit_dialog(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("j enter e");
    let page = ui.budgets();
    assert_eq!(page.dialog.as_deref(), Some("EditLimit"));
    assert!(page.limit_amount.is_some());
}

#[gpui::test]
fn e_edits_a_leaf_row_but_not_a_parents_rollup(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("e");
    assert_eq!(ui.budgets().dialog, None);
    ui.press("j e");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("EditLimit"));
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn s_opens_stop_budgeting_for_the_leaf_under_the_cursor(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("j s");
    let page = ui.budgets();
    assert_eq!(page.dialog.as_deref(), Some("Stop"));
    assert!(page.stop_category.is_some());
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn capital_b_opens_the_switcher_listing_the_budgets(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("shift-b");
    let page = ui.budgets();
    assert_eq!(page.dialog.as_deref(), Some("Switcher"));
    let names = page.switcher_names.expect("the switcher is open");
    assert!(names.contains(&"Personal spending".to_string()));
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn n_opens_the_new_budget_dialog_and_typing_fills_its_name(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("n");
    let page = ui.budgets();
    assert_eq!(page.dialog.as_deref(), Some("Budget"));
    assert_eq!(page.budget_name.as_deref(), Some(""));
    ui.press("t r i p");
    assert_eq!(ui.budgets().budget_name.as_deref(), Some("trip"));
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn plan_keys_move_the_cursor_and_step_the_range(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2");
    assert_eq!(ui.budgets().plan_start, (2026, 4));
    ui.press("l l j");
    assert_eq!(ui.budgets().plan_cursor, (1, 2));
    ui.press("h");
    assert_eq!(ui.budgets().plan_cursor, (1, 1));
    ui.press("]");
    assert_eq!(ui.budgets().plan_start, (2026, 5));
    ui.press("[ [");
    assert_eq!(ui.budgets().plan_start, (2026, 3));
}

#[gpui::test]
fn plan_i_edits_an_open_month_and_escape_abandons_it(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    // The range opens two months back, so column 2 is the current month.
    ui.press("2 j l l i");
    assert_eq!(mode(&mut ui), InputMode::Insert);
    ui.press("9 0 0");
    assert_eq!(ui.budgets().plan_edit.as_deref(), Some("900"));
    ui.press("escape");
    let page = ui.budgets();
    assert_eq!(page.plan_edit, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn plan_f_opens_fill_and_escape_closes_it(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2 f");
    let page = ui.budgets();
    assert_eq!(page.dialog.as_deref(), Some("Fill"));
    assert_eq!(page.fill_source.as_deref(), Some("PreviousMonth"));
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn history_brackets_step_the_range(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("3");
    assert_eq!(ui.budgets().history_end, (2026, 6));
    ui.press("[");
    assert_eq!(ui.budgets().history_end, (2026, 5));
    ui.press("]");
    assert_eq!(ui.budgets().history_end, (2026, 6));
}

#[gpui::test]
fn plan_enter_commits_the_edit_and_returns_to_normal(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2 j l l i 9 0 0 enter");
    assert_eq!(ui.budgets().plan_edit, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn the_switcher_selection_follows_j_and_k(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("shift-b");
    let names = ui.budgets().switcher_names.expect("the switcher is open");
    if names.len() > 1 {
        let start = ui
            .budgets()
            .switcher_selected
            .expect("the switcher is open");
        ui.press("j");
        assert_ne!(ui.budgets().switcher_selected, Some(start));
    }
}

/// `j` and `k` are the Dialog keymap's list step, which the Switcher hands its search while `/`
/// has given it the keys.
#[gpui::test]
fn j_and_k_type_into_the_switcher_search(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("shift-b");
    let selected = ui.budgets().switcher_selected;

    ui.press("/ j k");

    assert_eq!(ui.dialog_value("Search").as_deref(), Some("jk"));
    assert_eq!(
        ui.budgets().switcher_selected,
        selected,
        "the search, not a step"
    );
}

#[gpui::test]
fn tab_steps_the_tabs_and_shift_tab_leaves_the_page(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("tab");
    assert_eq!(ui.budgets().tab, "Plan");
    ui.press("tab");
    assert_eq!(ui.budgets().tab, "History");
    ui.press("tab");
    assert_eq!(ui.budgets().tab, "Progress");
    ui.press("shift-tab");
    assert_eq!(ui.budgets().tab, "Progress");
    assert_ne!(
        ui.read(|shell| shell.nav().focus()),
        bin_desktop::navigation::nav::FocusZone::View
    );
}

#[gpui::test]
fn plan_tab_saves_the_cell_and_edits_the_next_month(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2 j l l i 9 0 0 tab");
    let page = ui.budgets();
    assert_eq!(page.plan_cursor, (1, 3));
    assert!(page.plan_edit.is_some());
    assert_eq!(mode(&mut ui), InputMode::Insert);
    ui.press("escape");
    assert_eq!(ui.budgets().plan_edit, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn an_insert_the_page_did_not_ask_for_leaves_its_keys_alone(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("a");
    assert_eq!(mode(&mut ui), InputMode::Insert);
    ui.press("tab 2");
    assert_eq!(ui.budgets().tab, "Progress");
    ui.press("escape");
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

/// The Budget names the Switcher lists, closing it again.
fn budget_names(ui: &mut Harness<'_>) -> Vec<String> {
    ui.press("shift-b");
    let names = ui.budgets().switcher_names.unwrap_or_default();
    ui.press("escape");
    names
}

#[gpui::test]
fn a_failed_budgets_write_puts_the_budgets_back_with_an_error_toast(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, |fakes| fakes.fails.writes = vec![Domain::Budgets]);
    ui.press("g b");
    let stored = budget_names(&mut ui);

    ui.press("n t r i p enter");
    assert_eq!(ui.budgets().dialog, None, "the New budget Dialog confirmed");
    assert!(
        budget_names(&mut ui).contains(&"trip".to_string()),
        "memory runs ahead of the file until the failure is heard"
    );

    ui.settle_writes();

    assert_eq!(budget_names(&mut ui), stored);
    assert!(ui.toasts().visible.into_iter().any(|toast| {
        toast.kind == "Error"
            && toast.text == "Couldn't save the change to budgets, so they are back as last saved"
    }));
}

#[gpui::test]
fn question_mark_lists_each_tabs_keys_the_status_line_shows(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.assert_cheat_sheet_matches_status("Budgets keys");

    for (key, tab) in [("2", "Plan"), ("3", "History")] {
        ui.press("escape");
        ui.press(key);
        assert_eq!(ui.budgets().tab, tab);
        ui.assert_cheat_sheet_matches_status("Budgets keys");
    }
}

#[gpui::test]
fn x_on_history_exports_the_table_to_the_file_chosen(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    let folder = tempfile::tempdir().expect("a temp folder");
    let path = folder.path().join("history.csv");
    ui.press("3");

    ui.press("x");
    ui.answer_save_dialog(Some(path.clone()));

    let csv = std::fs::read_to_string(&path).expect("the export wrote the file");
    assert!(csv.starts_with("Category,"), "a header row: {csv}");
    assert!(csv.lines().count() > 1, "a row per Category: {csv}");
    let shown = path.display().to_string();
    assert!(
        ui.toasts()
            .visible
            .into_iter()
            .any(|toast| { toast.kind == "Success" && toast.text.contains(&shown) })
    );
}

#[gpui::test]
fn a_cancelled_export_writes_nothing_and_raises_no_toast(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("3");

    ui.press("x");
    ui.answer_save_dialog(None);

    assert!(ui.toasts().visible.is_empty());
}

#[gpui::test]
fn a_new_month_moves_the_months_on_that_sat_on_the_old_one(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    assert_eq!(ui.budgets().period, (2026, 6));
    assert_eq!(ui.budgets().plan_start, (2026, 4));
    assert_eq!(ui.budgets().history_end, (2026, 6));

    ui.turn_date_to(lib_core::Date::ymd(2026, 7, 1));

    let page = ui.budgets();
    assert_eq!(page.period, (2026, 7), "Progress follows the month");
    assert_eq!(page.plan_start, (2026, 5), "the Plan's range moves on");
    assert_eq!(page.history_end, (2026, 7), "History ends on the new month");
}

#[gpui::test]
fn a_new_month_leaves_a_month_stepped_to_where_it_is(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("[");
    assert_eq!(ui.budgets().period, (2026, 5));

    ui.turn_date_to(lib_core::Date::ymd(2026, 7, 1));

    assert_eq!(ui.budgets().period, (2026, 5));
}

#[gpui::test]
fn the_limit_dialog_takes_only_digits_and_one_point_and_enter_saves_with_a_toast(
    app: &mut TestAppContext,
) {
    let mut ui = on_budgets(app);
    ui.press("j e");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("EditLimit"));
    let prefilled = ui.budgets().limit_amount.unwrap_or_default().len();
    for _ in 0..prefilled {
        ui.press("backspace");
    }
    assert_eq!(ui.budgets().limit_amount.as_deref(), Some(""));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));

    ui.press("x 7 . 5 . 0 0");
    assert_eq!(ui.budgets().limit_amount.as_deref(), Some("7.500"));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));

    let before = ui.commits();
    ui.press("enter");

    assert_eq!(
        ui.budgets().dialog,
        None,
        "a saved amount closes the Dialog"
    );
    assert_eq!(ui.commits(), before + 1, "the key is one input");
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.starts_with("Saved the budget for")),
        "the Dialog raised its own Toast: {:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_limit_dialog_tab_walks_the_fields_and_the_arrows_step_the_segments(
    app: &mut TestAppContext,
) {
    let mut ui = on_budgets(app);
    ui.press("j e");

    // Amount, Starting, Applies to, Rollover: the arrows step only the segmented controls.
    ui.press("tab tab right");
    ui.press("tab left");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("EditLimit"));
    ui.press("shift-tab shift-tab shift-tab");
    ui.press("1");
    assert!(
        ui.budgets().limit_amount.unwrap_or_default().ends_with('1'),
        "shift-tab came back to the Amount"
    );
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

#[gpui::test]
fn the_stop_dialog_picks_the_month_and_enter_stops_the_category(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("j s");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Stop"));

    ui.press("j k");
    let before = ui.commits();
    ui.press("enter");

    assert_eq!(ui.budgets().dialog, None);
    assert_eq!(ui.commits(), before + 1, "the key is one input");
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.starts_with("Stopped budgeting")),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_fill_dialog_j_and_k_pick_the_source(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("2 f");
    assert_eq!(ui.budgets().fill_source.as_deref(), Some("PreviousMonth"));

    ui.press("j");
    assert_eq!(ui.budgets().fill_source.as_deref(), Some("Average"));
    ui.press("j");
    assert_eq!(ui.budgets().fill_source.as_deref(), Some("Average"));
    ui.press("k");
    assert_eq!(ui.budgets().fill_source.as_deref(), Some("PreviousMonth"));
}

#[gpui::test]
fn the_new_budget_dialog_creates_the_budget_and_shows_it(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("n");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));

    // Name, then Tab through the Unit, the Accounts and Start from, and back.
    ui.press("t r i p tab tab tab tab");
    assert_eq!(ui.budgets().budget_name.as_deref(), Some("trip"));
    ui.press("backspace");
    assert_eq!(
        ui.budgets().budget_name.as_deref(),
        Some("tri"),
        "tab came back to the Name"
    );
    ui.press("p enter");

    let page = ui.budgets();
    assert_eq!(page.dialog, None);
    assert_eq!(page.budget, "trip", "the new Budget is on show");
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text == "Created the budget trip"),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_new_budget_dialog_refuses_a_name_another_budget_has(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("n");

    ui.press("shift-p e r s o n a l space s p e n d i n g enter");

    assert_eq!(
        ui.budgets().dialog.as_deref(),
        Some("Budget"),
        "a taken name stays on the form"
    );
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
}

/// Manage budgets has no key of its own, so it opens by its command.
fn open_manage(ui: &mut Harness<'_>) {
    ui.press(": b u d g e t s space m a n a g e enter");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Manage"));
}

/// The rows Manage budgets lists, as `(name, is default, is archived)`.
fn manage_rows(ui: &mut Harness<'_>) -> Vec<(String, bool, bool)> {
    ui.budgets().manage_rows.unwrap_or_default()
}

#[gpui::test]
fn the_manage_command_opens_manage_budgets_on_the_budget_shown_and_escape_closes_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_budgets(app);

    open_manage(&mut ui);
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    assert_eq!(
        manage_rows(&mut ui),
        [
            ("Personal spending".to_string(), true, false),
            ("Joint household".to_string(), false, false),
        ]
    );
    assert_eq!(ui.budgets().manage_selected, Some(0));
    ui.press("escape");
    assert_eq!(ui.budgets().dialog, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn x_archives_the_selected_budget_and_a_second_x_restores_it(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    open_manage(&mut ui);

    ui.press("j x");
    assert_eq!(
        manage_rows(&mut ui)[1],
        ("Joint household".to_string(), false, true)
    );
    assert_eq!(ui.budgets().manage_error, None);
    assert_eq!(
        ui.budgets().dialog.as_deref(),
        Some("Manage"),
        "Manage stays open on the refreshed rows"
    );

    ui.press("x");
    assert_eq!(
        manage_rows(&mut ui)[1],
        ("Joint household".to_string(), false, false)
    );
}

#[gpui::test]
fn star_makes_the_selected_budget_the_default(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    open_manage(&mut ui);

    ui.press("j *");
    assert_eq!(
        manage_rows(&mut ui),
        [
            ("Personal spending".to_string(), false, false),
            ("Joint household".to_string(), true, false),
        ]
    );
    assert_eq!(ui.budgets().manage_error, None);
}

#[gpui::test]
fn archiving_the_default_is_refused_until_another_budget_is_the_default(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    open_manage(&mut ui);

    ui.press("x");
    assert_eq!(
        ui.budgets().manage_error.as_deref(),
        Some("The default budget can't be archived. Set another default first.")
    );
    assert!(!manage_rows(&mut ui)[0].2, "the default stays active");

    ui.press("j *");
    assert_eq!(ui.budgets().manage_error, None, "the next action clears it");
    ui.press("k x");
    assert!(
        manage_rows(&mut ui).contains(&("Personal spending".to_string(), false, true)),
        "the old default can now archive"
    );
}

#[gpui::test]
fn j_and_k_move_the_manage_cursor(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    open_manage(&mut ui);

    ui.press("j");
    assert_eq!(ui.budgets().manage_selected, Some(1));
    ui.press("k");
    assert_eq!(ui.budgets().manage_selected, Some(0));
}

/// A saved limit is undone by the Shell's `u` and redone by `ctrl+r`, the Budget back as it was
/// stored, chains and all (#1248).
#[gpui::test]
fn u_undoes_a_saved_limit_and_ctrl_r_saves_it_again(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    let stored =
        |ui: &mut Harness<'_>| ui.stores(|stores| stores.budgets.borrow().budgets().budgets());
    let before = stored(&mut ui);
    ui.press("j e");
    let prefilled = ui.budgets().limit_amount.unwrap_or_default().len();
    for _ in 0..prefilled {
        ui.press("backspace");
    }
    ui.press("7 5");
    ui.press("enter");
    let saved = stored(&mut ui);
    assert_ne!(saved, before, "the limit changed");

    ui.press("u");
    assert_eq!(stored(&mut ui), before);
    let status = ui.read(|shell| shell.status_message());
    assert!(
        status.is_some_and(|status| status.starts_with("Undid Set the budget for")),
        "the status line says what was undone"
    );

    ui.press("ctrl-r");
    assert_eq!(stored(&mut ui), saved);
}

/// A new Budget is undone by the Shell's `u` and redone by `ctrl+r` under its own id (#1253).
#[gpui::test]
fn u_undoes_a_new_budget_and_ctrl_r_creates_it_again(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    let stored =
        |ui: &mut Harness<'_>| ui.stores(|stores| stores.budgets.borrow().budgets().budgets());
    let before = stored(&mut ui);
    ui.press("n");
    ui.press("t r i p enter");
    let created = stored(&mut ui);
    assert_eq!(created.len(), before.len() + 1, "the Budget was created");

    ui.press("u");
    assert_eq!(stored(&mut ui), before);
    assert!(!budget_names(&mut ui).contains(&"trip".to_string()));

    ui.press("ctrl-r");
    assert_eq!(stored(&mut ui), created);
    assert!(budget_names(&mut ui).contains(&"trip".to_string()));
}

#[gpui::test]
fn a_pasted_limit_amount_keeps_only_digits_and_one_point_and_is_drawn(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("j e");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("EditLimit"));
    ui.press("ctrl-a backspace");
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("1,234.5x".to_string()));
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("amount").as_deref(), Some("1234.5"));
    assert!(ui.is_drawn("budgets-limit-amount-text"));
}

#[gpui::test]
fn a_pasted_budget_name_is_drawn_in_the_new_budget_dialog(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("n");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Budget"));
    ui.cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        " Trip to Perth\n".to_string(),
    ));
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Trip to Perth"));
    assert!(ui.is_drawn("budgets-new-name-text"));
    assert_eq!(
        ui.budgets().dialog.as_deref(),
        Some("Budget"),
        "a pasted newline never submits"
    );
}

#[gpui::test]
fn a_pasted_switcher_search_narrows_the_list_and_is_drawn(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);
    ui.press("shift-b");
    ui.press("/");
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("pers".to_string()));
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("Search").as_deref(), Some("pers"));
    assert!(ui.is_drawn("budgets-switcher-search-text"));
    let names = ui.budgets().switcher_names.expect("the switcher is open");
    assert!(
        names
            .iter()
            .all(|name| name.to_lowercase().contains("pers"))
    );
}

#[gpui::test]
fn a_paste_into_an_open_plan_cell_replaces_its_selected_amount_and_enter_saves_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_budgets(app);
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("1,234.5x".to_string()));

    ui.press("2 j l l i");
    let opened = ui.budgets();
    let draft = opened.plan_edit.clone().expect("the cell is open");
    assert_eq!(
        opened.plan_selection,
        (!draft.is_empty()).then_some(0..draft.len()),
        "the prefilled amount starts selected"
    );
    ui.press("ctrl-v");
    let pasted = ui.budgets();
    assert_eq!(pasted.plan_edit.as_deref(), Some("1234.5"));
    assert_eq!(pasted.plan_caret, 6);
    ui.press("enter");
    assert_eq!(ui.budgets().plan_edit, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn the_arrows_move_the_caret_inside_an_open_plan_cell(app: &mut TestAppContext) {
    let mut ui = on_budgets(app);

    ui.press("2 j l l i 9 0 0 left left");
    let moved = ui.budgets();
    assert_eq!(moved.plan_caret, 1);
    assert_eq!(moved.plan_selection, None);
    ui.press("5");
    assert_eq!(ui.budgets().plan_edit.as_deref(), Some("9500"));
    ui.press("right shift-right");
    assert_eq!(ui.budgets().plan_selection, Some(3..4));
}
