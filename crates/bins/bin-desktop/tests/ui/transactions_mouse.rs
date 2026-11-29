//! The Transactions page driven by clicks: rows, chips and their clear buttons, the search box,
//! the add button, the filter popover's fields, options, status control and buttons, and the
//! Import step's selects and focus. Only elements tagged with `debug_selector` are clicked; state
//! is read back from `Root`.

#![expect(
    clippy::expect_used,
    reason = "test support: an Import step that doesn't open, or has nothing to review, should fail the test loudly"
)]

use super::common;

use bin_desktop::{
    WindowSize,
    navigation::nav::{FocusZone, InputMode, Noun},
};
use common::Harness;
use gpui::{TestAppContext, point, px, size};

fn on_transactions(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g l");
    assert_eq!(ui.noun(), Noun::Transactions);
    ui
}

#[gpui::test]
fn clicking_a_row_selects_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.click("transactions-row-2");
    assert_eq!(ui.transactions().selected, 2);
    ui.click("transactions-row-0");
    assert_eq!(ui.transactions().selected, 0);
}

#[gpui::test]
fn the_add_button_says_it_is_not_yet_built(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.click("transactions-add");

    assert_eq!(
        ui.read(|s| s.status_message()).as_deref(),
        Some("add transaction \u{2014} not yet built")
    );
}

#[gpui::test]
fn clicking_the_search_box_enters_search_mode(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.click("transactions-search");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Search);

    ui.press("k u r a");
    assert_eq!(ui.transactions().search, "kura");
}

#[gpui::test]
fn clicking_a_chip_opens_the_popover_on_its_field(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.click("transactions-chip-2");

    let page = ui.transactions();
    assert!(page.filter_open);
    assert_eq!(page.filter_focus.as_deref(), Some("Payee"));
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Filter);
}

#[gpui::test]
fn a_chip_clicked_while_searching_takes_the_search_s_place(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.click("transactions-search");
    ui.press("k u r a");

    ui.click("transactions-chip-2");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Filter);
    ui.press("escape");

    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    let page = ui.transactions();
    assert!(!page.filter_open);
    assert_eq!(page.search, "kura", "the Search's text is kept");
    ui.press("j");
    assert_eq!(
        ui.transactions().search,
        "kura",
        "a key after the popover moves the rows, not types into the Search"
    );
}

#[gpui::test]
fn clicking_a_text_field_focuses_it_and_apply_filters(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("f");

    ui.click("filter-tag");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Tag"));
    ui.click("filter-payee");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Payee"));
    ui.press("k u r a");

    ui.click("filter-apply");

    let page = ui.transactions();
    assert!(!page.filter_open);
    assert!(page.visible > 0 && page.visible < all);
    assert!(page.chips[2].active);
}

#[gpui::test]
fn the_status_segments_set_the_draft(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f");

    // The segments run All, Open, Cleared, Reconciled.
    ui.click("filter-status-2");
    let page = ui.transactions();
    assert_eq!(page.draft_status.as_deref(), Some("Cleared"));
    assert_eq!(page.filter_focus.as_deref(), Some("Status"));

    ui.click("filter-apply");
    assert!(ui.transactions().chips[5].active);
}

#[gpui::test]
fn clicking_an_account_opens_its_list_and_an_option_filters(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("f");

    ui.click("filter-account");
    assert!(ui.transactions().account_list_open);

    ui.click("filter-account-option-1");
    assert!(!ui.transactions().account_list_open);

    ui.click("filter-apply");
    let page = ui.transactions();
    assert!(page.chips[0].active);
    assert!(page.visible < all);
}

#[gpui::test]
fn reset_clears_the_draft_and_leaves_the_applied_filters(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f tab tab k u r a enter");
    let applied = ui.transactions();
    assert!(applied.filters_changed);

    ui.press("f");
    ui.click("filter-reset");
    assert_eq!(ui.transactions().visible, applied.visible);
    assert!(
        ui.transactions().filter_open,
        "reset leaves the popover open"
    );

    ui.click("filter-apply");
    assert!(!ui.transactions().filters_changed);
}

