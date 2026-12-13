//! Settings › Price Sources driven by keys (#1858): a This device page, reached by the palette's
//! `:settings price-sources` and `[` / `]` with or without a Ledger open, its table's VALUES and
//! LAST UPDATED reading the Open Ledger, `n`, `e`, `d`, `t` and `f` with their Unavailable cases,
//! the Dialogs, Fetch now, the docked pane's ACTIVITY at X-Large, and a Ledger opening and closing
//! on the page. Every Test runs through the device's own feed, never the Ledger's.

use super::common;
use bin_desktop::{
    Started, WindowSize, WindowSizeExt, persistence::PersistedState,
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

fn status_message(ui: &mut Harness<'_>) -> Option<String> {
    ui.read(|shell| shell.status_message())
}

/// The Shell on the Sample Ledger, fetching through `ledger` and testing through `device`.
fn on_ledger<'a>(app: &'a mut TestAppContext, ledger: Channel, device: Channel) -> Harness<'a> {
    Harness::install_feeds(app, Some(ledger), Some(device));
    Harness::arrange(app, |_| {})
}

/// The Shell with no Ledger open, its device holding `sources`, testing through `device`.
fn without_ledger<'a>(
    app: &'a mut TestAppContext,
    device: Channel,
    sources: Vec<lib_prices::PriceSourceRecord>,
) -> Harness<'a> {
    Harness::install_feeds(app, None, Some(device));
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
            ("Yahoo Finance", "\u{2014}"),
        ]
    );
    assert_eq!(view.heading_note, "this device \u{b7} 3 price sources");
    assert!(
        view.note
            .ends_with("A unit with no source is priced by hand in Set price on Units."),
        "{}",
        view.note
    );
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
    ui.type_word("broker");
    ui.press("tab tab tab");
    ui.type_word("h");
    ui.press("tab");
    ui.type_word("p");
    ui.press("tab");
    ui.type_word("q");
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
fn e_edits_a_built_in(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    to_price_sources(&mut ui);

    select(&mut ui, "Frankfurter");
    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    ui.press("escape");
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
    ui.type_word("Broker");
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
        ui.toast_texts()
            .iter()
            .any(|toast| toast.starts_with("CoinGecko works: bitcoin")),
        "{:?}",
        ui.toast_texts()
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
        ui.toast_texts()
            .iter()
            .any(|toast| toast.starts_with("Frankfurter works:")),
        "a test lands with no Ledger open: {:?}",
        ui.toast_texts()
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
        ui.toast_texts()
            .contains(&"Fetching prices from CoinGecko\u{2026}".to_string())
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
        !ui.toast_texts()
            .contains(&"Fetching prices from CoinGecko\u{2026}".to_string()),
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
    Harness::install_feeds(
        app,
        Some((ledger, ledger_responses)),
        Some((device, responses)),
    );
    let started = bin_desktop::start_on(
        &config_for(&household),
        &bin_desktop::persistence::StateFile::load(None),
        common::today(),
    );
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

/// The page at Large with keyboard focus on it, no Ledger arrangement.
fn on_sources(app: &mut TestAppContext) -> Harness<'_> {
    on_sources_at(app, WindowSize::Large)
}

fn on_sources_at(app: &mut TestAppContext, size: WindowSize) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.resize_to(size);
    to_price_sources(&mut ui);
    ui
}

/// Every source's name, in table order.
fn source_names(ui: &mut Harness<'_>) -> Vec<String> {
    page(ui).rows.into_iter().map(|row| row.line.name).collect()
}

// Ported from the Units page's tests (#1859): the Price Source Dialogs' Views, which the Units
// page's table used to open, drawn by the same Presenters from this page.

