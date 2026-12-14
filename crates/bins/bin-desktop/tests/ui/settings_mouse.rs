//! The Settings View driven by clicks, across its pages: the Settings index, the resting view at
//! every Window Size, the docked index at Large and X-Large, and the Medium picker. Each page's own clicks are in its `settings_<page>_mouse.rs`. Only elements tagged
//! with `debug_selector` are clicked; state is read back from `Root`.

use super::common;

use bin_desktop::{
    WindowSize,
    navigation::nav::{InputMode, Noun},
};
use common::Harness;
use gpui::TestAppContext;

fn on_settings(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g s");
    assert_eq!(ui.noun(), Noun::Settings);
    ui
}

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

#[gpui::test]
fn clicking_a_docked_index_entry_opens_its_page(app: &mut TestAppContext) {
    let mut ui = on_settings(app);
    assert!(!ui.settings_frame().page_focused, "the index shows");

    ui.click("settings-index-Accounts");
    assert_eq!(ui.settings_frame().page, "Accounts");
    assert!(ui.settings_frame().page_focused);
    ui.click("settings-index-About");
    assert_eq!(ui.settings_frame().page, "About");
    ui.click("settings-index-General");
    assert_eq!(ui.settings_frame().page, "General");
}

#[gpui::test]
fn at_large_and_x_large_a_docked_click_on_a_page_keeps_the_keyboard_on_the_docked_index(
    app: &mut TestAppContext,
) {
    for window_size in [WindowSize::Large, WindowSize::XLarge] {
        let mut ui = Harness::new(app);
        ui.resize_to(window_size);
        ui.press("g s");
        ui.click("settings-index-Tags");
        assert!(ui.settings_frame().page_focused, "from the index, the page");

        ui.click("settings-index-Payees");

        let settings = ui.settings_frame();
        assert_eq!(settings.page, "Payees", "{window_size:?}");
        assert!(settings.dock_focused, "{window_size:?}: the keyboard stays");
        assert!(!settings.page_focused);
        assert!(ui.is_drawn("settings-page"), "the page shows");

        ui.click("settings-index-Payees");
        assert!(
            ui.settings_frame().dock_focused,
            "the page on show's row keeps the keyboard on the docked index"
        );
    }
}

#[gpui::test]
fn at_medium_an_index_row_opens_its_page_and_the_crumb_goes_back(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);
    ui.press("g s");

    ui.click("settings-index-page-Units");
    let settings = ui.settings_frame();
    assert_eq!(settings.page, "Units");
    assert!(settings.page_focused);
    assert!(ui.is_drawn("settings-page"));

    ui.click("settings-crumb-index");
    assert!(ui.is_drawn("settings-index-page"));
    assert_eq!(ui.settings_frame().page, "Units");
}

#[gpui::test]
fn at_medium_the_caret_opens_the_picker_and_a_row_jumps_to_its_page(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);
    ui.press("g s enter");

    ui.click("settings-crumb-picker");
    assert_eq!(mode(&mut ui), InputMode::Filter);
    assert!(ui.is_drawn("settings-picker-About"));

    ui.click("settings-picker-Logs");
    let settings = ui.settings_frame();
    assert_eq!(settings.page, "Logs");
    assert_eq!(settings.picker_chosen, None);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn at_large_and_x_large_a_row_of_the_index_on_show_opens_its_page(app: &mut TestAppContext) {
    for window_size in [WindowSize::Large, WindowSize::XLarge] {
        let mut ui = Harness::new(app);
        ui.resize_to(window_size);
        ui.press("g s");
        assert!(ui.is_drawn("settings-index-page"), "{window_size:?}");
        assert!(ui.is_drawn("settings-index-General"), "docked beside it");

        ui.click("settings-index-page-Units");

        let settings = ui.settings_frame();
        assert_eq!(settings.page, "Units");
        assert!(settings.page_focused);
        assert!(ui.is_drawn("settings-units-table"));
    }
}

#[gpui::test]
fn the_rail_item_while_settings_shows_returns_an_open_page_to_the_index(app: &mut TestAppContext) {
    let mut ui = on_settings(app);
    ui.click("settings-index-Tags");
    assert!(ui.settings_frame().page_focused);

    ui.click("primary-rail-Settings");

    let settings = ui.settings_frame();
    assert!(!settings.page_focused, "the rail item lands on the index");
    assert_eq!(settings.page, "Tags", "its cursor on the page left");
}

