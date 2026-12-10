//! Settings › Price Sources driven by the pointer (#1858): its index entry with no Ledger open, the
//! **+** opening Add price source, a row's click, double-click and right-click menu (DESKTOP-211),
//! the menu's Test through the device's own feed and Fetch now only with a Ledger open, and the
//! docked pane's buttons at X-Large.

#![expect(
    clippy::expect_used,
    reason = "a test's fixtures are known to hold what it asks for"
)]

use super::common;
use bin_desktop::{
    Started, WindowSize, persistence::PersistedState,
    shell::router::SettingsPriceSourcesPageSnapshot,
};
use common::{Device, Harness};
use gpui::TestAppContext;
use lib_prices::fake::FakeTransport;

type Channel = (
    FakeTransport,
    std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
);

fn page(ui: &mut Harness<'_>) -> SettingsPriceSourcesPageSnapshot {
    ui.settings::<SettingsPriceSourcesPageSnapshot>()
}

/// The row of the source named `name`'s selector.
fn row(ui: &mut Harness<'_>, name: &str) -> String {
    let index = page(ui)
        .rows
        .iter()
        .position(|row| row.line.name == name)
        .expect("a source by that name is listed");
    format!("price-source-row-{index}")
}

fn selected(ui: &mut Harness<'_>) -> String {
    page(ui)
        .rows
        .into_iter()
        .find(|row| row.line.selected)
        .map(|row| row.line.name)
        .unwrap_or_default()
}

/// The Shell at Large with no Ledger open, testing through `device`, on Settings › Price Sources
/// opened from its index entry.
fn without_ledger<'a>(app: &'a mut TestAppContext, device: Channel) -> Harness<'a> {
    Harness::install_feeds(app, vec![device]);
    let mut ui = Harness::starting_on(
        app,
        Started::NoLedger,
        PersistedState::default(),
        Device::default(),
    );
    ui.resize_to(WindowSize::Large);
    ui.press("g s");
    ui.click("settings-index-PriceSources");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    ui
}

/// The Shell at `size` on the Sample Ledger, fetching through `ledger` and testing through
/// `device`, on Settings › Price Sources.
fn on_ledger<'a>(
    app: &'a mut TestAppContext,
    size: WindowSize,
    ledger: Channel,
    device: Channel,
) -> Harness<'a> {
    Harness::install_feeds(app, vec![ledger, device]);
    let mut ui = Harness::arrange(app, |_| {});
    ui.resize_to(size);
    ui.press("g s");
    ui.click("settings-index-PriceSources");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    ui
}

#[gpui::test]
fn the_index_entry_opens_the_page_with_no_ledger_open(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses));
    assert!(!page(&mut ui).ledger_open);
    assert!(ui.is_drawn("settings-price-sources-page-table"));
    assert!(ui.is_drawn("price-sources-note"));
}

#[gpui::test]
fn the_plus_opens_add_price_source(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses));

    ui.click("settings-add-price-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    ui.click("add-price-source-cancel");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn a_click_selects_a_row_and_a_double_click_edits_it(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses));

    let frankfurter = row(&mut ui, "Frankfurter");
    ui.click(&frankfurter);
    assert_eq!(selected(&mut ui), "Frankfurter");

    ui.double_click(&frankfurter);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    ui.click("edit-built-in-source-cancel");
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn the_menus_test_runs_through_the_devices_feed_and_offers_no_fetch_without_a_ledger(
    app: &mut TestAppContext,
) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device.clone(), responses));
    let coingecko = row(&mut ui, "CoinGecko");

    ui.right_click(&coingecko);
    assert!(ui.is_drawn("settings-units-menu"));
    assert!(
        !ui.is_drawn("settings-units-menu-fetch-now"),
        "Fetch now needs a Ledger"
    );
    ui.click("settings-units-menu-test-source");

    assert_eq!(ui.dialog(), None, "it tests in the background");
    assert_eq!(device.urls().len(), 1);
    device.answer_last(404, "{}");
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.starts_with("CoinGecko test: Not found")),
        "{:?}",
        ui.toast_texts()
    );
}

#[gpui::test]
fn the_menus_fetch_now_fetches_the_open_ledgers_units(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        WindowSize::Large,
        (ledger.clone(), ledger_responses),
        (device.clone(), device_responses),
    );
    let coingecko = row(&mut ui, "CoinGecko");

    ui.right_click(&coingecko);
    ui.click("settings-units-menu-fetch-now");

    assert_eq!(ledger.requests().len(), 1, "BTC is asked");
    assert!(device.requests().is_empty());
}

#[gpui::test]
fn the_menus_delete_is_offered_on_a_custom_source_only(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses));

    let manual = row(&mut ui, "Manual entry");
    ui.right_click(&manual);
    assert_eq!(
        page(&mut ui).menu,
        None,
        "with no Ledger open Manual entry offers nothing"
    );

    let coingecko = row(&mut ui, "CoinGecko");
    ui.right_click(&coingecko);
    assert!(ui.is_drawn("settings-units-menu-edit-source"));
    assert!(!ui.is_drawn("settings-units-menu-delete-source"));
}

#[gpui::test]
fn at_x_large_the_panes_edit_button_opens_the_source(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        WindowSize::XLarge,
        (ledger, ledger_responses),
        (device, device_responses),
    );
    let coingecko = row(&mut ui, "CoinGecko");
    ui.click(&coingecko);
    assert!(ui.is_drawn("units-detail-pane"));

    ui.click("units-pane-edit-source");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
}