#[gpui::test]
fn a_custom_price_source_is_added_by_typing_tab_and_left_right(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.press("n");
    ui.type_word("broker");
    ui.press("tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Note"));
    ui.press("tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Updates"));
    ui.press("left");
    assert_eq!(ui.dialog_value("updates").as_deref(), Some("Hourly"));
    ui.press("tab");
    ui.type_word("https://b.example");
    ui.press("tab");
    ui.type_word("/p");
    ui.press("tab");
    ui.type_word("/v");
    ui.press("tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Headers"));
    ui.press("tab right");
    assert_eq!(ui.dialog_value("auth").as_deref(), Some("API key"));
    ui.press("tab");
    ui.type_word("key");
    ui.press("tab");
    ui.type_word("secret");
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"),
        "drawn masked"
    );
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    let names = source_names(&mut ui);
    assert!(names.contains(&"broker".to_string()));
}

/// The X-Large pane's PRICE SOURCE facts for the selected row, as `(label, value)`.
#[expect(
    clippy::expect_used,
    reason = "test helper: a pane missing at X-Large should fail the test loudly"
)]
fn source_facts(ui: &mut Harness<'_>) -> Vec<(String, String)> {
    pane_source_facts(ui)
        .expect("a PRICE SOURCE group in the docked pane")
        .into_iter()
        .map(|fact| (fact.label, fact.value))
        .collect()
}

/// The facts of the PRICE SOURCE group in the docked pane, if it draws one.
fn pane_source_facts(ui: &mut Harness<'_>) -> Option<Vec<lib_units::presenter::Fact>> {
    use lib_units::presenter::PaneGroup;
    page(ui)
        .pane?
        .groups
        .into_iter()
        .find_map(|group| match group {
            PaneGroup::Source(source) => Some(source.facts),
            _ => None,
        })
}

fn api_key_fact(ui: &mut Harness<'_>) -> Option<String> {
    source_facts(ui)
        .into_iter()
        .find_map(|(label, value)| (label == "API key").then_some(value))
}

/// Adds a Custom source named `name` taking an API key in a parameter, its key `key`, and selects
/// it.
fn add_keyed_source(ui: &mut Harness<'_>, name: &str, key: &str) {
    ui.press("n");
    ui.type_word(name);
    ui.press("tab tab tab");
    ui.type_word("https://b.example");
    ui.press("tab");
    ui.type_word("/p");
    ui.press("tab");
    ui.type_word("/v");
    ui.press("tab tab right tab");
    ui.type_word("apikey");
    ui.press("tab");
    ui.type_word(key);
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    ui.press("G");
    for _ in 0..5 {
        if selected(ui) == name {
            break;
        }
        ui.press("k");
    }
    assert_eq!(selected(ui), name);
}

#[gpui::test]
fn a_saved_key_shows_only_as_the_placeholder_and_remove_key_clears_it_on_save(
    app: &mut TestAppContext,
) {
    let mut ui = on_sources_at(app, WindowSize::XLarge);
    add_keyed_source(&mut ui, "broker", "s3cret");
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Saved"));
    assert!(
        ui.conf()
            .contains("[Price-Source-broker]\nname = \"broker\"\n"),
        "the source lands in this device's file: {}",
        ui.conf()
    );
    assert!(
        ui.conf().contains("api_key = \"s3cret\"\n"),
        "{}",
        ui.conf()
    );

    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditPriceSource"));
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some(""),
        "never shown"
    );
    assert_eq!(
        ui.dialog_value("api_key_placeholder").as_deref(),
        Some("Key saved · leave blank to keep it")
    );
    assert_eq!(ui.dialog_value("remove_key").as_deref(), Some("Remove key"));
    // From Updates, Name being read-only, past the key box and its eye.
    ui.press("tab tab tab tab tab tab tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("RemoveKey"));
    ui.press("enter");
    assert_eq!(
        ui.dialog(),
        Some("EditPriceSource"),
        "Remove key waits for Save"
    );
    assert_eq!(ui.dialog_value("remove_key").as_deref(), Some(""));
    assert_eq!(ui.dialog_value("api_key_placeholder").as_deref(), Some(""));
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Not set"));
    assert!(ui.conf().contains("[Price-Source-broker]"), "{}", ui.conf());
    assert!(!ui.conf().contains("api_key"), "{}", ui.conf());
}

