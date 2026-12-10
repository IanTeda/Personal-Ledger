//! Settings › Price Sources driven by keys (#1858): a This device page, reached by the palette's
//! `:settings price-sources` and `[` / `]` with or without a Ledger open, its table's VALUES and
//! LAST UPDATED reading the Open Ledger, `n`, `e`, `d`, `t` and `f` with their Unavailable cases,
//! the Dialogs, Fetch now, the docked pane's ACTIVITY at X-Large, and a Ledger opening and closing
//! on the page. Every Test runs through the device's own feed, never the Ledger's.

use super::common;
use bin_desktop::{
    Started, WindowSize, persistence::PersistedState,
    shell::router::SettingsPriceSourcesPageSnapshot,
};
use common::{Device, Harness, config_for, new_ledger};
use gpui::TestAppContext;
use lib_prices::fake::FakeTransport;

type Channel = (
    FakeTransport,
    std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
);

fn page(ui: &mut Harness<'_>) -> SettingsPriceSourcesPageSnapshot {
    ui.settings::<SettingsPriceSourcesPageSnapshot>()
}

/// Settings on Price Sources through the palette, the page focused.
fn to_price_sources(ui: &mut Harness<'_>) {
    ui.press(": s e t t i n g s space p r i c e - s o u r c e s enter");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    assert!(ui.settings_frame().page_focused);
}

/// The selected row's name.
fn selected(ui: &mut Harness<'_>) -> String {
    page(ui)
        .rows
        .into_iter()
        .find(|row| row.line.selected)
        .map(|row| row.line.name)
        .unwrap_or_default()
}

/// Moves the selection to the row named `name`.
fn select(ui: &mut Harness<'_>, name: &str) {
    ui.press("g g");
    for _ in 0..page(ui).rows.len() {
        if selected(ui) == name {
            return;
        }
        ui.press("j");
    }
    assert_eq!(selected(ui), name);
}

fn type_word(ui: &mut Harness<'_>, word: &str) {
    let keys: Vec<String> = word.chars().map(|ch| ch.to_string()).collect();
    ui.press(&keys.join(" "));
}

fn visible_toasts(ui: &mut Harness<'_>) -> Vec<String> {
    ui.toast_texts()
}

/// The Shell on the Sample Ledger, fetching through `ledger` and testing through `device`.
fn on_ledger<'a>(app: &'a mut TestAppContext, ledger: Channel, device: Channel) -> Harness<'a> {
    Harness::install_feeds(app, vec![ledger, device]);
    Harness::arrange(app, |_| {})
}

/// The Shell with no Ledger open, its device holding `sources`, testing through `device`.
fn without_ledger<'a>(
    app: &'a mut TestAppContext,
    device: Channel,
    sources: Vec<lib_prices::PriceSourceRecord>,
) -> Harness<'a> {
    Harness::install_feeds(app, vec![device]);
    Harness::starting_on(
        app,
        Started::NoLedger,
        PersistedState::default(),
        Device {
            sources,
            ..Device::default()
        },
    )
}

/// One Custom source, Broker, which no Unit uses.
fn broker() -> Vec<lib_prices::PriceSourceRecord> {
    let mut records = Vec::new();
    lib_prices::add_custom_source(
        &mut records,
        "Broker".into(),
        lib_prices::Endpoint {
            address: "https://rates.example".to_string().into(),
            request: "/{symbol}".to_string().into(),
            price_path: "/price".to_string().into(),
            auth: lib_prices::PriceSourceAuth::None,
            headers: Vec::new().into(),
            batch: None,
            history: None,
        },
        lib_units::Updates::Daily,
    );
    records
}

#[gpui::test]
fn the_palette_opens_the_page_on_the_open_ledgers_values(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    to_price_sources(&mut ui);

    let view = page(&mut ui);
    let rows: Vec<_> = view
        .rows
        .iter()
        .map(|row| (row.line.name.as_str(), row.values.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("CoinGecko", "BTC"),
            ("Frankfurter", "\u{2014}"),
            ("Manual entry", "AUD, VAS"),
            ("Yahoo Finance", "\u{2014}"),
        ]
    );
    assert_eq!(view.heading_note, "this device \u{b7} 4 price sources");
    assert_eq!(view.rows[0].line.last_updated, "5 minutes ago");
    assert!(view.ledger_open);
    let conf = ui.conf_path();
    assert_eq!(
        ui.status_right(WindowSize::Large),
        conf.to_string_lossy(),
        "a This device page names the configuration file"
    );
}

#[gpui::test]
fn with_no_ledger_open_the_page_stands_with_values_and_last_updated_blank(
    app: &mut TestAppContext,
) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses), Vec::new());
    to_price_sources(&mut ui);

    assert!(!ui.refused_without_ledger());
    let view = page(&mut ui);
    assert!(!view.ledger_open);
    assert!(view.rows.iter().all(|row| row.values.is_empty()));
    let coingecko = &view.rows[0];
    assert_eq!(coingecko.line.name, "CoinGecko");
    assert_eq!(coingecko.line.last_updated, "");
}

