//! The Bills page driven by clicks, on the in-memory ports: tabs, period nav, status chips, rows
//! and their Pay, Skip and view transaction buttons, the add button, and the Dialogs' buttons. Each
//! click reaches the `lib-bills` Presenter and what it changes is drawn; the rules are the
//! Presenters' tests. Only elements tagged with `debug_selector` are clicked.

use super::common;
use lib_core::BillPlanId;
use lib_toast::Notice;

use bin_desktop::navigation::nav::Noun;
use common::Harness;
use gpui::TestAppContext;

fn on_bills(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g w");
    assert_eq!(ui.noun(), Noun::Bills);
    ui
}

#[gpui::test]
fn clicking_the_tabs_switches_them(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-tab-Planner");
    assert_eq!(ui.bills().tab, "Planner");
    ui.click("bills-tab-Schedule");
    assert_eq!(ui.bills().tab, "Schedule");
}

#[gpui::test]
fn clicking_a_tab_clears_the_status_message(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    ui.queue_notice(Notice::Status("this bill isn't actionable".into()));
    ui.press("j");
    assert_eq!(
        ui.read(|shell| shell.status_message()).as_deref(),
        Some("this bill isn't actionable")
    );

    ui.click("bills-tab-Planner");

    assert_eq!(ui.bills().tab, "Planner");
    assert_eq!(
        ui.read(|shell| shell.status_message()),
        None,
        "the message was about the Schedule tab the click left"
    );
}

/// A status still queued when the tab is clicked loses to the clear: the click's `send` defers its
/// drain before the click emits `SetStatus(None)`, and gpui runs the two in that order (#828).
#[gpui::test]
fn a_tab_click_clears_a_status_still_queued_when_it_lands(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    ui.queue_notice(Notice::Status("this bill isn't actionable".into()));

    ui.click("bills-tab-Planner");

    assert_eq!(ui.bills().tab, "Planner");
    assert_eq!(
        ui.read(|shell| shell.status_message()),
        None,
        "the clear comes after the queued status, so it wins"
    );
}

#[gpui::test]
fn clicking_a_row_selects_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-row-2");
    assert_eq!(ui.bills().selected, 2);
    ui.click("bills-row-0");
    assert_eq!(ui.bills().selected, 0);
}

#[gpui::test]
fn the_period_arrows_and_all_button_change_the_schedule(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-period-next");
    assert_eq!(ui.bills().period, (2026, 7));
    ui.click("bills-period-prev");
    ui.click("bills-period-prev");
    assert_eq!(ui.bills().period, (2026, 5));

    ui.click("bills-period-all");
    assert!(ui.bills().all);
    ui.click("bills-period-all");
    assert!(!ui.bills().all);
}

#[gpui::test]
fn clicking_a_status_chip_toggles_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-filter-chip-0");
    let page = ui.bills();
    assert!(!page.statuses_on.contains(&"Paid".to_string()));
    assert!(page.rows.iter().all(|row| row.status != "Paid"));

    ui.click("bills-filter-chip-0");
    assert_eq!(ui.bills().rows.len(), 7);
}

#[gpui::test]
fn the_add_button_opens_the_dialog_and_cancel_closes_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-add");
    assert_eq!(ui.bills().dialog.as_deref(), Some("Add"));
    ui.click("add-bill-plan-cancel");
    assert_eq!(ui.bills().dialog, None);
}

// The Pay Dialog's own clicks are its tests' (`bill_payments_pay_mouse.rs`); a click here stops at
// opening it.
#[gpui::test]
fn a_row_pay_button_selects_the_row_and_opens_the_pay_dialog(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-pay-1");

    let page = ui.bills();
    assert_eq!(page.dialog.as_deref(), Some("Pay"));
    assert_eq!(page.selected, 1);
    ui.press("escape");
    assert_eq!(ui.bills().dialog, None);
}

