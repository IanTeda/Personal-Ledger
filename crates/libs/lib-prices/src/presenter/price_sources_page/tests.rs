use std::rc::Rc;

use lib_toast::{Notice, ToastKind};

use super::*;
use crate::fake::{
    FakeTransport, InMemoryPriceSourcesFile, LedgerPricesFixture, RecordingRouter, RouterCall,
};
use crate::interactor::AddPriceSource;
use crate::presenter::DevicePriceTests;
use crate::presenter::test_support;
use crate::{COINGECKO, FRANKFURTER, Updates, YAHOO_FINANCE};

/// The page over a Ledger's prices fixture and its own device tests.
struct Page {
    page: PriceSourcesPagePresenter,
    prices: LedgerPricesFixture,
    tests: DevicePriceTests,
    device: FakeTransport,
    router: RecordingRouter,
}

impl Page {
    /// The page with no Ledger open, its tests over a transport of their own.
    fn closed() -> Self {
        let prices = test_support::prices();
        let (device, responses) = FakeTransport::channel();
        let tests = DevicePriceTests::new(
            Rc::new(device.clone()),
            responses,
            prices.shared_sources(),
            prices.clock(),
        );
        let page = PriceSourcesPagePresenter::new(
            prices.shared_sources(),
            Some(tests.fetching()),
            prices.clock(),
            &KeyBindingConfig::default(),
        );
        Self {
            page,
            prices,
            tests,
            device,
            router: RecordingRouter::default(),
        }
    }

    /// The page with the fixture's Ledger open, `teda.pldb`.
    fn open() -> Self {
        let mut page = Self::closed();
        page.open_ledger();
        page
    }

    fn open_ledger(&mut self) {
        self.page.set_ledger(Some(PageLedger {
            ports: self.prices.shared(),
            fetching: Some(self.prices.fetching().clone()),
            file: "teda.pldb".into(),
        }));
    }

    fn send(&mut self, event: PriceSourcesPageEvent) -> Vec<RouterCall> {
        self.page.handle(event, &mut self.router);
        self.router.take()
    }

    fn select(&mut self, id: PriceSourceId) {
        self.page.select(id);
    }

    fn view(&self) -> PriceSourcesPageViewModel {
        self.page.view_model()
    }

    fn row(&self, name: &str) -> PriceSourceRow {
        self.view()
            .rows
            .into_iter()
            .find(|row| row.line.name == name)
            .unwrap_or_else(|| panic!("a {name} row"))
    }

    fn add_custom(&self, name: &str) -> PriceSourceId {
        AddPriceSource {
            note: None,
            name: name.into(),
            endpoint: Some(
                crate::built_in(COINGECKO)
                    .expect("a built-in")
                    .endpoint
                    .clone(),
            ),
            updates: Updates::Daily,
        }
        .run(&**self.prices.sources())
        .expect("added")
        .id
    }
}