#[gpui::test]
fn brackets_step_from_ai_assistants_to_price_sources_and_on_to_logs(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses), Vec::new());
    ui.resize_to(WindowSize::Medium);
    ui.press(": s e t t i n g s space a i - a s s i s t a n t s enter");
    assert_eq!(ui.settings_frame().page, "AiAssistants");

    ui.press("]");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    ui.press("]");
    assert_eq!(ui.settings_frame().page, "Logs");
    ui.press("[");
    assert_eq!(ui.settings_frame().page, "PriceSources");
}

#[gpui::test]
fn n_opens_add_price_source_and_its_save_lands_in_the_table(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses), Vec::new());
    to_price_sources(&mut ui);

    ui.press("n");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    type_word(&mut ui, "broker");
    ui.press("tab tab");
    type_word(&mut ui, "h");
    ui.press("tab");
    type_word(&mut ui, "p");
    ui.press("tab");
    type_word(&mut ui, "q");
    ui.press("enter");

    assert_eq!(ui.dialog(), None, "{:?}", ui.dialog_value("refusal"));
    assert!(
        page(&mut ui)
            .rows
            .iter()
            .any(|row| row.line.name == "broker")
    );
    assert!(ui.conf().contains("[Price-Source-broker]"), "{}", ui.conf());
}

#[gpui::test]
fn e_edits_a_built_in_and_is_unavailable_on_manual_entry(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    to_price_sources(&mut ui);

    select(&mut ui, "Frankfurter");
    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    ui.press("escape");

    select(&mut ui, "Manual entry");
    let actions: Vec<_> = page(&mut ui)
        .hints
        .into_iter()
        .map(|hint| hint.chord)
        .collect();
    for key in ["e", "d", "t", "f"] {
        assert!(!actions.contains(&key.to_string()), "{key} in {actions:?}");
    }
    ui.press("e d t f");
    assert_eq!(ui.dialog(), None, "Manual entry offers none of them");
}

#[gpui::test]
fn d_deletes_a_custom_source_with_no_ledger_open_naming_no_units(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses), broker());
    to_price_sources(&mut ui);

    select(&mut ui, "CoinGecko");
    ui.press("d");
    assert_eq!(ui.dialog(), None, "a built-in is never deleted");

    select(&mut ui, "Broker");
    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"));
    assert_eq!(
        ui.dialog_value("warning").as_deref(),
        Some(
            "Units linked to it in any Ledger will read Not on this device until you add it again."
        )
    );
    type_word(&mut ui, "Broker");
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert!(
        page(&mut ui)
            .rows
            .iter()
            .all(|row| row.line.name != "Broker")
    );
}

#[gpui::test]
fn t_tests_the_first_linked_units_symbol_through_the_devices_feed(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger.clone(), ledger_responses),
        (device.clone(), device_responses),
    );
    to_price_sources(&mut ui);
    select(&mut ui, "CoinGecko");

    ui.press("t");

    let urls = device.urls();
    assert_eq!(urls.len(), 1, "through the device's tests");
    assert!(urls[0].contains("ids=bitcoin"), "{}", urls[0]);
    assert!(ledger.requests().is_empty(), "never the Ledger's feed");

    device.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    assert!(
        visible_toasts(&mut ui)
            .iter()
            .any(|toast| toast.starts_with("CoinGecko works: bitcoin")),
        "{:?}",
        visible_toasts(&mut ui)
    );
}

#[gpui::test]
fn t_with_no_ledger_open_tests_a_built_ins_popular_symbol(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device.clone(), responses), Vec::new());
    to_price_sources(&mut ui);
    select(&mut ui, "Frankfurter");

    ui.press("t");

    assert_eq!(device.urls().len(), 1, "{:?}", device.urls());
    device.answer_last(200, r#"{"base":"USD","quote":"AUD","rate":1.52}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    assert!(
        visible_toasts(&mut ui)
            .iter()
            .any(|toast| toast.starts_with("Frankfurter works:")),
        "a test lands with no Ledger open: {:?}",
        visible_toasts(&mut ui)
    );
}

#[gpui::test]
fn t_on_a_custom_source_no_unit_uses_opens_its_edit_dialog_on_symbol(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device.clone(), responses), broker());
    to_price_sources(&mut ui);
    select(&mut ui, "Broker");

    ui.press("t");

    assert_eq!(ui.dialog(), Some("EditPriceSource"));
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Symbol"));
    assert!(device.requests().is_empty());
}

