//! The Import step driven by clicks: a row, Remember and Back. Only elements tagged with
//! `debug_selector` are clicked; state is read back from `Root`.

use super::common;

use bin_desktop::navigation::nav::Noun;
use common::Harness;
use gpui::TestAppContext;

fn on_import(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press(": t r a n s a c t i o n s space i m p o r t enter");
    assert!(ui.import().is_some());
    ui
}

#[gpui::test]
fn clicking_an_import_row_selects_it(app: &mut TestAppContext) {
    let mut ui = on_import(app);

    ui.click("import-row-3");
    assert_eq!(ui.import().expect("import is open").selected, 3);
}

#[gpui::test]
fn clicking_remember_toggles_it(app: &mut TestAppContext) {
    let mut ui = on_import(app);

    ui.click("import-remember");
    assert!(!ui.import().expect("import is open").remember);
    ui.click("import-remember");
    assert!(ui.import().expect("import is open").remember);
}

#[gpui::test]
fn clicking_back_leaves_the_import_step(app: &mut TestAppContext) {
    let mut ui = on_import(app);

    ui.click("import-back");
    assert_eq!(ui.import(), None);
    assert_eq!(ui.noun(), Noun::Transactions);
}

/// The first row still to review: it shows its selects.
#[expect(
    clippy::expect_used,
    reason = "test support: a step with nothing to review should fail the test loudly"
)]
fn unresolved_row(ui: &mut Harness<'_>) -> usize {
    ui.import()
        .expect("import is open")
        .rows
        .iter()
        .position(|row| row.status != "RuleMatch")
        .expect("the seeded statement has a row to review")
}

/// A click on a row's Payee select opens its list floating over the rows beneath (#1530), and a
/// click on an option chooses it and closes the list.
#[gpui::test]
fn clicking_a_payee_select_opens_its_list_over_the_rows_and_an_option_closes_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_import(app);
    let row = unresolved_row(&mut ui);
    let below = format!("import-row-{}", row + 1);
    let before = ui.bounds(&below);

    ui.click(&format!("import-payee-{row}"));
    let import = ui.import().expect("import is open");
    assert_eq!(import.open_select.as_deref(), Some("Payee"));
    assert_eq!(ui.bounds(&below), before, "the row beneath didn't move");

    ui.click(&format!("import-payee-{row}-option-0"));
    assert_eq!(ui.import().expect("import is open").open_select, None);
}

/// A click outside an open list closes it and does nothing else: Remember beneath it stays on.
#[gpui::test]
fn a_click_outside_an_open_list_only_closes_it(app: &mut TestAppContext) {
    let mut ui = on_import(app);
    let row = unresolved_row(&mut ui);
    ui.click(&format!("import-category-{row}"));
    assert_eq!(
        ui.import().expect("import is open").open_select.as_deref(),
        Some("Category")
    );

    ui.click("import-remember");

    let import = ui.import().expect("import is open");
    assert_eq!(import.open_select, None);
    assert!(import.remember, "the click reached nothing beneath");
}