#[gpui::test]
fn blank_keeps_a_saved_key_and_typed_text_replaces_it_masked(app: &mut TestAppContext) {
    let mut ui = on_sources_at(app, WindowSize::XLarge);
    add_keyed_source(&mut ui, "broker", "s3cret");

    ui.press("e enter");
    assert_eq!(ui.dialog(), None);
    assert_eq!(
        api_key_fact(&mut ui).as_deref(),
        Some("Saved"),
        "blank keeps it"
    );

    ui.press("e tab tab tab tab tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    ui.type_word("n3w");
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some("\u{2022}\u{2022}\u{2022}")
    );
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Saved"));
    assert!(ui.conf().contains("api_key = \"n3w\"\n"), "{}", ui.conf());
    assert!(!ui.conf().contains("s3cret"), "replaced, not added");
}

#[gpui::test]
fn coingeckos_edit_dialog_takes_its_optional_demo_key(app: &mut TestAppContext) {
    let mut ui = on_sources_at(app, WindowSize::XLarge);
    for _ in 0..5 {
        if selected(&mut ui) == "CoinGecko" {
            break;
        }
        ui.press("j");
    }
    assert_eq!(selected(&mut ui), "CoinGecko");
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Not set"));

    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert_eq!(
        ui.dialog_value("key_note").as_deref(),
        Some("Optional. Without a key CoinGecko is asked keyless, at a lower call limit.")
    );
    assert_eq!(
        ui.dialog_value("key_help").as_deref(),
        Some(
            "To get a free Demo key, sign up at CoinGecko, open the Developer Dashboard, choose + \
             Add New Key and paste the key here. Open CoinGecko's Developer Dashboard \
             <https://www.coingecko.com/en/developers/dashboard>"
        )
    );
    ui.press("tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    ui.type_word("CG-demo");
    ui.press("enter");

    assert_eq!(ui.dialog(), None);
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Saved"));
    assert!(
        ui.conf()
            .contains("[Price-Source-coingecko]\nname = \"CoinGecko\"\nupdates = every_15_minutes\napi_key = \"CG-demo\"\n"),
        "a built-in's first key gives it a section on its defaults: {}",
        ui.conf()
    );
}

/// The file above the user's that sets CoinGecko and a Custom source, Site, as an administrator's
/// system file would.
const ABOVE: &str = "[Price-Source-coingecko]\nname = \"Coins\"\nupdates = daily\napi_key = \"CG-site\"\n\n\
                     [Price-Source-site]\nname = \"Site\"\nupdates = daily\n\
                     address = \"https://site.example\"\nrequest = \"/{symbol}\"\nprice_path = \"/p\"\n";

#[gpui::test]
fn a_source_a_file_above_the_users_sets_says_so_and_refuses_edit_and_delete(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::on_device(
        app,
        Device {
            above: ABOVE,
            ..Device::default()
        },
    );
    ui.resize_to(WindowSize::XLarge);
    to_price_sources(&mut ui);
    for _ in 0..5 {
        if selected(&mut ui) == "Coins" {
            break;
        }
        ui.press("j");
    }
    assert_eq!(selected(&mut ui), "Coins", "the file above names it");
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Saved"));
    let line = page(&mut ui)
        .rows
        .into_iter()
        .map(|row| row.line)
        .find(|source| source.name == "Coins")
        .expect("Coins is listed");
    let set_by = line.overridden.expect("it says which file sets it");
    assert!(
        set_by.starts_with("set by ") && set_by.ends_with("etc/personal-ledger.conf"),
        "{set_by}"
    );
    let above = format!(
        "{} sets this price source, so it isn't changed here.",
        set_by.trim_start_matches("set by ")
    );

    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert_eq!(ui.dialog_value("api_key_enabled").as_deref(), Some("false"));
    assert_eq!(ui.dialog_value("remove_key").as_deref(), Some(""));
    assert_eq!(ui.dialog_value("key_note"), Some(above.clone()));
    ui.press("enter");
    assert_eq!(
        ui.dialog(),
        Some("EditBuiltInPriceSource"),
        "Save is refused, naming the file"
    );
    assert_eq!(ui.dialog_value("refusal"), Some(above));
    ui.press("escape");

    ui.press("G");
    for _ in 0..5 {
        if selected(&mut ui) == "Site" {
            break;
        }
        ui.press("k");
    }
    assert_eq!(selected(&mut ui), "Site");
    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"));
    ui.type_word("Site");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"), "Delete is refused");
    let refusal = ui.dialog_value("refusal").unwrap_or_default();
    assert!(
        refusal.ends_with(
            "etc/personal-ledger.conf sets this price source, so it isn't changed here."
        ),
        "{refusal}"
    );
    ui.press("escape");
    assert_eq!(ui.conf(), "", "the user's file is never written");
}

#[gpui::test]
fn a_custom_source_is_deleted_once_its_name_is_typed_back(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.press("n");
    ui.type_word("broker");
    ui.press("tab tab tab");
    ui.type_word("h");
    ui.press("tab");
    ui.type_word("r");
    ui.press("tab");
    ui.type_word("p");
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    ui.press("G");
    for _ in 0..5 {
        if selected(&mut ui) == "broker" {
            break;
        }
        ui.press("k");
    }
    assert_eq!(selected(&mut ui), "broker");

    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"));
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"), "not yet typed back");
    ui.type_word("broker");
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_ne!(selected(&mut ui), "broker");
    assert!(
        !ui.conf().contains("[Price-Source-broker]"),
        "its section leaves this device's file: {}",
        ui.conf()
    );
}

#[gpui::test]
fn test_tests_an_unsaved_custom_source_and_opens_its_response_on_no_price(
    app: &mut TestAppContext,
) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (transport, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger, ledger_responses),
        (transport.clone(), responses),
    );
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);
    ui.press("n");
    ui.type_word("broker");
    ui.press("tab tab tab");
    ui.type_word("https://b.example");
    ui.press("tab");
    ui.type_word("/q");
    ui.press("tab");
    ui.type_word("/last");
    assert_eq!(
        ui.dialog_value("test_help").as_deref(),
        Some("Type a symbol to test.")
    );
    assert_eq!(ui.dialog_value("test_enabled").as_deref(), Some("false"));
    assert_eq!(
        ui.dialog_value("test_note").as_deref(),
        Some("A test writes nothing.")
    );

    // Past Headers, Authentication and the History section.
    ui.press("tab tab tab tab tab tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Symbol"));
    ui.type_word("abc");
    assert_eq!(
        ui.dialog_value("test_help").as_deref(),
        Some("Quoted in AUD, the base unit.")
    );
    ui.press("tab enter");
    assert_eq!(transport.urls(), ["https://b.example/q"]);
    assert_eq!(ui.dialog_value("test").as_deref(), Some("Testing\u{2026}"));

    transport.answer_last(200, r#"{"price":12.5}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert_eq!(ui.dialog(), Some("AddPriceSource"), "the form stays open");
    assert_eq!(ui.dialog_value("test_heading").as_deref(), Some("No price"));
    assert_eq!(
        ui.dialog_value("response").as_deref(),
        Some("Response \u{b7} HTTP 200")
    );
    assert_eq!(ui.dialog_value("response_open").as_deref(), Some("true"));
    ui.press("tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Response"));
    ui.press("enter");
    assert_eq!(ui.dialog_value("response_open").as_deref(), Some("false"));
    let names = source_names(&mut ui);
    assert!(
        !names.contains(&"broker".to_string()),
        "a test saves nothing"
    );
}