fn texts(calls: &[RouterCall]) -> Vec<String> {
    calls
        .iter()
        .filter_map(|call| match call {
            RouterCall::Notice(Notice::Toast(_, text) | Notice::Status(text)) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn toasts(calls: &[RouterCall]) -> Vec<(ToastKind, String)> {
    calls
        .iter()
        .filter_map(|call| match call {
            RouterCall::Notice(Notice::Toast(kind, text)) => Some((*kind, text.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn every_source_is_listed_by_name_with_the_heading_note_and_the_note() {
    let page = Page::closed();
    let view = page.view();
    let names: Vec<_> = view.rows.iter().map(|row| row.line.name.as_str()).collect();
    assert_eq!(names, ["CoinGecko", "Frankfurter", "Yahoo Finance"]);
    assert_eq!(view.heading_note, "this device · 3 price sources");
    assert!(view.note.contains("VALUES lists an open Ledger's units"));
    assert_eq!(
        (
            view.columns.name.as_str(),
            view.columns.source.as_str(),
            view.columns.values.as_str(),
            view.columns.last_updated.as_str()
        ),
        ("Name", "Source", "Values", "Last updated")
    );
}

#[test]
fn values_and_last_updated_are_blank_with_no_ledger_open() {
    let page = Page::closed();
    assert!(!page.view().ledger_open);
    let coingecko = page.row("CoinGecko");
    assert_eq!(coingecko.values, "");
    assert_eq!(coingecko.line.last_updated, "");
    assert!(!coingecko.line.not_fetched);
}

#[test]
fn values_lists_the_open_ledgers_active_units_on_each_source() {
    let page = Page::open();
    assert!(page.view().ledger_open);
    assert_eq!(page.row("CoinGecko").values, "BTC");
    assert_eq!(page.row("Frankfurter").values, "—");
}

#[test]
fn a_deactivated_unit_leaves_values_and_last_updated() {
    let page = Page::open();
    page.prices.edit_unit("BTC", |unit| unit.is_active = false);
    let coingecko = page.row("CoinGecko");
    assert_eq!(coingecko.values, "—");
    assert_eq!(coingecko.line.last_updated, "Not fetched yet");
}

#[test]
fn last_updated_is_the_newest_last_fetch_among_the_active_units() {
    let mut page = Page::open();
    page.select(COINGECKO);
    page.send(PriceSourcesPageEvent::FetchNow);
    page.prices.later(std::time::Duration::from_secs(60));
    page.prices.land(
        page.prices
            .transport()
            .answer_last(200, r#"{"bitcoin":{"aud":92568}}"#),
    );
    page.prices.later(std::time::Duration::from_secs(120));

    assert_eq!(page.row("CoinGecko").line.last_updated, "2 minutes ago");
    assert_eq!(page.row("Frankfurter").line.last_updated, "Not fetched yet");
}

#[test]
fn f_fetches_every_active_unit_on_the_source_and_logs_the_ledger_file() {
    let mut page = Page::open();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    page.select(COINGECKO);

    let calls = page.send(PriceSourcesPageEvent::FetchNow);

    assert_eq!(page.prices.transport().requests().len(), 1, "BTC is asked");
    assert!(calls.is_empty(), "docked, ACTIVITY says it: {calls:?}");
    let activity = page.view().activity;
    assert_eq!(activity[0].text, "Fetching CoinGecko into teda.pldb");
    assert_eq!(page.row("CoinGecko").line.last_updated, "Fetching…");
}

#[test]
fn f_below_x_large_toasts_as_it_starts() {
    let mut page = Page::open();
    page.select(COINGECKO);
    let calls = page.send(PriceSourcesPageEvent::FetchNow);
    assert_eq!(texts(&calls), ["Fetching prices from CoinGecko…"]);
}

#[test]
fn f_on_a_source_no_active_unit_uses_sends_nothing_and_says_so() {
    let mut page = Page::open();
    page.select(FRANKFURTER);
    let calls = page.send(PriceSourcesPageEvent::FetchNow);
    assert!(page.prices.transport().requests().is_empty());
    assert_eq!(texts(&calls), ["No active Unit uses Frankfurter"]);
    assert!(page.view().activity.is_empty());
}

#[test]
fn f_with_no_ledger_open_is_unavailable() {
    let mut page = Page::closed();
    page.select(COINGECKO);
    let calls = page.send(PriceSourcesPageEvent::FetchNow);
    assert!(page.prices.transport().requests().is_empty());
    assert_eq!(
        texts(&calls),
        ["Fetch now needs an open Ledger: :open or :new first"]
    );
    let hints: Vec<_> = page
        .view()
        .hints
        .into_iter()
        .map(|hint| hint.action)
        .collect();
    assert!(!hints.contains(&"fetch".to_string()), "{hints:?}");
}

#[test]
fn the_table_lists_only_built_ins_and_custom_sources() {
    let page = Page::open();
    let names: Vec<_> = page
        .view()
        .rows
        .iter()
        .map(|row| row.line.name.clone())
        .collect();
    assert!(
        !names
            .iter()
            .any(|name| name.to_lowercase().contains("manual"))
    );
    assert_eq!(names, ["CoinGecko", "Frankfurter", "Yahoo Finance"]);
    assert_eq!(page.view().heading_note, "this device · 3 price sources");
    assert!(
        page.view()
            .note
            .contains("priced by hand in Set price on Units")
    );
}

#[test]
fn a_built_ins_menu_offers_test_and_edit_and_with_a_ledger_fetch_first() {
    let mut page = Page::closed();
    page.send(PriceSourcesPageEvent::OpenMenu(COINGECKO));
    let actions = |page: &Page| -> Vec<MenuAction> {
        page.view()
            .menu
            .expect("a menu")
            .entries
            .iter()
            .map(|entry| entry.action)
            .collect()
    };
    assert_eq!(
        actions(&page),
        [MenuAction::TestSource, MenuAction::EditSource]
    );
    page.open_ledger();
    page.send(PriceSourcesPageEvent::OpenMenu(COINGECKO));
    assert_eq!(
        actions(&page),
        [
            MenuAction::FetchNow,
            MenuAction::TestSource,
            MenuAction::EditSource
        ]
    );
}

#[test]
fn n_e_d_and_a_double_click_open_their_dialogs() {
    let mut page = Page::closed();
    let custom = page.add_custom("Broker");
    assert_eq!(
        page.send(PriceSourcesPageEvent::New),
        [RouterCall::OpenDialog(PriceSourcesDialog::AddPriceSource)]
    );
    page.select(custom);
    assert_eq!(
        page.send(PriceSourcesPageEvent::Edit),
        [RouterCall::OpenDialog(PriceSourcesDialog::EditPriceSource(
            custom
        ))]
    );
    assert_eq!(
        page.send(PriceSourcesPageEvent::Delete),
        [RouterCall::OpenDialog(
            PriceSourcesDialog::DeletePriceSource(custom)
        )]
    );
    assert_eq!(
        page.send(PriceSourcesPageEvent::Activate(COINGECKO)),
        [RouterCall::OpenDialog(PriceSourcesDialog::EditPriceSource(
            COINGECKO
        ))]
    );
    page.select(COINGECKO);
    assert_eq!(
        page.send(PriceSourcesPageEvent::Delete),
        [],
        "a built-in is never deleted"
    );
}

#[test]
fn t_tests_the_first_active_linked_units_symbol_with_a_ledger_open() {
    let mut page = Page::open();
    page.select(COINGECKO);

    let calls = page.send(PriceSourcesPageEvent::Test);

    assert!(calls.is_empty(), "{calls:?}");
    let urls = page.device.urls();
    assert_eq!(urls.len(), 1, "through the device's tests");
    assert!(urls[0].contains("ids=bitcoin"), "{}", urls[0]);
    assert!(
        page.prices.transport().requests().is_empty(),
        "not the Ledger's"
    );
    assert_eq!(page.view().activity[0].text, "Testing CoinGecko on bitcoin");

    page.device.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    let mut notices: Vec<Notice> = Vec::new();
    page.tests.land_next(&mut notices);
    let [Notice::Toast(ToastKind::Info, text)] = notices.as_slice() else {
        panic!("one Info Toast, got {notices:?}");
    };
    assert!(text.starts_with("CoinGecko works: bitcoin"), "{text}");
}

#[test]
fn t_tests_a_built_ins_popular_symbol_when_no_unit_uses_it_or_no_ledger_is_open() {
    let mut page = Page::closed();
    page.select(YAHOO_FINANCE);
    let calls = page.send(PriceSourcesPageEvent::Test);
    assert!(calls.is_empty(), "{calls:?}");
    let urls = page.device.urls();
    assert_eq!(urls.len(), 1);
    let symbol = crate::built_in(YAHOO_FINANCE)
        .expect("a built-in")
        .test_symbol("AUD");
    assert!(urls[0].contains(symbol), "{} asks {symbol}", urls[0]);

    page.open_ledger();
    page.select(FRANKFURTER);
    page.send(PriceSourcesPageEvent::Test);
    assert_eq!(
        page.device.urls().len(),
        2,
        "Frankfurter, which no Unit uses"
    );
}

#[test]
fn t_on_a_custom_source_no_unit_uses_opens_its_edit_dialog_on_symbol() {
    let mut page = Page::open();
    let custom = page.add_custom("Broker");
    page.select(custom);
    assert_eq!(
        page.send(PriceSourcesPageEvent::Test),
        [RouterCall::OpenSymbolTest(custom)]
    );
    assert!(page.device.requests().is_empty());
    assert_eq!(
        page.view().open_dialog,
        Some(PriceSourcesDialog::EditPriceSource(custom))
    );
}

#[test]
fn t_while_that_sources_test_is_out_says_so() {
    let mut page = Page::closed();
    page.select(COINGECKO);
    page.send(PriceSourcesPageEvent::Test);
    let calls = page.send(PriceSourcesPageEvent::Test);
    assert_eq!(texts(&calls), ["Already testing CoinGecko"]);
    assert_eq!(page.device.requests().len(), 1);
}

#[test]
fn set_ledger_keeps_the_selection_and_activity() {
    let mut page = Page::open();
    page.select(FRANKFURTER);
    page.send(PriceSourcesPageEvent::Test);
    let before = page.view().activity;
    assert_eq!(before.len(), 1);

    page.page.set_ledger(None);
    let closed = page.view();
    assert!(!closed.ledger_open);
    assert!(page.row("Frankfurter").line.selected);
    assert_eq!(closed.activity, before);

    page.open_ledger();
    assert!(page.row("Frankfurter").line.selected);
    assert_eq!(page.view().activity, before);
    assert_eq!(page.row("CoinGecko").values, "BTC");
}

#[test]
fn select_moves_the_selection_to_the_source() {
    let mut page = Page::closed();
    assert!(page.row("CoinGecko").line.selected, "the first by default");
    page.select(YAHOO_FINANCE);
    assert!(page.row("Yahoo Finance").line.selected);
    page.send(PriceSourcesPageEvent::Move(Step::Prev));
    assert!(page.row("Frankfurter").line.selected);
}

#[test]
fn new_from_units_toasts_its_save_even_docked_and_logs_it() {
    let mut page = Page::closed();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    let calls = page.send(PriceSourcesPageEvent::NewFromUnits);
    assert_eq!(
        calls,
        [RouterCall::OpenDialog(PriceSourcesDialog::AddPriceSource)]
    );
    let saved = PriceSourcesOutcome::SourceSaved {
        name: "Broker".into(),
        key_stored: None,
    };
    let calls = page.send(PriceSourcesPageEvent::DialogClosed(Some(saved)));
    assert_eq!(
        toasts(&calls),
        [(ToastKind::Success, "Saved price source Broker".to_string())]
    );
    assert_eq!(activity(&page), ["Saved price source Broker"]);
}

#[test]
fn new_docked_saves_without_a_toast_and_logs_it() {
    let mut page = Page::closed();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    page.send(PriceSourcesPageEvent::New);
    let saved = PriceSourcesOutcome::SourceSaved {
        name: "Broker".into(),
        key_stored: None,
    };
    let calls = page.send(PriceSourcesPageEvent::DialogClosed(Some(saved)));
    assert!(toasts(&calls).is_empty(), "docked, ACTIVITY says it");
    assert!(texts(&calls).is_empty(), "docked, no Status line either");
    assert_eq!(activity(&page), ["Saved price source Broker"]);
}

#[test]
fn a_save_lands_in_activity_and_toasts_below_x_large() {
    let mut page = Page::closed();
    page.send(PriceSourcesPageEvent::New);
    let saved = PriceSourcesOutcome::SourceSaved {
        name: "Broker".into(),
        key_stored: None,
    };
    let calls = page.send(PriceSourcesPageEvent::DialogClosed(Some(saved.clone())));
    assert_eq!(texts(&calls), ["Saved price source Broker"]);
    assert_eq!(page.view().activity[0].text, "Saved price source Broker");

    page.send(PriceSourcesPageEvent::SetDocked(true));
    page.send(PriceSourcesPageEvent::Edit);
    let calls = page.send(PriceSourcesPageEvent::DialogClosed(Some(saved)));
    assert!(texts(&calls).is_empty(), "docked, ACTIVITY says it");
    assert_eq!(page.view().activity.len(), 2);
}

#[test]
fn the_pane_shows_values_or_says_no_ledger_is_open() {
    use lib_units::presenter::PaneGroup;
    let values = |page: &Page| {
        page.view()
            .pane
            .expect("docked")
            .groups
            .into_iter()
            .find_map(|group| match group {
                PaneGroup::Values(values) => Some(values),
                _ => None,
            })
            .expect("a VALUES group")
    };
    let mut page = Page::closed();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    page.select(COINGECKO);
    let closed = values(&page);
    assert!(closed.rows.is_empty());
    assert_eq!(
        closed.empty.as_deref(),
        Some("No Ledger open: VALUES shows an open Ledger's units.")
    );

    page.open_ledger();
    let open = values(&page);
    let codes: Vec<_> = open.rows.iter().map(|row| row.code.as_str()).collect();
    assert_eq!(codes, ["BTC"]);
    page.select(FRANKFURTER);
    assert_eq!(
        values(&page).empty.as_deref(),
        Some("No units use this source.")
    );
}

#[test]
fn the_hints_follow_the_selected_sources_actions() {
    let mut page = Page::open();
    let hints = |page: &Page| -> Vec<String> {
        page.view()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect()
    };
    let custom = page.add_custom("Broker");
    page.select(custom);
    assert_eq!(
        hints(&page),
        [
            "j/k price source",
            "e edit",
            "d delete",
            "n new",
            "t test",
            "f fetch price"
        ]
    );
}

#[test]
fn with_no_device_tests_t_sends_nothing() {
    test_support::locale();
    let (_, sources) = InMemoryPriceSourcesFile::default().shared();
    let mut page = PriceSourcesPagePresenter::new(
        sources,
        None,
        test_support::clock(),
        &KeyBindingConfig::default(),
    );
    let mut router = RecordingRouter::default();
    page.select(COINGECKO);
    page.handle(PriceSourcesPageEvent::Test, &mut router);
    assert!(router.calls.is_empty());
}

/// Points the sample's BTC at source `source`.
fn btc_on(page: &Page, source: &str) {
    let mut ports = page.prices.ports().borrow_mut();
    let btc = ports
        .units
        .units
        .iter_mut()
        .find(|unit| unit.id == UnitId::SEED_BTC)
        .expect("the sample has btc");
    btc.link.as_mut().expect("the unit has a link").source = source.into();
}

fn activity(page: &Page) -> Vec<String> {
    page.view()
        .activity
        .into_iter()
        .map(|line| line.text)
        .collect()
}

#[test]
fn add_linked_source_opens_the_add_dialog_only_for_a_unit_not_on_this_device() {
    let mut page = Page::open();
    assert_eq!(
        page.send(PriceSourcesPageEvent::AddLinkedSource(UnitId::SEED_BTC)),
        [],
        "BTC's CoinGecko is on this device"
    );

    btc_on(&page, "Rates");
    assert_eq!(
        page.send(PriceSourcesPageEvent::AddLinkedSource(UnitId::SEED_BTC)),
        [RouterCall::OpenDialog(
            PriceSourcesDialog::AddPriceSourceFor(UnitId::SEED_BTC)
        )]
    );
    assert_eq!(
        page.view().open_dialog,
        Some(PriceSourcesDialog::AddPriceSourceFor(UnitId::SEED_BTC))
    );
}

#[test]
fn a_linked_sources_save_fetches_the_unit_and_toasts_and_logs_even_docked() {
    let mut page = Page::open();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    btc_on(&page, "Rates");
    page.send(PriceSourcesPageEvent::AddLinkedSource(UnitId::SEED_BTC));
    AddPriceSource {
        note: None,
        name: "Rates".into(),
        endpoint: Some(crate::Endpoint {
            address: "https://rates.example".into(),
            request: "/{symbol}".into(),
            price_path: "/rate".into(),
            auth: crate::PriceSourceAuth::None,
            headers: Vec::new().into(),
            batch: None,
            history: None,
        }),
        updates: Updates::Hourly,
    }
    .run(&**page.prices.sources())
    .expect("added");

    let calls = page.send(PriceSourcesPageEvent::DialogClosed(Some(
        PriceSourcesOutcome::SourceSaved {
            name: "Rates".into(),
            key_stored: None,
        },
    )));

    assert_eq!(texts(&calls), ["Saved price source Rates"]);
    assert_eq!(activity(&page), ["Saved price source Rates"]);
    assert_eq!(
        page.prices.transport().urls(),
        ["https://rates.example/bitcoin"],
        "BTC now reads Rates, so it fetches"
    );
}

#[test]
fn fetch_unit_sends_its_fetch() {
    let mut page = Page::open();
    page.send(PriceSourcesPageEvent::FetchUnit(UnitId::SEED_BTC));
    assert_eq!(page.prices.transport().requests().len(), 1, "BTC is asked");
}

#[test]
fn fetch_unit_on_a_source_needing_a_key_toasts_and_logs_it_missing_even_docked() {
    let mut page = Page::open();
    page.send(PriceSourcesPageEvent::SetDocked(true));
    page.prices
        .sources()
        .push(crate::PriceSourceRecord::Custom(crate::CustomSource {
            note: None,
            id: PriceSourceId::new(),
            name: "Rates".into(),
            endpoint: Some(crate::Endpoint {
                address: "https://rates.example".into(),
                request: "/{symbol}".into(),
                price_path: "/rate".into(),
                auth: crate::PriceSourceAuth::ApiKey {
                    placement: crate::KeyPlacement::Header,
                    name: "x-key".into(),
                    optional: false,
                },
                headers: Vec::new().into(),
                batch: None,
                history: None,
            }),
            updates: Updates::Hourly,
        }));
    btc_on(&page, "Rates");

    let calls = page.send(PriceSourcesPageEvent::FetchUnit(UnitId::SEED_BTC));

    let missing = "Couldn't fetch from Rates: no API key on this device";
    assert!(page.prices.transport().requests().is_empty());
    assert_eq!(
        calls,
        [RouterCall::Notice(Notice::Toast(
            ToastKind::Warning,
            missing.into()
        ))]
    );
    assert_eq!(activity(&page), [missing]);
}

#[test]
fn fetch_all_starts_a_round_per_fetching_source_and_toasts_and_logs_each_even_docked() {
    let mut page = Page::open();
    page.send(PriceSourcesPageEvent::SetDocked(true));

    let calls = page.send(PriceSourcesPageEvent::FetchAll);

    let started = texts(&calls);
    assert_eq!(started, ["Fetching prices from CoinGecko…"]);
    assert_eq!(page.prices.transport().requests().len(), 1);
    assert_eq!(activity(&page), started);
}

#[test]
fn the_unit_hand_offs_do_nothing_with_no_ledger_open() {
    let mut page = Page::closed();
    assert_eq!(page.send(PriceSourcesPageEvent::FetchAll), []);
    assert_eq!(
        page.send(PriceSourcesPageEvent::FetchUnit(UnitId::SEED_BTC)),
        []
    );
    assert_eq!(
        page.send(PriceSourcesPageEvent::AddLinkedSource(UnitId::SEED_BTC)),
        []
    );
}

/// Adds a request-less Custom source named `name` and points the sample's BTC at it.
fn btc_by_hand_on(page: &Page, name: &str) -> PriceSourceId {
    let source = page
        .prices
        .sources()
        .add_custom(name.into(), None, Updates::Daily);
    btc_on(page, name);
    source.id
}

#[test]
fn a_request_less_rows_source_is_a_dash_and_its_values_list_its_units() {
    let page = Page::open();
    btc_by_hand_on(&page, "House");

    let house = page.row("House");

    assert_eq!(house.line.address, "—");
    assert_eq!(house.values, "BTC");
    assert_eq!(house.line.last_updated, "—", "it never fetches");
    assert!(!house.line.not_fetched);
}

#[test]
fn test_fetch_now_and_fetch_a_source_are_unavailable_on_a_request_less_row() {
    let mut page = Page::open();
    let house = btc_by_hand_on(&page, "House");
    page.select(house);

    let hints: Vec<_> = page
        .view()
        .hints
        .into_iter()
        .map(|hint| format!("{} {}", hint.chord, hint.action))
        .collect();
    assert_eq!(hints, ["j/k price source", "e edit", "d delete", "n new"]);
    page.send(PriceSourcesPageEvent::OpenMenu(house));
    let entries: Vec<_> = page
        .view()
        .menu
        .expect("a menu")
        .entries
        .iter()
        .map(|entry| entry.action)
        .collect();
    assert_eq!(entries, [MenuAction::EditSource, MenuAction::DeleteSource]);
    page.send(PriceSourcesPageEvent::CloseMenu);

    assert_eq!(page.send(PriceSourcesPageEvent::Test), []);
    assert_eq!(page.send(PriceSourcesPageEvent::FetchNow), []);
    assert_eq!(
        page.send(PriceSourcesPageEvent::Action(MenuAction::FetchNow, house)),
        []
    );
    assert!(page.prices.transport().requests().is_empty());
    assert!(page.device.requests().is_empty());
    assert!(page.view().activity.is_empty());
}