#[gpui::test]
fn a_chip_s_clear_button_resets_only_that_filter(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f tab tab k u r a enter");
    assert!(ui.transactions().chips[2].active);

    ui.click("transactions-chip-clear-2");

    let page = ui.transactions();
    assert!(!page.chips[2].active);
    assert!(!page.filters_changed);
    assert!(
        !page.filter_open,
        "the clear button does not open the popover"
    );
}

#[gpui::test]
fn clear_filters_resets_every_filter_but_keeps_the_search(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("/ k enter");
    ui.press("f tab tab k u r a enter");
    assert!(ui.transactions().filters_changed);

    ui.click("transactions-clear-filters");

    let page = ui.transactions();
    assert!(!page.filters_changed);
    assert!(page.chips.iter().all(|chip| !chip.active));
    assert_eq!(page.search, "k", "clear filters leaves the search alone");
}

/// The `:import` step, with the first row whose Payee and Category selects are drawn.
fn on_import(app: &mut TestAppContext) -> (Harness<'_>, usize) {
    let mut ui = Harness::new(app);
    ui.press(": i m p o r t enter");
    let import = ui.import().expect("`:import` opens the step");
    let row = import
        .rows
        .iter()
        .position(|row| row.status == "NeedsReview")
        .expect("the seeded statement has a row to review");
    (ui, row)
}

#[gpui::test]
fn clicking_an_import_select_opens_it_and_an_option_closes_it(app: &mut TestAppContext) {
    let (mut ui, row) = on_import(app);

    ui.click(&format!("import-payee-{row}"));
    assert_eq!(
        ui.import().expect("import is open").open_select.as_deref(),
        Some("Payee")
    );
    ui.click(&format!("import-payee-{row}-option-0"));
    assert_eq!(ui.import().expect("import is open").open_select, None);
}

#[gpui::test]
fn clicking_an_open_import_select_again_closes_it(app: &mut TestAppContext) {
    let (mut ui, row) = on_import(app);

    ui.click(&format!("import-category-{row}"));
    assert_eq!(
        ui.import().expect("import is open").open_select.as_deref(),
        Some("Category")
    );
    ui.click(&format!("import-category-{row}"));
    assert_eq!(ui.import().expect("import is open").open_select, None);
}

#[gpui::test]
fn continue_does_nothing_while_a_row_needs_review(app: &mut TestAppContext) {
    let (mut ui, _) = on_import(app);

    ui.click("import-continue");
    assert!(ui.import().is_some());
    assert!(ui.toasts().history.is_empty());
}

#[gpui::test]
fn clicking_in_the_page_gives_the_view_focus(app: &mut TestAppContext) {
    let (mut ui, _) = on_import(app);
    ui.press("shift-tab");
    assert_ne!(ui.read(|s| s.nav().focus()), FocusZone::View);

    ui.click("import-row-3");
    assert_eq!(ui.read(|s| s.nav().focus()), FocusZone::View);
    assert_eq!(ui.import().expect("import is open").selected, 3);
}

#[gpui::test]
fn at_large_the_table_fits_its_space(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.resize_to(WindowSize::Large);

    let space = ui.bounds("view-x-scroll");
    let content = ui.bounds("view-content");
    assert_eq!(content.size.width, space.size.width);
}

#[gpui::test]
fn at_the_medium_floor_the_table_scrolls_sideways_inside_the_view(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.resize(size(px(720.0), px(1040.0)));

    let space = ui.bounds("view-x-scroll");
    let content = ui.bounds("view-content");
    assert!(
        content.size.width > space.size.width,
        "the table ({:?}) is wider than its space ({:?})",
        content.size.width,
        space.size.width
    );
    let toggle = ui.bounds("topbar-rail-toggle");
    let status = ui.bounds("status-right");
    let search = ui.bounds("transactions-search");

    ui.scroll_at(search.center(), point(px(-120.0), px(0.0)));

    assert!(
        ui.bounds("view-content").origin.x < content.origin.x,
        "the View scrolled sideways"
    );
    assert!(ui.bounds("transactions-search").origin.x < search.origin.x);
    assert_eq!(
        ui.bounds("topbar-rail-toggle"),
        toggle,
        "the top bar never scrolls"
    );
    assert_eq!(
        ui.bounds("status-right"),
        status,
        "the status line never scrolls"
    );
}

