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
    Harness::install_feeds(app, None, Some(device));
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
    Harness::install_feeds(app, Some(ledger), Some(device));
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
    assert!(ui.is_drawn("settings-price-sources-menu"));
    assert!(
        !ui.is_drawn("settings-price-sources-menu-fetch-now"),
        "Fetch now needs a Ledger"
    );
    ui.click("settings-price-sources-menu-test-source");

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
    ui.click("settings-price-sources-menu-fetch-now");

    assert_eq!(ledger.requests().len(), 1, "BTC is asked");
    assert!(device.requests().is_empty());
}

#[gpui::test]
fn the_menus_delete_is_offered_on_a_custom_source_only(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses));

    let coingecko = row(&mut ui, "CoinGecko");
    ui.right_click(&coingecko);
    assert!(ui.is_drawn("settings-price-sources-menu-edit-source"));
    assert!(!ui.is_drawn("settings-price-sources-menu-delete-source"));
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

fn on_sources(app: &mut TestAppContext) -> Harness<'_> {
    on_sources_at(app, WindowSize::Large)
}

fn on_sources_at(app: &mut TestAppContext, size: WindowSize) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.resize_to(size);
    ui.press("g s");
    ui.click("settings-index-PriceSources");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    ui
}

// Ported from the Units page's tests (#1859): the Price Source Dialogs and the key box, which the
// Units page's table used to open, drawn by the same Presenters from this page.

#[gpui::test]
fn a_built_ins_updates_control_and_save_button_rename_it(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    let row = row(&mut ui, "Frankfurter");
    ui.double_click(&row);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert!(ui.is_drawn("edit-built-in-source-facts"));

    ui.click("edit-built-in-source-updates-2");
    assert_eq!(ui.dialog_value("updates").as_deref(), Some("Daily"));
    ui.press("x");
    ui.click("edit-built-in-source-confirm");

    assert_eq!(ui.dialog(), None);
    let names: Vec<String> = page(&mut ui)
        .rows
        .into_iter()
        .map(|row| row.line.name)
        .collect();
    assert!(names.contains(&"Frankfurterx".to_string()));
}

#[gpui::test]
fn the_menus_test_entry_tests_the_source_and_its_edit_dialogs_button_tests_inline(
    app: &mut TestAppContext,
) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (transport, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        WindowSize::Large,
        (ledger, ledger_responses),
        (transport.clone(), responses),
    );
    let row = row(&mut ui, "CoinGecko");
    ui.right_click(&row);
    ui.click("settings-price-sources-menu-test-source");
    assert_eq!(ui.dialog(), None, "it tests in the background");
    assert_eq!(
        transport.urls(),
        ["https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=aud"]
    );
    transport.answer_last(404, "{}");
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    assert!(
        ui.toast_texts()
            .iter()
            .any(|text| text.starts_with("CoinGecko test: Not found")),
        "{:?}",
        ui.toast_texts()
    );

    ui.right_click(&row);
    ui.click("settings-price-sources-menu-edit-source");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    scroll_form_down(&mut ui);
    ui.click("price-source-test");
    assert_eq!(transport.requests().len(), 2);
    transport.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    // The price passed, so the test asks CoinGecko's history too.
    transport.answer_last(200, r#"{"prices":[[1781222400000,92000]]}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    assert_eq!(
        ui.dialog_value("test_history").as_deref(),
        Some("History \u{b7} 1 point \u{b7} newest Jun 12, 2026 \u{b7} 92,000.00 AUD")
    );
    assert_eq!(
        ui.dialog_value("test_heading").as_deref(),
        Some("Price found \u{b7} 0 ms")
    );
    assert!(
        ui.dialog_value("test_detail")
            .is_some_and(|detail| detail.starts_with("bitcoin \u{b7} 92,568.00 AUD \u{b7} tested ")),
    );
}

#[gpui::test]
fn clicking_add_price_source_opens_its_dialog(app: &mut TestAppContext) {
    let mut ui = on_sources(app);

    ui.click("settings-add-price-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
}

#[gpui::test]
fn clicking_a_custom_sources_headers_field_focuses_it_for_typing(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.click("settings-add-price-source");
    // Below the Note the body scrolls, so focus on Authentication brings Headers into view.
    ui.press("tab tab tab tab tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Auth"));

    ui.click("price-source-headers");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Headers"));
    ui.press("a : space b");

    assert_eq!(ui.dialog_value("headers").as_deref(), Some("a: b"));
}