#[gpui::test]
fn a_built_ins_edit_dialog_tests_its_symbol_field(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (transport, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger, ledger_responses),
        (transport.clone(), responses),
    );
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);
    ui.press("j e");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert_eq!(ui.dialog_value("test").as_deref(), Some("Test"));
    assert_eq!(
        ui.dialog_value("symbol").as_deref(),
        Some("USD"),
        "Frankfurter's popular symbol, not a Unit it values"
    );
    assert_eq!(
        ui.dialog_value("test_help").as_deref(),
        Some("Quoted in AUD, the base unit.")
    );

    // Past Updates and the Symbol to Test.
    ui.press("tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Test"));
    ui.press("enter");
    assert_eq!(
        transport.urls(),
        ["https://api.frankfurter.dev/v2/rate/USD/AUD"]
    );
    transport.answer_last(429, "");
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert_eq!(
        ui.dialog_value("test_heading").as_deref(),
        Some("Rate limited")
    );
    assert_eq!(
        ui.dialog_value("test_detail").as_deref(),
        Some("Frankfurter asked to be called less often")
    );
    assert_eq!(
        ui.dialog_value("response").as_deref(),
        Some(""),
        "a built-in shows none"
    );
    ui.press("escape");
    assert!(
        !page(&mut ui)
            .rows
            .iter()
            .find(|row| row.line.name == "Frankfurter")
            .is_some_and(|row| row.line.last_updated.contains("Rate limited")),
        "a test holds no failure"
    );
}

