//! The Settings Categories page driven by keys: row movement, the add, edit and delete dialogs,
//! and Esc closing each without a write. State is read back from `Root`.

use super::common;
use bin_desktop::shell::router::SettingsCategoriesSnapshot;
use lib_database::Domain;

use bin_desktop::navigation::nav::InputMode;
use common::Harness;
use gpui::TestAppContext;

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

/// Settings on the Categories page (ten presses down the index) with focus stepped into it.
fn in_categories(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.press("j j j j j j j j j j");
    assert_eq!(ui.settings_frame().page, "Categories");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui
}

#[gpui::test]
fn rows_move_with_j_k_and_the_ends(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category,
        None
    );

    ui.press("j");
    let first = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_category;
    assert!(first.is_some());
    ui.press("j");
    let second = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_category;
    assert_ne!(first, second);
    ui.press("k");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category,
        first
    );
    ui.press("shift-g");
    // Salary is the last row: the Income tree sits below the Expense one, A-Z.
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Salary")
    );
    ui.press("g g");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category,
        first
    );
}

#[gpui::test]
fn n_opens_add_category_and_escape_cancels_it(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_names;

    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    assert_eq!(mode(&mut ui), InputMode::Dialog);
    ui.press("p e t s");
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        before
    );
}

#[gpui::test]
fn typing_a_name_and_pressing_enter_adds_the_category(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui
        .settings::<SettingsCategoriesSnapshot>()
        .category_names
        .len();

    ui.press("n");
    ui.press("p e t s");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("pets"));
    ui.press("enter");
    let categories_page = ui.settings::<SettingsCategoriesSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(categories_page.category_names.len(), before + 1);
    assert!(
        categories_page
            .category_names
            .iter()
            .any(|name| name == "pets")
    );
}

#[gpui::test]
fn a_failed_write_puts_the_categories_back_with_an_error_toast(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, |fakes| fakes.fails.writes = vec![Domain::Categories]);
    ui.press("g s");
    ui.press("j j j j j j j j j j");
    ui.press("l");
    let stored = ui.settings::<SettingsCategoriesSnapshot>().category_names;

    ui.press("n p e t s enter");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .category_names
            .len(),
        stored.len() + 1,
        "memory runs ahead of the file until the failure is heard"
    );
    ui.settle_writes();

    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        stored
    );
    assert!(ui.toasts().visible.into_iter().any(|toast| {
        toast.kind == "Error"
            && toast.text
                == "Couldn't save the change to categories, so they are back as last saved"
    }));
}

#[gpui::test]
fn shift_n_opens_add_under_the_selected_row(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    // Housing is the fifth row (A-Z) and a top-level Category, so it can take a sub-category.
    ui.press("j j j j j shift-n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    assert_eq!(ui.dialog_value("parent").as_deref(), Some("Housing"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn n_opens_a_top_level_add_with_no_parent(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    ui.press("j n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    assert_eq!(ui.dialog_value("parent"), None);
    ui.press("escape");
}

#[gpui::test]
fn enter_on_a_blank_name_keeps_the_add_dialog_open(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui
        .settings::<SettingsCategoriesSnapshot>()
        .category_names
        .len();

    ui.press("n enter");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .category_names
            .len(),
        before
    );
}

#[gpui::test]
fn e_edits_the_selected_category_and_enter_saves_the_new_name(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    // The first row is Housing, a parent; renaming it leaves its children where they are.
    ui.press("j e");
    assert_eq!(ui.dialog(), Some("EditCategory"));
    let selected = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_category;
    assert_eq!(ui.dialog_value("name"), selected);
    ui.press("x");
    ui.press("enter");
    let categories_page = ui.settings::<SettingsCategoriesSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        categories_page.selected_category,
        selected.map(|name| format!("{name}x"))
    );
    assert!(
        categories_page
            .category_names
            .iter()
            .any(|name| name.ends_with('x'))
    );
}

#[gpui::test]
fn escape_closes_the_edit_dialog_without_renaming(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_names;

    ui.press("j e x");
    assert_eq!(ui.dialog(), Some("EditCategory"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        before
    );
}

#[gpui::test]
fn d_on_a_parent_is_refused_and_a_leaf_opens_the_delete_dialog(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    ui.press("j j j j j d");
    let page = ui.settings_frame();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        page.status_message.as_deref(),
        Some("delete or move its children first")
    );
    // Right opens Housing and lands on its first child, Rent, a leaf.
    ui.press("right");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Rent")
    );
    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeleteCategory"));
    assert_eq!(mode(&mut ui), InputMode::Dialog);
}