#[gpui::test]
fn at_medium_the_rail_item_while_settings_shows_closes_an_open_picker_and_the_index_takes_the_keys(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);
    ui.press("g s enter");
    ui.click("settings-crumb-picker");
    assert_eq!(mode(&mut ui), InputMode::Filter);

    // Medium draws the collapsed rail.
    ui.click("primary-rail-collapsed-Settings");

    let settings = ui.settings_frame();
    assert_eq!(settings.picker_chosen, None, "the picker closes");
    assert!(!settings.page_focused, "the rail item lands on the index");
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert!(ui.is_drawn("settings-index-page"));
    ui.press("j");
    assert_eq!(
        ui.settings_frame().page,
        "Display",
        "the index, not a hidden picker, takes the key"
    );
}

#[gpui::test]
fn the_rail_item_from_another_view_returns_to_the_page_left_with_the_keyboard_in_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_settings(app);
    ui.click("settings-index-Tags");
    ui.press("g d");
    assert_eq!(ui.noun(), Noun::Dashboard);

    ui.click("primary-rail-Settings");

    let settings = ui.settings_frame();
    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(settings.page, "Tags");
    assert!(settings.page_focused, "the page, not the index");
}

#[gpui::test]
fn at_x_large_the_docked_index_opens_the_full_width_page(app: &mut TestAppContext) {
    let mut ui = on_settings(app);
    ui.resize_to(WindowSize::XLarge);

    ui.click("settings-index-Display");
    assert_eq!(ui.settings_frame().page, "Display");
    assert!(ui.settings_frame().page_focused);
    let page = ui.bounds("settings-page");
    assert!(page.size.width > gpui::px(840.0), "spans the View");
    assert!(!ui.is_drawn("settings-crumb-picker"));
}

/// Whether the wheel brought Backups, the last row, wholly inside the index page's scroll.
fn index_row_bottom_on_show(ui: &mut Harness<'_>) -> bool {
    let frame = ui.bounds("settings-index-page");
    ui.bounds("settings-index-page-Backups").bottom() <= frame.bottom()
}

#[gpui::test]
fn at_medium_the_index_page_has_a_scrollbar_and_scrolls_by_wheel(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize(gpui::size(gpui::px(960.0), gpui::px(480.0)));
    ui.press("g s");

    let frame = ui.bounds("settings-index-page");
    let scrollbar = ui.bounds("settings-index-scrollbar");
    assert_eq!(
        scrollbar.right(),
        frame.right(),
        "the bar runs down the right edge"
    );
    assert_eq!(scrollbar.size.height, frame.size.height);

    let before = ui.bounds("settings-index-page-Backups").top();
    ui.scroll_at(
        frame.center(),
        gpui::point(gpui::px(0.0), gpui::px(-2000.0)),
    );
    let after = ui.bounds("settings-index-page-Backups").top();
    assert!(after < before, "the wheel scrolls the rows up");
    assert!(index_row_bottom_on_show(&mut ui));

    ui.click("settings-index-page-Backups");
    assert_eq!(ui.settings_frame().page, "Backups");
}

#[gpui::test]
fn at_medium_every_index_row_carries_its_icon(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);
    ui.press("g s");

    for page in [
        "General",
        "Display",
        "Units",
        "Institutions",
        "Accounts",
        "Categories",
        "Tags",
        "Payees",
        "Documents",
        "Inventory",
        "SyncServer",
        "Backups",
        "Logs",
        "About",
    ] {
        let row = ui.bounds(&format!("settings-index-page-{page}"));
        let icon = ui.bounds(&format!("settings-index-page-{page}-icon"));
        assert!(
            row.contains(&icon.center()) && icon.left() < row.center().x,
            "{page}'s icon leads its row"
        );
    }
}

#[gpui::test]
fn with_no_ledger_open_clicking_a_this_ledger_entry_is_refused(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    ui.press("g s");

    ui.click("settings-index-Ledger");
    let settings = ui.settings_frame();
    assert_eq!(settings.page, "General", "the page on show stays");
    assert_eq!(settings.status_message.as_deref(), Some(common::NO_LEDGER));
    ui.click("settings-index-About");
    assert_eq!(ui.settings_frame().page, "About");
}

#[gpui::test]
fn with_no_ledger_open_clicking_a_this_ledger_row_on_the_medium_index_is_refused(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    ui.resize_to(WindowSize::Medium);
    ui.press("g s");

    ui.click("settings-index-page-Payees");
    let settings = ui.settings_frame();
    assert_eq!(settings.page, "General");
    assert!(!settings.page_focused, "the index stays on show");
}