#[gpui::test]
fn a_custom_sources_history_request_is_typed_and_tested_after_its_price(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (transport, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger, ledger_responses),
        (transport.clone(), responses),
    );
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);
    ui.press("n");
    ui.type_word("broker");
    ui.press("tab tab tab");
    ui.type_word("https://b.example");
    ui.press("tab");
    ui.type_word("/q");
    ui.press("tab");
    ui.type_word("/last");
    ui.press("tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("HistoryRequest"));
    ui.type_word("/h?f={from}");
    assert_eq!(
        ui.dialog_value("test_help").as_deref(),
        Some("Fill in Date path to test.")
    );
    assert!(ui.is_drawn("price-source-history"));
    ui.press("tab right");
    assert_eq!(
        ui.dialog_value("series_shape").as_deref(),
        Some("Keyed by date")
    );
    ui.press("left tab");
    ui.type_word("/data");
    ui.press("tab");
    ui.type_word("/d");
    ui.press("tab");
    ui.type_word("/c");
    ui.press("tab");
    ui.type_word("abc");
    ui.press("tab enter");
    transport.answer_last(200, r#"{"last":12.5}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert_eq!(
        transport.urls().last().map(String::as_str),
        Some("https://b.example/h?f=2026-06-02"),
        "the last 14 days, once the price passed"
    );
    assert_eq!(ui.dialog_value("test").as_deref(), Some("Testing\u{2026}"));
    transport.answer_last(
        200,
        r#"{"data":[{"d":1780876800,"c":1.2},{"d":"2026-06-09T10:00:00Z","c":"1.2345"}]}"#,
    );
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert_eq!(
        ui.dialog_value("test_heading").as_deref(),
        Some("Price found \u{b7} 0 ms")
    );
    assert_eq!(
        ui.dialog_value("test_history").as_deref(),
        Some("History \u{b7} 2 points \u{b7} newest Jun 9, 2026 \u{b7} 1.23 AUD")
    );
    assert_eq!(
        ui.dialog_value("history_response").as_deref(),
        Some("History response \u{b7} HTTP 200")
    );
    assert!(ui.is_drawn("price-source-test-history"));
    assert_eq!(ui.dialog_value("response_open").as_deref(), Some("false"));

    // The test left focus on Symbol; back one is the Close path, where Enter saves.
    ui.press("shift-tab");
    assert_eq!(
        ui.dialog_value("field").as_deref(),
        Some("HistoryPricePath")
    );
    ui.press("enter");
    assert_eq!(ui.dialog(), None, "saved");
    let names = source_names(&mut ui);
    assert!(names.contains(&"broker".to_string()));
}