#[gpui::test]
fn escape_closes_the_delete_dialog_without_removing(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_names;

    ui.press("j right d");
    assert_eq!(ui.dialog(), Some("DeleteCategory"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        before
    );
}

#[gpui::test]
fn typing_the_exact_name_and_pressing_enter_removes_the_leaf(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    // Rent is used by splits, so they move to Uncategorised: the count can stay level, so the
    // check is on the name.
    ui.press("j j j j j right d");
    // The delete confirm is gated on the exact, case-sensitive name, so enter does nothing yet.
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("DeleteCategory"));
    ui.press("shift-r e n t");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some("Rent"));
    let commits = ui.commits();
    ui.press("enter");
    let categories_page = ui.settings::<SettingsCategoriesSnapshot>();
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        commits + 1,
        "the re-pointing and the delete land in one commit"
    );
    assert!(
        !categories_page
            .category_names
            .iter()
            .any(|name| name == "Rent")
    );
}

#[gpui::test]
fn left_climbs_from_a_nested_row_to_its_parent_and_keeps_the_page_focused(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);
    // Rent is the first nested row, under the open Housing parent.
    for _ in 0..10 {
        if ui
            .settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref()
            == Some("Rent")
        {
            break;
        }
        ui.press("j");
    }
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Rent")
    );

    ui.press("left");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Housing")
    );
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn the_edit_type_change_is_held_until_enter_and_dropped_by_escape(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_types;

    // The last row but one is Interest, a top-level Income no Budget or Bill Plan uses, so its type can
    // change.
    ui.press("shift-g k");
    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditCategory"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Interest"));
    ui.click("edit-type-expense");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_types,
        before
    );
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_types,
        before
    );

    ui.press("e");
    ui.click("edit-type-expense");
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_ne!(
        ui.settings::<SettingsCategoriesSnapshot>().category_types,
        before
    );
}

#[gpui::test]
fn a_blocked_type_shows_its_notice_on_pick_and_enter_is_refused_with_the_same_text(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_types;

    // The fifth row is Housing, whose Rent the sample Budgets and Bill Plans use.
    ui.press("j j j j j e");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Housing"));
    let opened = ui.dialog_value("notice").unwrap_or_default();
    assert!(!opened.contains("can't become"), "{opened}");

    ui.click("edit-type-income");
    let notice = ui.dialog_value("notice").expect("a notice");
    assert!(
        notice.starts_with("Housing can't become Income: ")
            && notice.ends_with(" use its Categories."),
        "{notice}"
    );

    ui.press("enter");
    assert_eq!(ui.dialog(), Some("EditCategory"), "the Dialog stays open");
    assert_eq!(ui.dialog_value("error"), Some(notice));
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_types,
        before
    );

    ui.press("escape");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_types,
        before
    );
}

#[gpui::test]
fn the_edit_dialog_hides_parents_that_would_nest_the_subtree_past_three_levels(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);

    // Housing (height 2) can't go under Transport; its Utilities (height 1) can.
    ui.press("j j j j j e");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Housing"));
    let parents = ui.dialog_value("parents").expect("the offered parents");
    assert!(!parents.split(',').any(|name| name == "Transport"));
    ui.press("escape");

    ui.press("j j e");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Utilities"));
    let parents = ui.dialog_value("parents").expect("the offered parents");
    assert!(parents.split(',').any(|name| name == "Transport"));
}

#[gpui::test]
fn question_mark_lists_the_keys_the_status_line_shows(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    ui.assert_cheat_sheet_matches_status("Settings keys");
}

/// Woolworths' Default category, as its Edit Dialog on the Payees page shows it. Settings is on
/// Categories, two above Payees, and goes back there.
fn woolworths_default(ui: &mut Harness<'_>) -> Option<String> {
    ui.press("g s");
    ui.press("j j enter");
    assert_eq!(ui.settings_frame().page, "Payees");
    ui.click(&format!(
        "settings-payees-edit-{}",
        lib_core::PayeeId::seed(1)
    ));
    let category = ui.dialog_value("category");
    ui.press("escape");
    ui.press("g s");
    ui.press("k k");
    assert_eq!(ui.settings_frame().page, "Categories");
    ui.press("l");
    category
}