#[gpui::test]
fn clicking_a_source_whose_round_failed_shows_its_reason_and_last_fetch(app: &mut TestAppContext) {
    let (transport, responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    Harness::install_feeds(
        app,
        Some((transport.clone(), responses)),
        Some((device, device_responses)),
    );
    let mut ui = Harness::arrange(app, |fakes| {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            "EUR".into(),
            "Euro".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            lib_core::UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: "frankfurter".into(),
                symbol: "EUR".into(),
            }),
        ));
    });
    ui.resize_to(WindowSize::XLarge);
    ui.press("g s");
    ui.click("settings-index-PriceSources");
    let (request, _) = transport.requests()[0].clone();
    transport.answer(
        request,
        lib_prices::TransportOutcome::Answered {
            status: 401,
            body: String::new(),
            retry_after: None,
        },
    );
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    let row = row(&mut ui, "Frankfurter");
    assert!(ui.is_drawn(&row.replace("row", "failed")));
    ui.click(&row);

    assert_eq!(selected(&mut ui), "Frankfurter");
    let view = page(&mut ui);
    let source = view
        .pane
        .expect("docked at X-Large")
        .groups
        .into_iter()
        .find_map(|group| match group {
            lib_units::presenter::PaneGroup::Source(source) => Some(source),
            _ => None,
        })
        .expect("a PRICE SOURCE group");
    let last_fetch = source
        .facts
        .iter()
        .find(|fact| fact.label == "Last fetch")
        .map(|fact| fact.value.as_str());
    assert_eq!(
        last_fetch,
        Some(
            "Failed just now · Key rejected: Frankfurter refused the API key · tries again in 24 hours"
        )
    );
}

#[gpui::test]
fn clicking_coingeckos_key_field_takes_a_demo_key_and_remove_key_clears_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_sources(app);
    let row = row(&mut ui, "CoinGecko");
    ui.double_click(&row);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert_eq!(
        ui.dialog_value("remove_key").as_deref(),
        Some(""),
        "no key yet"
    );

    ui.click("price-source-api-key");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    ui.press("d e m o");
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}")
    );
    ui.click("edit-built-in-source-confirm");
    assert_eq!(ui.dialog(), None);

    ui.double_click(&row);
    assert_eq!(
        ui.dialog_value("api_key_placeholder").as_deref(),
        Some("Key saved · leave blank to keep it")
    );
    ui.click("price-source-remove-key");
    assert_eq!(ui.dialog_value("remove_key").as_deref(), Some(""));
    assert_eq!(ui.dialog_value("api_key_placeholder").as_deref(), Some(""));
    ui.click("edit-built-in-source-confirm");
    assert_eq!(ui.dialog(), None);

    ui.double_click(&row);
    assert_eq!(
        ui.dialog_value("remove_key").as_deref(),
        Some(""),
        "the key went on Save"
    );
}

#[gpui::test]
fn clicking_the_eye_shows_the_typed_key_and_clicking_it_again_hides_it(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    let row = row(&mut ui, "CoinGecko");
    ui.double_click(&row);
    ui.click("price-source-api-key");
    ui.press("d e m o");

    ui.click("price-source-show-key");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ShowKey"));
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("true"));
    assert_eq!(ui.dialog_value("api_key").as_deref(), Some("demo"));

    ui.click("price-source-show-key");
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("false"));
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}")
    );

    ui.click("price-source-show-key");
    ui.click("edit-built-in-source-name");
    assert_eq!(
        ui.dialog_value("api_key_shown").as_deref(),
        Some("false"),
        "a click elsewhere hides it"
    );
}

#[gpui::test]
fn clicking_coingeckos_key_link_opens_its_developer_dashboard(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    let row = row(&mut ui, "CoinGecko");
    ui.double_click(&row);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));

    scroll_form_down(&mut ui);
    ui.click("price-source-key-link");
    assert_eq!(
        ui.cx.opened_url().as_deref(),
        Some("https://www.coingecko.com/en/developers/dashboard")
    );
    assert_eq!(
        ui.dialog(),
        Some("EditBuiltInPriceSource"),
        "the Dialog stays open"
    );
}