#[gpui::test]
fn f_fetches_the_open_ledgers_units_on_the_source(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger.clone(), ledger_responses),
        (device.clone(), device_responses),
    );
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);
    select(&mut ui, "CoinGecko");
    assert!(
        page(&mut ui).hints.iter().any(|hint| hint.chord == "f"),
        "f is offered with a Ledger open"
    );

    ui.press("f");

    assert_eq!(ledger.requests().len(), 1, "BTC is asked");
    assert!(device.requests().is_empty());
    assert!(
        visible_toasts(&mut ui).contains(&"Fetching prices from CoinGecko\u{2026}".to_string())
    );

    select(&mut ui, "Frankfurter");
    ui.press("f");
    assert_eq!(ledger.requests().len(), 1, "no Unit uses Frankfurter");
    assert_eq!(
        ui.read(bin_desktop::shell::router::Root::status_message)
            .as_deref(),
        Some("No active Unit uses Frankfurter")
    );
}

#[gpui::test]
fn f_with_no_ledger_open_is_unavailable(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device.clone(), responses), Vec::new());
    to_price_sources(&mut ui);
    select(&mut ui, "CoinGecko");
    assert!(!page(&mut ui).hints.iter().any(|hint| hint.chord == "f"));

    ui.press("f");

    assert!(device.requests().is_empty());
    assert!(ui.refused_without_ledger());
}

#[gpui::test]
fn the_palettes_price_sources_commands_run_and_fetch_needs_a_ledger(app: &mut TestAppContext) {
    let (device, responses) = FakeTransport::channel();
    let mut ui = without_ledger(app, (device, responses), Vec::new());

    ui.press(": p r i c e - s o u r c e s space n e w enter");
    assert_eq!(ui.settings_frame().page, "PriceSources");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    ui.press("escape");

    ui.press(": p r i c e - s o u r c e s space f e t c h");
    let palette = ui
        .read(|shell| shell.palette_snapshot())
        .expect("the palette is open");
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NoOpenLedger),
        "{:?}",
        palette.matches
    );
    ui.press("enter");
    assert!(
        ui.read(|shell| shell.palette_snapshot()).is_some(),
        "enter runs nothing"
    );
}

#[gpui::test]
fn at_x_large_the_pane_shows_the_source_and_activity_keeps_each_outcome(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger.clone(), ledger_responses),
        (device, device_responses),
    );
    ui.resize_to(WindowSize::XLarge);
    to_price_sources(&mut ui);
    select(&mut ui, "CoinGecko");
    assert!(page(&mut ui).pane.is_some(), "docked at X-Large");

    ui.press("f");

    let activity = page(&mut ui).activity;
    assert_eq!(
        activity[0].text,
        "Fetching CoinGecko into My-Personal-Ledger.pldb"
    );
    assert!(
        !visible_toasts(&mut ui).contains(&"Fetching prices from CoinGecko\u{2026}".to_string()),
        "docked, ACTIVITY says it"
    );
}

#[gpui::test]
fn a_ledger_closing_and_opening_keeps_the_page_its_selection_and_activity(
    app: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let household = dir.path().join("household.pldb");
    new_ledger(&household);
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, responses) = FakeTransport::channel();
    Harness::install_feeds(app, vec![(ledger, ledger_responses), (device, responses)]);
    let started = bin_desktop::start_on(&config_for(&household), common::today());
    assert!(matches!(started, Started::Opened { .. }));
    let mut ui = Harness::starting(app, started, PersistedState::default());
    ui.browse_from(dir.path());
    ui.resize_to(WindowSize::XLarge);
    to_price_sources(&mut ui);
    select(&mut ui, "Yahoo Finance");
    ui.press("t");
    let before = page(&mut ui).activity;
    assert!(!before.is_empty(), "the test is in ACTIVITY");
    assert!(page(&mut ui).ledger_open);

    ui.press(": c l o s e enter");

    assert_eq!(ui.settings_frame().page, "PriceSources", "the page stays");
    assert_eq!(selected(&mut ui), "Yahoo Finance");
    let closed = page(&mut ui);
    assert!(!closed.ledger_open);
    assert_eq!(closed.activity, before);
    assert!(closed.rows.iter().all(|row| row.values.is_empty()));
    assert_eq!(ui.ledger_path(), None);

    ui.press(": o p e n enter");
    ui.click("explorer-row-0");
    ui.click("explorer-open");
    assert_eq!(ui.ledger_path(), Some(household));
    ui.press(": s e t t i n g s space p r i c e - s o u r c e s enter");
    assert_eq!(selected(&mut ui), "Yahoo Finance");
    let reopened = page(&mut ui);
    assert!(reopened.ledger_open);
    assert_eq!(reopened.activity, before);
    assert_eq!(
        reopened
            .rows
            .iter()
            .find(|row| row.line.name == "CoinGecko")
            .map(|row| row.values.as_str()),
        Some("BTC")
    );
}