#[gpui::test]
fn a_delete_lands_in_one_commit_and_clears_its_payees_default(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    assert_eq!(woolworths_default(&mut ui).as_deref(), Some("Groceries"));
    for _ in 0..10 {
        if ui
            .settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref()
            == Some("Groceries")
        {
            break;
        }
        ui.press("j");
    }
    ui.press("d");
    ui.press("shift-g r o c e r i e s");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some("Groceries"));

    let before = ui.commits();
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        before + 1,
        "the delete and its re-pointing in one commit"
    );
    assert!(
        !ui.settings::<SettingsCategoriesSnapshot>()
            .category_names
            .iter()
            .any(|name| name == "Groceries")
    );
    assert_ne!(woolworths_default(&mut ui).as_deref(), Some("Groceries"));
}

#[gpui::test]
fn tab_reaches_the_parent_select_and_down_picks_a_parent_whose_type_it_takes(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);

    ui.press("n tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Parent"));
    assert_eq!(ui.dialog_value("parent"), None);
    ui.press("down");
    assert_eq!(ui.dialog_value("parent").as_deref(), Some("Food"));
    // Interest is the first Income parent the list offers.
    for _ in 0..12 {
        if ui.dialog_value("parent").as_deref() == Some("Interest") {
            break;
        }
        ui.press("down");
    }
    assert_eq!(ui.dialog_value("type").as_deref(), Some("Income"));
    ui.press("escape");
}

/// A Progress row of the Budgets page for `category`.
fn budget_row(
    ui: &mut Harness<'_>,
    category: &str,
) -> Option<bin_desktop::shell::router::BudgetRowSnapshot> {
    ui.budgets()
        .rows
        .into_iter()
        .find(|row| row.category == category)
}

#[gpui::test]
fn adding_a_child_under_a_budgeted_leaf_warns_then_stops_its_budget(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    for _ in 0..12 {
        if ui
            .settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref()
            == Some("Transport")
        {
            break;
        }
        ui.press("j");
    }

    ui.press("shift-n");
    let notice = ui.dialog_value("notice").expect("a notice");
    assert!(
        notice.starts_with("Transport' budget stops from"),
        "{notice}"
    );
    ui.press("f u e l");
    let commits = ui.commits();
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.commits(),
        commits + 1,
        "the Category and its Stop in one commit"
    );
    ui.press("g b");
    let after = budget_row(&mut ui, "Transport");
    assert!(!after.as_ref().is_some_and(|row| row.budgeted), "{after:?}");
}

#[gpui::test]
fn a_parent_that_already_has_children_shows_no_stop_notice(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    // Housing already has children.
    ui.press("j j j j j shift-n");
    assert_eq!(ui.dialog_value("parent").as_deref(), Some("Housing"));
    assert!(
        !ui.dialog_value("notice")
            .expect("a notice")
            .contains("stops from")
    );
    ui.press("escape");
}

#[gpui::test]
fn adding_a_child_under_an_unbudgeted_leaf_shows_no_notice_and_stops_nothing(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);
    let budgets = ui.budgets().rows;
    // Salary is an Income leaf, so no Budget holds an amount for it.
    for _ in 0..12 {
        if ui
            .settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref()
            == Some("Salary")
        {
            break;
        }
        ui.press("j");
    }

    ui.press("shift-n");
    assert_eq!(ui.dialog_value("parent").as_deref(), Some("Salary"));
    assert!(
        !ui.dialog_value("notice")
            .expect("a notice")
            .contains("stops from")
    );
    ui.press("b o n u s");
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.budgets().rows, budgets);
}

/// Moves the Categories page's selection to the row called `name`, down from where it is and
/// then back up.
fn select_category(ui: &mut Harness<'_>, name: &str) -> bool {
    for key in ["j", "k"] {
        for _ in 0..20 {
            if ui
                .settings::<SettingsCategoriesSnapshot>()
                .selected_category
                .as_deref()
                == Some(name)
            {
                return true;
            }
            ui.press(key);
        }
    }
    false
}