#[gpui::test]
fn a_row_skip_button_opens_the_dialog_and_confirm_skips_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-skip-0");
    assert_eq!(ui.bills().dialog.as_deref(), Some("Skip"));
    ui.click("skip-bill-confirm");

    let page = ui.bills();
    assert_eq!(page.dialog, None);
    assert_eq!(
        page.rows
            .iter()
            .filter(|row| row.status == "Skipped")
            .count(),
        2
    );
}

#[gpui::test]
fn the_skip_dialog_cancel_button_closes_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-skip-0");
    ui.click("skip-bill-cancel");

    let page = ui.bills();
    assert_eq!(page.dialog, None);
    assert_eq!(
        page.rows
            .iter()
            .filter(|row| row.status == "Skipped")
            .count(),
        1
    );
}

#[gpui::test]
fn a_planner_edit_button_opens_the_edit_dialog(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    ui.click("bills-tab-Planner");

    let first = ui.bills().plans.len();
    assert!(first > 0);
    ui.click(&format!("bills-plan-row-{}", BillPlanId::seed(1)));
    ui.click(&format!("bills-plan-edit-{}", BillPlanId::seed(1)));

    assert_eq!(ui.bills().dialog.as_deref(), Some("Edit"));
}

#[gpui::test]
fn a_filter_select_opens_on_click_and_an_option_scopes_the_schedule(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    ui.click("bills-filter-plan");
    assert_eq!(ui.bills().filter_focus.as_deref(), Some("Plan"));
    // Option 0 is "All bills"; option 1 is the first Bill Plan in Planner order.
    ui.click("bills-filter-plan-option-1");
    let page = ui.bills();
    assert!(!page.rows.is_empty(), "the first Plan has a row this month");
    assert!(page.rows.iter().all(|row| row.plan == page.plans[0]));
}

#[gpui::test]
fn a_paid_row_view_button_opens_its_transaction(app: &mut TestAppContext) {
    let mut ui = on_bills(app);

    // The last row is the Paid one.
    ui.click("bills-view-6");
    assert_eq!(ui.noun(), Noun::Transactions);
}

/// A click in the Name box places the caret at the click: the next character typed lands there.
#[gpui::test]
fn a_click_in_the_name_box_places_the_caret_there(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    ui.click("bills-add");
    ui.click("bill-plan-name");
    ui.press("a b c d");
    let at = ui.text_point("bill-plan-name", "abcd", 2);
    ui.press_at(at);
    ui.press("x");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("abxcd"));
}

/// A drag in the Name box selects what it crosses: the next character typed replaces it.
#[gpui::test]
fn a_drag_in_the_name_box_selects_what_it_crosses(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    ui.click("bills-add");
    ui.click("bill-plan-name");
    ui.press("a b c d");
    let (from, to) = (
        ui.text_point("bill-plan-name", "abcd", 1),
        ui.text_point("bill-plan-name", "abcd", 3),
    );
    ui.drag(from, to);
    ui.press("x");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("axd"));
}

/// A Bills filter select's list floats (#1530): opening it leaves the filter row and the rows
/// beneath it where they were, and the list hangs from the field's bottom edge.
#[gpui::test]
fn a_filter_select_list_floats_and_moves_nothing_beneath_it(app: &mut TestAppContext) {
    let mut ui = on_bills(app);
    let field = ui.bounds("bills-filter-plan");
    let row = ui.bounds("bills-row-0");

    ui.click("bills-filter-plan");

    assert_eq!(ui.bills().filter_focus.as_deref(), Some("Plan"));
    assert_eq!(ui.bounds("bills-filter-plan"), field, "the filter row");
    assert_eq!(ui.bounds("bills-row-0"), row, "the list beneath");
    let list = ui.bounds("bills-filter-plan-list");
    assert_eq!(list.origin.x, field.origin.x, "aligned with its field");
    assert_eq!(
        list.origin.y,
        field.origin.y + field.size.height - gpui::px(1.0),
        "just below its field, overlapping its border"
    );
}