#[gpui::test]
fn the_history_sections_fields_and_series_take_clicks(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.click("settings-add-price-source");
    scroll_form_down(&mut ui);
    ui.click("price-source-history-request");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("HistoryRequest"));
    ui.press("/ h");
    assert_eq!(ui.dialog_value("history_request").as_deref(), Some("/h"));
    ui.click("price-source-series-shape-1");
    assert_eq!(
        ui.dialog_value("series_shape").as_deref(),
        Some("Keyed by date")
    );
    ui.click("price-source-series-path");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("SeriesPath"));
    ui.click("price-source-date-path");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("DatePath"));
    ui.click("price-source-history-price-path");
    assert_eq!(
        ui.dialog_value("field").as_deref(),
        Some("HistoryPricePath")
    );
    ui.click("price-source-series-shape-0");
    assert_eq!(
        ui.dialog_value("series_shape").as_deref(),
        Some("List of points")
    );
}

/// Wheels the open price source form's body down past its price request, as a person reaches the
/// fields under its fold.
fn scroll_form_down(ui: &mut Harness<'_>) {
    let body = ui.bounds("price-source-body").center();
    ui.scroll_at(body, gpui::point(gpui::px(0.0), gpui::px(-400.0)));
}

/// Opens CoinGecko's Edit Dialog and types `keys` (a `press` sequence) into its API key box,
/// leaving the box focused and the key hidden.
fn coingecko_key_typed<'a>(app: &'a mut TestAppContext, keys: &str) -> Harness<'a> {
    let mut ui = on_sources(app);
    let row = row(&mut ui, "CoinGecko");
    ui.double_click(&row);
    ui.click("price-source-api-key");
    ui.press(keys);
    ui
}

/// As [`coingecko_key_typed`], with the key shown by the eye and the box focused again, so the
/// drawn text is the key itself.
fn coingecko_key_shown<'a>(app: &'a mut TestAppContext, keys: &str) -> Harness<'a> {
    let mut ui = coingecko_key_typed(app, keys);
    ui.click("price-source-show-key");
    ui.click("price-source-api-key");
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("true"));
    ui
}

/// Where a click puts the caret before drawn character `index` of the API key box.
fn key_point(ui: &mut Harness<'_>, index: usize) -> gpui::Point<gpui::Pixels> {
    let drawn = ui.dialog_value("api_key").unwrap_or_default();
    ui.text_point("price-source-api-key", &drawn, index)
}

#[gpui::test]
fn a_click_in_the_key_box_places_the_caret_there(app: &mut TestAppContext) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("4"));

    let at = key_point(&mut ui, 2);
    ui.press_at(at);
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("2"));
    assert_eq!(ui.dialog_value("api_key_selection").as_deref(), Some(""));
}

#[gpui::test]
fn a_click_on_the_unfocused_key_box_focuses_it_with_the_caret_at_the_click(
    app: &mut TestAppContext,
) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    ui.click("edit-built-in-source-name");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Name"));

    let at = key_point(&mut ui, 1);
    ui.press_at(at);
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("1"));
}

#[gpui::test]
fn a_drag_in_the_key_box_selects_what_it_crosses(app: &mut TestAppContext) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    let (from, to) = (key_point(&mut ui, 1), key_point(&mut ui, 3));
    ui.drag(from, to);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("1..3")
    );
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("3"));
}

#[gpui::test]
fn a_drag_past_the_key_boxs_edges_selects_to_the_end_and_the_start(app: &mut TestAppContext) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    let from = key_point(&mut ui, 1);
    let text = ui.bounds("price-source-api-key-text");
    let past_end = gpui::point(
        text.right() + gpui::px(200.0),
        text.bottom() + gpui::px(80.0),
    );
    ui.drag(from, past_end);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("1..4"),
        "the drag kept going outside the box"
    );

    let from = key_point(&mut ui, 2);
    let past_start = gpui::point(text.left() - gpui::px(60.0), text.top() - gpui::px(40.0));
    ui.drag(from, past_start);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("0..2")
    );
}

#[gpui::test]
fn a_shift_click_in_the_key_box_extends_the_selection(app: &mut TestAppContext) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    let at = key_point(&mut ui, 1);
    ui.press_at(at);
    let to = key_point(&mut ui, 3);
    ui.mouse_press(to, gpui::MouseButton::Left, gpui::Modifiers::shift(), 1);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("1..3")
    );
}