#[gpui::test]
fn an_empty_history_opens_the_test_response_by_itself(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (transport, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger, ledger_responses),
        (transport.clone(), responses),
    );
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);
    ui.press("n");
    ui.type_word("broker");
    ui.press("tab tab tab");
    ui.type_word("https://b.example");
    ui.press("tab");
    ui.type_word("/q");
    ui.press("tab");
    ui.type_word("/last");
    ui.press("tab tab tab");
    ui.type_word("/h");
    ui.press("tab right tab tab tab");
    ui.type_word("/c");
    ui.press("tab");
    ui.type_word("abc");
    ui.press("tab enter");
    transport.answer_last(200, r#"{"last":12.5}"#);
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);
    transport.answer_last(200, "{}");
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert_eq!(
        ui.dialog_value("test_history").as_deref(),
        Some("History \u{b7} No price \u{b7} broker gave no price for abc in AUD")
    );
    assert_eq!(ui.dialog_value("response_open").as_deref(), Some("true"));
    assert!(ui.is_drawn("price-source-history-response-body"));
}

/// CoinGecko's Edit price source Dialog, its Demo key box focused.
fn on_coingeckos_key(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = on_sources_at(app, WindowSize::XLarge);
    for _ in 0..5 {
        if selected(&mut ui) == "CoinGecko" {
            break;
        }
        ui.press("j");
    }
    ui.press("e tab tab");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    ui
}

fn seed_clipboard(ui: &mut Harness<'_>, text: &str) {
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
}

fn clipboard(ui: &mut Harness<'_>) -> Option<String> {
    ui.cx.read_from_clipboard().and_then(|item| item.text())
}

fn dots(count: usize) -> String {
    "\u{2022}".repeat(count)
}

#[gpui::test]
fn each_paste_chord_pastes_the_clipboard_into_the_hidden_key_box(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    seed_clipboard(&mut ui, "CG");
    for (chord, count) in [
        ("ctrl-v", 2),
        ("ctrl-shift-v", 4),
        ("shift-insert", 6),
        ("super-v", 8),
    ] {
        ui.press(chord);
        assert_eq!(
            ui.dialog_value("api_key").as_deref(),
            Some(dots(count).as_str()),
            "{chord} pastes, drawn as dots"
        );
    }
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_eq!(api_key_fact(&mut ui).as_deref(), Some("Saved"));
}

#[gpui::test]
fn a_pasted_trailing_newline_is_dropped_and_does_not_save_the_dialog(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    seed_clipboard(&mut ui, " CG-demo\n");
    ui.press("ctrl-v");

    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"), "still open");
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some(dots(7).as_str())
    );
}

#[gpui::test]
fn a_copy_of_the_hidden_key_leaves_the_clipboard_and_says_why(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    ui.type_word("secret");
    seed_clipboard(&mut ui, "before");

    ui.press("ctrl-a");
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("0..6")
    );
    ui.press("ctrl-c");
    assert_eq!(clipboard(&mut ui).as_deref(), Some("before"));
    assert_eq!(
        status_message(&mut ui).as_deref(),
        Some("The API key is hidden: show it to copy or cut.")
    );
    ui.press("ctrl-x");
    assert_eq!(clipboard(&mut ui).as_deref(), Some("before"));
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some(dots(6).as_str()),
        "a refused cut keeps the key"
    );
}

#[gpui::test]
fn left_right_and_shift_left_move_the_caret_and_select_among_the_dots(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    ui.type_word("abc");
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("3"));

    ui.press("left left");
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("1"));
    ui.press("right");
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("2"));
    ui.press("shift-left");
    assert_eq!(
        ui.dialog_value("api_key_selection").as_deref(),
        Some("1..2")
    );
    ui.press("home");
    assert_eq!(ui.dialog_value("api_key_caret").as_deref(), Some("0"));
    assert_eq!(ui.dialog_value("api_key_selection").as_deref(), Some(""));
    ui.press("delete");
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some(dots(2).as_str())
    );
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
}