#[gpui::test]
fn adding_a_child_under_a_leaf_with_splits_warns_then_hands_them_over(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    ui.press("g t");
    let groceries_splits = ui
        .transactions()
        .categories
        .iter()
        .filter(|category| *category == "Groceries")
        .count();
    assert!(
        groceries_splits > 0,
        "the sample files Splits under Groceries"
    );
    ui.press("g s");
    assert_eq!(ui.settings_frame().page, "Categories");
    ui.press("l");
    assert!(select_category(&mut ui, "Groceries"));

    ui.press("shift-n");
    ui.press("s u p e r m a r k e t");
    let notice = ui.dialog_value("notice").expect("a notice");
    assert!(notice.contains("Splits"), "{notice}");
    assert!(notice.ends_with("move to supermarket."), "{notice}");
    let commits = ui.commits();
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        commits + 1,
        ui.commits(),
        "the Category and its handover in one commit"
    );
    // Groceries is a parent now, so it stays folded over its new child: `right` opens it, and
    // `j` then steps onto the child (`j` from the folded parent skips to Household).
    assert!(select_category(&mut ui, "Groceries"));
    ui.press("j");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Household"),
        "folded, Groceries hides its child"
    );
    ui.press("k");
    ui.press("right");
    ui.press("j");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("supermarket")
    );
    ui.press("k");
    // Groceries has a child now, so another Add under it hands nothing over.
    ui.press("shift-n");
    assert!(
        !ui.dialog_value("notice")
            .expect("a notice")
            .contains("move to")
    );
    ui.press("escape");

    // The Splits moved to the child, and none is left on Groceries.
    ui.press("g t");
    let categories = ui.transactions().categories;
    let on = |name: &str| {
        categories
            .iter()
            .filter(|category| *category == name)
            .count()
    };
    assert_eq!(on("Groceries"), 0);
    assert_eq!(on("supermarket"), groceries_splits);
}

#[gpui::test]
fn a_leaf_holding_nothing_shows_no_handover_notice(app: &mut TestAppContext) {
    let mut ui = in_categories(app);

    // Housing already has children.
    ui.press("j j j j j shift-n");
    let notice = ui.dialog_value("notice").expect("a notice");
    assert!(!notice.contains("move to"), "{notice}");
    ui.press("escape");
}

/// Deletes Groceries, which has Splits, so the Ledger makes its Expense Uncategorised; leaves the
/// page with that row selected.
fn with_uncategorised(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = in_categories(app);
    assert!(select_category(&mut ui, "Groceries"));
    ui.press("d shift-g r o c e r i e s");
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert!(select_category(&mut ui, "Uncategorised"));
    ui
}

#[gpui::test]
fn uncategorised_edits_with_name_parent_and_type_read_only_and_the_budget_settable(
    app: &mut TestAppContext,
) {
    let mut ui = with_uncategorised(app);

    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditCategory"));
    assert_eq!(
        ui.dialog_value("read_only").as_deref(),
        Some("name,parent,type")
    );
    // Typing into the read-only Name changes nothing; the Monthly budget takes an amount.
    ui.press("x");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Uncategorised"));
    ui.press("tab tab tab 2 5");
    assert_eq!(ui.dialog_value("budget").as_deref(), Some("25"));
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    let page = ui.settings::<SettingsCategoriesSnapshot>();
    assert!(
        page.category_names
            .iter()
            .any(|name| name == "Uncategorised")
    );
    assert!(
        !page
            .category_names
            .iter()
            .any(|name| name == "Uncategorisedx")
    );
}

#[gpui::test]
fn add_leaves_uncategorised_out_of_its_parent_list(app: &mut TestAppContext) {
    let mut ui = with_uncategorised(app);

    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    let parents = ui.dialog_value("parents").expect("the offered parents");
    assert!(parents.split(',').any(|name| name == "Food"));
    assert!(!parents.split(',').any(|name| name == "Uncategorised"));
    ui.press("escape");

    // Nor does another Category's Edit offer it.
    assert!(select_category(&mut ui, "Transport"));
    ui.press("e");
    let parents = ui.dialog_value("parents").expect("the offered parents");
    assert!(!parents.split(',').any(|name| name == "Uncategorised"));
}