#[gpui::test]
fn a_double_click_selects_a_word_of_a_shown_key_and_all_of_a_hidden_one(app: &mut TestAppContext) {
    let mut ui = coingecko_key_shown(app, "a b space c d");
    let at = key_point(&mut ui, 4);
    ui.press_at(at);
    ui.mouse_press(at, gpui::MouseButton::Left, gpui::Modifiers::none(), 2);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("3..5")
    );

    ui.click("price-source-show-key");
    ui.click("price-source-api-key");
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("false"));
    let at = key_point(&mut ui, 4);
    ui.press_at(at);
    ui.mouse_press(at, gpui::MouseButton::Left, gpui::Modifiers::none(), 2);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("0..5"),
        "a hidden key is one word"
    );
}

#[gpui::test]
fn a_triple_click_in_the_key_box_selects_all_of_it(app: &mut TestAppContext) {
    let mut ui = coingecko_key_shown(app, "a b space c d");
    let at = key_point(&mut ui, 1);
    for click_count in 1..=3 {
        ui.mouse_press(
            at,
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
            click_count,
        );
    }
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("0..5")
    );
}

/// The Linux primary selection's text, as another app's middle-click would paste it.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn primary(ui: &mut Harness<'_>) -> Option<String> {
    ui.cx
        .update(|_, cx| cx.read_from_primary())
        .and_then(|item| item.text())
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn set_primary(ui: &mut Harness<'_>, text: &str) {
    ui.cx
        .update(|_, cx| cx.write_to_primary(gpui::ClipboardItem::new_string(text.to_string())));
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[gpui::test]
fn selecting_a_shown_key_writes_the_primary_selection(app: &mut TestAppContext) {
    let mut ui = coingecko_key_shown(app, "d e m o");
    set_primary(&mut ui, "before");
    let (from, to) = (key_point(&mut ui, 0), key_point(&mut ui, 2));
    ui.drag(from, to);
    assert_eq!(primary(&mut ui).as_deref(), Some("de"));

    ui.press("ctrl-a");
    assert_eq!(
        primary(&mut ui).as_deref(),
        Some("demo"),
        "a keyboard selection writes it too"
    );

    ui.press("right");
    assert_eq!(
        primary(&mut ui).as_deref(),
        Some("demo"),
        "clearing the selection leaves it"
    );
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[gpui::test]
fn selecting_a_hidden_key_leaves_the_primary_selection(app: &mut TestAppContext) {
    let mut ui = coingecko_key_typed(app, "d e m o");
    set_primary(&mut ui, "before");
    let (from, to) = (key_point(&mut ui, 0), key_point(&mut ui, 2));
    ui.drag(from, to);
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("0..2")
    );
    ui.press("ctrl-a");
    assert_eq!(primary(&mut ui).as_deref(), Some("before"));
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[gpui::test]
fn a_middle_click_pastes_the_primary_selection_at_the_click(app: &mut TestAppContext) {
    let mut ui = coingecko_key_shown(app, "d e m o");
    ui.press("ctrl-a");
    set_primary(&mut ui, "XY");

    let at = key_point(&mut ui, 2);
    let none = gpui::Modifiers::none();
    ui.cx
        .simulate_mouse_down(at, gpui::MouseButton::Middle, none);
    ui.cx.simulate_mouse_up(at, gpui::MouseButton::Middle, none);
    ui.cx.run_until_parked();

    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some("deXYmo"),
        "the selection was cleared, not replaced"
    );
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("4"));
}

#[gpui::test]
fn the_plus_adds_a_request_less_source_whose_menu_offers_no_test(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device.clone(), responses));

    ui.click("settings-add-price-source");
    ui.click("price-source-name");
    ui.type_word("House");
    ui.click("price-source-note");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Note"));
    ui.type_word("valuation");
    ui.click("add-price-source-confirm");

    assert_eq!(ui.dialog(), None, "{:?}", ui.dialog_value("refusal"));
    assert!(
        ui.conf().contains(
            "[Price-Source-house]\nname = \"House\"\nupdates = daily\nnote = \"valuation\"\n"
        ),
        "{}",
        ui.conf()
    );
    let house = row(&mut ui, "House");
    ui.right_click(&house);
    assert!(ui.is_drawn("settings-price-sources-menu-edit-source"));
    assert!(ui.is_drawn("settings-price-sources-menu-delete-source"));
    assert!(
        !ui.is_drawn("settings-price-sources-menu-test-source"),
        "a request-less source has nothing to test"
    );
    assert!(device.requests().is_empty());
}