#[gpui::test]
fn at_x_large_the_pane_s_open_opens_the_page_under_the_cursor(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::XLarge);
    ui.press("g s j");
    assert!(ui.is_drawn("settings-index-pane-Display"));

    ui.click("settings-index-pane-open");

    let settings = ui.settings_frame();
    assert_eq!(settings.page, "Display");
    assert!(
        settings.page_focused,
        "the page has the keyboard, as enter leaves it"
    );
    assert!(ui.is_drawn("settings-page"));
    assert_eq!(settings.pane, None);
}

#[gpui::test]
fn at_x_large_the_pane_follows_a_click_on_the_index_s_row_into_its_page(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::XLarge);
    ui.press("g s");
    assert_eq!(ui.settings_frame().pane.as_deref(), Some("General"));

    ui.click("settings-index-page-Tags");
    assert_eq!(ui.settings_frame().page, "Tags");
    assert_eq!(ui.settings_frame().pane, None, "the page shows");

    ui.press("escape");
    assert_eq!(ui.settings_frame().pane.as_deref(), Some("Tags"));
    ui.click("settings-index-pane-open");
    assert_eq!(ui.settings_frame().page, "Tags");
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn at_large_no_pane_docks_beside_the_index(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Large);
    ui.press("g s");

    assert!(ui.is_drawn("settings-index-page"));
    assert!(!ui.is_drawn("settings-index-pane-open"));
    assert_eq!(ui.settings_frame().pane, None);
}

#[gpui::test]
fn with_no_ledger_open_a_refused_this_ledger_row_leaves_the_pane_on_its_page(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    ui.resize_to(WindowSize::XLarge);
    ui.press("g s j");
    assert_eq!(ui.settings_frame().pane.as_deref(), Some("Display"));

    ui.click("settings-index-page-Units");

    let settings = ui.settings_frame();
    assert_eq!(settings.status_message.as_deref(), Some(common::NO_LEDGER));
    assert_eq!(settings.pane.as_deref(), Some("Display"), "the pane stays");
    assert!(settings.pane_open_enabled);
    ui.click("settings-index-pane-open");
    assert_eq!(ui.settings_frame().page, "Display");
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn at_large_and_x_large_the_crumb_goes_back_to_the_index_with_no_caret(app: &mut TestAppContext) {
    for window_size in [WindowSize::Large, WindowSize::XLarge] {
        let mut ui = Harness::new(app);
        ui.resize_to(window_size);
        ui.press("g s");
        ui.click("settings-index-page-Units");
        assert_eq!(ui.settings_frame().page, "Units");
        assert!(ui.is_drawn("settings-crumb-index"), "{window_size:?}");
        assert!(!ui.is_drawn("settings-crumb-picker"), "{window_size:?}");

        ui.click("settings-crumb-index");

        assert!(ui.is_drawn("settings-index-page"), "{window_size:?}");
        assert_eq!(
            ui.settings_frame().page,
            "Units",
            "the cursor stays on the page"
        );
    }
}

#[gpui::test]
fn a_second_rail_click_and_the_crumb_each_record_one_place_that_the_top_bar_steps_through(
    app: &mut TestAppContext,
) {
    for home in ["primary-rail-Settings", "settings-crumb-index"] {
        let mut ui = on_settings(app);
        ui.click("settings-index-page-Tags");
        assert!(ui.settings_frame().page_focused, "{home}");

        ui.click(home);
        assert!(ui.is_drawn("settings-index-page"), "{home}");

        ui.click("topbar-back");
        let settings = ui.settings_frame();
        assert_eq!(settings.page, "Tags", "{home}");
        assert!(
            settings.page_focused,
            "Back from the index shows the page left, after {home}"
        );

        ui.click("topbar-back");
        let settings = ui.settings_frame();
        assert!(ui.is_drawn("settings-index-page"), "{home}");
        assert_eq!(
            settings.page, "Tags",
            "Back from a page opened from the index shows the index, its cursor on that page"
        );

        ui.click("topbar-back");
        assert_eq!(
            ui.noun(),
            Noun::Dashboard,
            "{home} recorded one place, the index"
        );

        ui.click("topbar-forward");
        ui.click("topbar-forward");
        ui.click("topbar-forward");
        let settings = ui.settings_frame();
        assert_eq!(ui.noun(), Noun::Settings);
        assert!(!settings.page_focused, "Forward shows the index again");
        assert!(ui.is_drawn("settings-index-page"), "{home}");
        assert_eq!(settings.page, "Tags");
    }
}