#[gpui::test]
fn add_child_on_uncategorised_is_refused_on_the_status_line(app: &mut TestAppContext) {
    let mut ui = with_uncategorised(app);

    ui.press("shift-n");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.settings_frame().status_message.as_deref(),
        Some("Uncategorised is fixed, so it takes no subcategories")
    );
}

#[gpui::test]
fn an_edit_confirmed_after_the_month_turns_starts_the_monthly_budget_in_the_new_month(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);
    assert!(select_category(&mut ui, "Groceries"));
    let before = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_budget_months;
    assert!(
        !before.is_empty() && before.iter().all(|&month| month <= (2026, 6)),
        "Groceries is budgeted up to June: {before:?}"
    );
    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditCategory"));

    ui.turn_date_to(lib_core::Date::ymd(2026, 7, 1));
    ui.press("tab tab tab 7");
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    let after = ui
        .settings::<SettingsCategoriesSnapshot>()
        .selected_budget_months;
    assert!(
        after.contains(&(2026, 7)),
        "July starts a record: {after:?}"
    );
    assert_eq!(
        after.iter().filter(|&&month| month < (2026, 7)).count(),
        before.len(),
        "June's and earlier records are untouched: {after:?}"
    );
}

/// A saved add is undone by the Shell's `u` and redone by `ctrl+r`, the row back under its own id
/// (#1249).
#[gpui::test]
fn u_undoes_an_added_category_and_ctrl_r_redoes_it(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_names;
    ui.press("n");
    ui.press("p e t s");
    ui.press("enter");
    let added = ui.settings::<SettingsCategoriesSnapshot>().category_names;
    assert_ne!(added, before, "the add changed the page");

    ui.press("u");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        before
    );
    let status = ui.read(|shell| shell.status_message());
    assert_eq!(status.as_deref(), Some("Undid Add category pets"));

    ui.press("ctrl-r");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        added
    );
}

/// A Category deleted and restored by Undo returns to its A-Z place among its siblings (#1261).
#[gpui::test]
fn u_restores_a_deleted_category_to_its_a_to_z_place(app: &mut TestAppContext) {
    let mut ui = in_categories(app);
    let before = ui.settings::<SettingsCategoriesSnapshot>().category_names;
    ui.press("j j j j j right d");
    ui.press("shift-r e n t");
    ui.press("enter");
    assert!(
        !ui.settings::<SettingsCategoriesSnapshot>()
            .category_names
            .iter()
            .any(|name| name == "Rent")
    );

    ui.press("u");

    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>().category_names,
        before
    );
}

fn seed_clipboard(ui: &mut Harness<'_>, text: &str) {
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
}

#[gpui::test]
fn a_pasted_name_and_budget_fill_the_add_form_and_a_pasted_name_turns_delete_on(
    app: &mut TestAppContext,
) {
    let mut ui = in_categories(app);
    ui.press("n");
    seed_clipboard(&mut ui, " pets\n");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("pets"));
    assert!(ui.is_drawn("add-category-name-text"));
    assert_eq!(ui.dialog(), Some("AddCategory"), "a paste never submits");

    ui.press("tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Budget"));
    seed_clipboard(&mut ui, "4x0.5");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("budget").as_deref(), Some("40.5"));
    ui.press("escape");

    ui.press("j j j j j right d");
    assert_eq!(ui.dialog(), Some("DeleteCategory"));
    seed_clipboard(&mut ui, "rent");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    ui.press("ctrl-a");
    seed_clipboard(&mut ui, "Rent\n");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some("Rent"));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
    assert!(ui.is_drawn("delete-category-confirm-input-text"));
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn the_keys_for_what_is_not_built_open_the_not_yet_built_dialog_titled_with_the_command(
    app: &mut TestAppContext,
) {
    for (key, title) in [
        ("m", "categories merge"),
        ("a", "categories deactivate"),
        ("r", "categories reactivate"),
    ] {
        let mut ui = in_categories(app);

        ui.press(key);

        assert_eq!(ui.dialog(), Some("NotYetBuilt"), "{key}");
        assert_eq!(ui.dialog_value("title").as_deref(), Some(title), "{key}");
        ui.press("escape");
        assert_eq!(ui.dialog(), None, "{key}");
    }
}