/// Clicks `selector` and asserts the click committed exactly once.
fn click_committing_once(ui: &mut Harness<'_>, selector: &str) {
    let before = ui.commits();
    ui.click(selector);
    assert_eq!(
        ui.commits(),
        before + 1,
        "a click on {selector} is one input"
    );
}

#[gpui::test]
fn each_click_is_one_input_that_commits_once(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    for selector in [
        "transactions-row-2",
        "transactions-add",
        "transactions-chip-2",
        "filter-account",
        "filter-account-option-1",
        "filter-status-2",
        "filter-apply",
        "transactions-chip-clear-0",
        "transactions-clear-filters",
        "transactions-search",
    ] {
        click_committing_once(&mut ui, selector);
    }
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Search);
}

/// The point just right of the boundary before character `index` of `text`, drawn at `size` in
/// the box `selector`: where a click puts the caret at `index`.
fn caret_point(
    ui: &mut Harness<'_>,
    selector: &'static str,
    text: &str,
    size: f32,
    index: usize,
) -> gpui::Point<gpui::Pixels> {
    ui.text_point_styled(selector, text, index, px(size), |_| {})
}

#[gpui::test]
fn a_click_in_the_search_box_places_the_caret_and_a_drag_selects(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.click("transactions-search");
    ui.press("k u r a");

    let at = caret_point(&mut ui, "transactions-search-text", "kura", 12.0, 2);
    ui.press_at(at);
    let placed = ui.transactions();
    assert_eq!(placed.search_caret, 2);
    assert_eq!(placed.search_selection, None);
    ui.press("z");
    assert_eq!(
        ui.transactions().search,
        "kuzra",
        "typing goes in at the click"
    );

    let from = caret_point(&mut ui, "transactions-search-text", "kuzra", 12.0, 1);
    let to = caret_point(&mut ui, "transactions-search-text", "kuzra", 12.0, 3);
    let none = gpui::Modifiers::none();
    ui.cx
        .simulate_mouse_down(from, gpui::MouseButton::Left, none);
    ui.cx.simulate_mouse_move(to, gpui::MouseButton::Left, none);
    ui.cx.simulate_mouse_up(to, gpui::MouseButton::Left, none);
    ui.cx.run_until_parked();
    assert_eq!(ui.transactions().search_selection, Some(1..3));
}

#[gpui::test]
fn a_click_in_a_popover_text_box_focuses_it_and_places_the_caret(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f tab tab k u r a");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Payee"));

    ui.click("filter-to");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("To"));
    ui.click("filter-payee");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Payee"));
    let at = caret_point(&mut ui, "filter-payee-text", "kura", 13.0, 2);
    ui.press_at(at);
    ui.press("z");
    assert_eq!(ui.transactions().filter_text.as_deref(), Some("kuzra"));
}

/// The filter popover's Account list floats (#1530): opening it leaves the popover and its
/// Apply button where they were, and the list hangs from the field's bottom edge.
#[gpui::test]
fn the_account_list_floats_and_moves_nothing_beneath_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f");
    let apply = ui.bounds("filter-apply");
    let reset = ui.bounds("filter-reset");

    ui.click("filter-account");

    assert!(ui.transactions().account_list_open);
    assert_eq!(ui.bounds("filter-apply"), apply);
    assert_eq!(ui.bounds("filter-reset"), reset);
    let field = ui.bounds("filter-account");
    let list = ui.bounds("filter-account-list");
    assert_eq!(list.origin.x, field.origin.x, "aligned with its field");
    assert_eq!(
        list.origin.y,
        field.origin.y + field.size.height - px(1.0),
        "just below its field, overlapping its border"
    );
}
