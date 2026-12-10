//! The Categories page driven by keys: row selection, the edit, add and delete dialogs, and
//! the add-by-typing flow. Categories is a Settings page, so the state is read back from the
//! Settings snapshot.

use super::common;
use bin_desktop::shell::router::SettingsCategoriesSnapshot;

use bin_desktop::navigation::nav::Noun;
use common::Harness;
use gpui::TestAppContext;

fn on_categories(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    assert_eq!(ui.noun(), Noun::Settings);
    ui.press("j j j j j j j j j j");
    assert_eq!(ui.settings_frame().page, "Categories");
    ui.press("l");
    assert!(ui.settings_frame().page_focused);
    ui
}

#[gpui::test]
fn opens_on_the_categories_page_with_no_row_selected(app: &mut TestAppContext) {
    let mut ui = on_categories(app);

    let categories_page = ui.settings::<SettingsCategoriesSnapshot>();
    assert!(!categories_page.category_names.is_empty());
    assert_eq!(categories_page.selected_category, None);
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn j_moves_the_selection_onto_a_category(app: &mut TestAppContext) {
    let mut ui = on_categories(app);

    ui.press("j");
    assert!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .is_some()
    );
}

#[gpui::test]
fn e_opens_the_edit_dialog_and_escape_closes_it(app: &mut TestAppContext) {
    let mut ui = on_categories(app);

    ui.press("j e");
    assert_eq!(ui.dialog(), Some("EditCategory"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn shift_n_and_n_open_the_add_dialog(app: &mut TestAppContext) {
    let mut ui = on_categories(app);

    ui.press("j");
    ui.press("shift-n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    ui.press("escape");
    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddCategory"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn a_new_category_is_added_by_typing_its_name(app: &mut TestAppContext) {
    let mut ui = on_categories(app);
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
fn a_parent_category_cannot_be_deleted_but_a_leaf_can(app: &mut TestAppContext) {
    let mut ui = on_categories(app);

    // Housing is the fifth row, A-Z.
    ui.press("j j j j j");
    ui.press("d");
    assert_eq!(ui.dialog(), None);
    ui.press("right");
    assert_eq!(
        ui.settings::<SettingsCategoriesSnapshot>()
            .selected_category
            .as_deref(),
        Some("Rent")
    );
    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeleteCategory"));
    ui.press("escape");
    assert_eq!(ui.dialog(), None);
}