#[gpui::test]
fn ctrl_v_with_no_text_field_focused_does_what_it_did(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    seed_clipboard(&mut ui, "pasted");
    ui.press("shift-tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Updates"));

    ui.press("ctrl-v ctrl-a ctrl-c left");
    assert_eq!(ui.dialog_value("name").as_deref(), Some("CoinGecko"));
    assert_eq!(clipboard(&mut ui).as_deref(), Some("pasted"));
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Updates"));
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
}

#[gpui::test]
fn space_on_the_eye_shows_the_typed_key_to_copy_and_tab_away_hides_it(app: &mut TestAppContext) {
    let mut ui = on_coingeckos_key(app);
    ui.type_word("secret");
    ui.press("tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ShowKey"));
    assert_eq!(
        ui.status().map(|status| status.hints[0].clone()),
        Some(("space".to_string(), "show key".to_string()))
    );
    assert_eq!(ui.dialog_value("show_key").as_deref(), Some("Show API key"));

    ui.press("space");
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("true"));
    assert_eq!(ui.dialog_value("api_key").as_deref(), Some("secret"));
    assert_eq!(ui.dialog_value("show_key").as_deref(), Some("Hide API key"));
    assert_eq!(
        ui.dialog(),
        Some("EditBuiltInPriceSource"),
        "space saves nothing"
    );

    seed_clipboard(&mut ui, "before");
    ui.press("shift-tab ctrl-a ctrl-c");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("ApiKey"));
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("true"));
    assert_eq!(clipboard(&mut ui).as_deref(), Some("secret"));

    ui.press("tab tab");
    assert_ne!(ui.dialog_value("field").as_deref(), Some("ShowKey"));
    assert_eq!(ui.dialog_value("api_key_shown").as_deref(), Some("false"));
    assert_eq!(
        ui.dialog_value("api_key").as_deref(),
        Some(dots(6).as_str())
    );
}

#[gpui::test]
fn a_pasted_name_turns_delete_price_source_on_capitals_included(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.press("n");
    ui.type_word("Broker");
    ui.press("tab tab tab");
    ui.type_word("h");
    ui.press("tab");
    ui.type_word("r");
    ui.press("tab");
    ui.type_word("p");
    ui.press("enter");
    ui.press("G");
    for _ in 0..5 {
        if selected(&mut ui) == "Broker" {
            break;
        }
        ui.press("k");
    }
    ui.press("d");
    assert_eq!(ui.dialog(), Some("DeletePriceSource"));

    seed_clipboard(&mut ui, "broker");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("confirm").as_deref(), Some("broker"));
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("false"));
    ui.press("ctrl-a");
    seed_clipboard(&mut ui, "Broker\n");
    ui.press("ctrl-v");
    assert_eq!(ui.dialog_value("can_confirm").as_deref(), Some("true"));
    ui.press("enter");
    assert_eq!(ui.dialog(), None);
    assert_ne!(selected(&mut ui), "Broker");
}

#[gpui::test]
fn a_paste_into_a_custom_sources_address_draws_with_the_caret_after_it(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.press("n tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Address"));
    seed_clipboard(&mut ui, "https://example.com\n");
    ui.press("ctrl-v");
    assert_eq!(
        ui.dialog_value("address").as_deref(),
        Some("https://example.com")
    );
    assert!(ui.is_drawn("price-source-address-text"));
}

#[gpui::test]
fn a_scheduled_round_that_fails_shows_its_reason_in_last_updated_and_flags_the_row(
    app: &mut TestAppContext,
) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, device_responses) = FakeTransport::channel();
    Harness::install_feeds(
        app,
        Some((ledger.clone(), ledger_responses)),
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
    ui.resize_to(WindowSize::Large);
    to_price_sources(&mut ui);

    let (request, _) = ledger.requests()[0].clone();
    ledger.answer(
        request,
        lib_prices::TransportOutcome::Failed(lib_prices::TransportError::Offline),
    );
    ui.advance_clock(bin_desktop::shell::router::PRICE_RESPONSE_POLL);

    assert!(
        ui.toast_texts().is_empty(),
        "a scheduled failure raises no Toast"
    );
    let rows = page(&mut ui).rows;
    let (index, frankfurter) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.line.name == "Frankfurter")
        .map(|(index, row)| (index, row.line.clone()))
        .expect("Frankfurter is listed");
    assert_eq!(frankfurter.last_updated, "Offline");
    assert!(frankfurter.failed);
    assert!(ui.is_drawn(&format!("price-source-failed-{index}")));
}

/// The table fills the page from Medium's floor to X-Large, as the Units table does.
#[gpui::test]
fn the_table_fills_the_page_from_the_medium_floor_to_x_large(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);
    to_price_sources(&mut ui);
    const MIN_WIDTH: gpui::Pixels = gpui::px(610.0);
    for size in [
        gpui::size(gpui::px(720.0), gpui::px(800.0)),
        WindowSize::Large.reference_frame(),
        WindowSize::XLarge.reference_frame(),
    ] {
        ui.resize(size);
        let page = ui.bounds("settings-page").size.width;
        let width = ui.bounds("settings-price-sources-page-table").size.width;
        assert_eq!(width, page, "the table fills the page");
        assert!(width >= MIN_WIDTH, "the table keeps its minimum");
    }
}

#[gpui::test]
fn n_adds_a_request_less_source_on_which_t_and_f_are_unavailable(app: &mut TestAppContext) {
    let (ledger, ledger_responses) = FakeTransport::channel();
    let (device, responses) = FakeTransport::channel();
    let mut ui = on_ledger(
        app,
        (ledger.clone(), ledger_responses),
        (device.clone(), responses),
    );
    to_price_sources(&mut ui);

    ui.press("n");
    ui.type_word("House");
    ui.press("tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Note"));
    ui.type_word("valuation");
    ui.press("enter");

    assert_eq!(ui.dialog(), None, "{:?}", ui.dialog_value("refusal"));
    assert!(
        ui.conf().contains(
            "[Price-Source-house]\nname = \"House\"\nupdates = daily\nnote = \"valuation\"\n"
        ),
        "{}",
        ui.conf()
    );
    select(&mut ui, "House");
    ui.resize_to(WindowSize::XLarge);
    let facts = source_facts(&mut ui);
    assert!(
        facts.contains(&("Note".to_string(), "valuation".to_string())),
        "{facts:?}"
    );
    let view = page(&mut ui);
    let house = view
        .rows
        .iter()
        .find(|row| row.line.name == "House")
        .expect("a House row");
    assert_eq!(house.line.address, "\u{2014}");
    assert!(!view.hints.iter().any(|hint| hint.chord == "t"));
    assert!(!view.hints.iter().any(|hint| hint.chord == "f"));

    ui.press("t");
    ui.press("f");

    assert_eq!(ui.dialog(), None, "t opens nothing on it");
    assert!(device.requests().is_empty());
    assert!(ledger.requests().is_empty());
}

#[gpui::test]
fn a_part_filled_request_is_refused_naming_the_empty_field(app: &mut TestAppContext) {
    let mut ui = on_sources(app);
    ui.press("n");
    ui.type_word("House");
    ui.press("tab tab tab");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Address"));
    ui.type_word("https://valuer.example");
    ui.press("enter");

    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    assert_eq!(
        ui.dialog_value("refusal").as_deref(),
        Some("Fill in Request, or empty every request field to price this source's units by hand.")
    );
}
