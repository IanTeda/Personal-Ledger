//! Keyboard tests for the Units View on the `lib-units` Presenters (ADR-0035): a key reaches the
//! page or Dialog Presenter and its view model is drawn. The rules themselves are the Presenter
//! tests' in `lib-units`; these check the wiring, and that the TUI shows the same refusals.

mod common;

use bin_tui::event::Event;
use common::{open_file, press, run_command, screen, shell, shell_with_failures, type_text};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lib_database::{Domain, WriteFailure};

#[test]
fn g_u_draws_the_sample_units_and_price_sources() {
    let mut shell = shell();

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");
    let frame = screen(&mut shell);

    assert!(frame.contains("UNITS"), "{frame}");
    for code in ["AUD", "BTC", "VAS"] {
        assert!(frame.contains(code), "{code} missing:\n{frame}");
    }
    assert!(frame.contains("PRICE SOURCES"), "{frame}");
    assert!(!frame.contains("Manual"), "{frame}");
    for source in ["CoinGecko", "Frankfurter", "Yahoo Finance"] {
        assert!(frame.contains(source), "{source} missing:\n{frame}");
    }
    // The first Unit is selected, so the summary names it.
    assert!(frame.contains("Australian Dollar"), "{frame}");
}

#[test]
fn j_moves_the_selection_and_the_summary_follows() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");

    press(&mut shell, "j");
    let frame = screen(&mut shell);

    assert!(frame.contains("Bitcoin"), "{frame}");
    assert!(!frame.contains("Australian Dollar"), "{frame}");
}

#[test]
fn a_unit_added_through_its_dialog_shows_in_the_table() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "n");
    let open = screen(&mut shell);
    assert!(open.contains("INSERT"), "{open}");
    assert!(open.contains("esc close unit form"), "{open}");

    // Code, then Tab past Type to Name.
    type_text(&mut shell, "EUR");
    press(&mut shell, "Tab Tab");
    type_text(&mut shell, "Euro");
    press(&mut shell, "Enter");
    let frame = screen(&mut shell);

    assert!(!frame.contains("INSERT"), "the Dialog closed:\n{frame}");
    assert!(frame.contains("EUR"), "{frame}");
}

/// The words on the Dialog's Precision line, none when it isn't drawn.
fn precision_line(frame: &str) -> Vec<String> {
    frame
        .lines()
        .find(|line| line.contains("Precision"))
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

#[test]
fn add_unit_starts_precision_on_its_type_and_takes_a_typed_one() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "n");
    assert!(precision_line(&screen(&mut shell)).contains(&"2".to_string()));

    // Tab to Type and step Currency to Crypto.
    press(&mut shell, "Tab Right");
    assert!(precision_line(&screen(&mut shell)).contains(&"8".to_string()));

    // Tab past Name to Precision and type over the 8.
    press(&mut shell, "Tab Tab Backspace");
    type_text(&mut shell, "6");
    let frame = screen(&mut shell);

    assert!(precision_line(&frame).contains(&"6".to_string()), "{frame}");
}

#[test]
fn deleting_a_unit_in_use_opens_offering_deactivate_with_its_usage() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "d");

    let frame = screen(&mut shell);

    assert!(
        frame.contains(&lib_units::msg::units_deactivate_title("AUD")),
        "{frame}"
    );
    assert!(
        frame.contains("AUD is used by") && frame.contains("locations"),
        "the usage says why, Locations included:\n{frame}"
    );
    assert!(
        frame.contains("It is also the base unit"),
        "the base Unit's Deactivate says why it is disabled:\n{frame}"
    );
}

#[test]
fn capital_b_opens_set_base_unit() {
    let mut shell = shell();

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");

    press(&mut shell, "B");
    let frame = screen(&mut shell);

    assert!(
        frame.contains(&lib_units::msg::units_set_base_title()),
        "{frame}"
    );
}

#[test]
fn ctrl_u_moves_the_selection_up_half_a_page() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "G");
    assert!(
        !screen(&mut shell).contains("Australian Dollar"),
        "G stops at the Units table's last row"
    );

    shell.handle_event(Event::Key(KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )));
    let frame = screen(&mut shell);

    assert!(
        frame.contains("Australian Dollar"),
        "from the last Unit back up to the first, not to the Units View again:\n{frame}"
    );
}

#[test]
fn editing_a_unit_shows_what_uses_it() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "e");

    let frame = screen(&mut shell);

    assert!(frame.contains("Used by "), "{frame}");
}

#[test]
fn deleting_the_base_unit_moves_the_base_first() {
    let mut shell = shell();
    // Add xau, which nothing uses, and make it the base: the base select lists by code, so it is
    // the last option.
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "n");
    type_text(&mut shell, "XAU");
    press(&mut shell, "Tab Tab");
    type_text(&mut shell, "Gold");
    press(&mut shell, "Enter B Right Right Right Enter");
    // xau is the fourth Unit, under aud, which is still selected.
    press(&mut shell, "j j j d");
    let dialog = screen(&mut shell);
    assert!(
        dialog.contains(&lib_units::msg::units_delete_new_base_label()),
        "the base can't go without a new one:\n{dialog}"
    );

    type_text(&mut shell, "XAU");
    press(&mut shell, "Enter");
    let frame = screen(&mut shell);

    assert!(frame.contains("Deleted unit XAU"), "{frame}");
    assert!(
        frame.contains("Currency \u{b7} base"),
        "AUD, the first candidate, is the base:\n{frame}"
    );
}

#[test]
fn esc_cancels_a_dialog_and_leaves_the_view_open() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "n");
    type_text(&mut shell, "zzz");

    press(&mut shell, "Esc");
    let frame = screen(&mut shell);

    assert!(frame.contains("UNITS"), "{frame}");
    assert!(!frame.contains("zzz"), "nothing was added:\n{frame}");
}

#[test]
fn a_failed_units_write_raises_an_error_toast() {
    let (mut shell, report) = shell_with_failures();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");

    report
        .send(WriteFailure {
            domains: vec![Domain::Units],
            error: lib_database::Error::WriterStopped,
        })
        .expect("the Shell holds the receiver");
    shell.handle_event(Event::Tick);
    let frame = screen(&mut shell);

    assert!(
        frame.contains("Couldn't save the change to units"),
        "{frame}"
    );
}

#[test]
fn p_sets_a_priced_by_hand_units_price_and_toasts_its_week() {
    let mut shell = shell();
    // vas, the third Unit, has no price source.
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j p");
    let open = screen(&mut shell);
    assert!(open.contains("Set price — VAS"), "{open}");

    type_text(&mut shell, "42");
    press(&mut shell, "Enter");
    let frame = screen(&mut shell);

    assert!(
        !frame.contains("Set price — VAS"),
        "the Dialog closed:\n{frame}"
    );
    assert!(frame.contains("Set the price of VAS"), "{frame}");
}

#[test]
fn p_on_a_unit_its_source_prices_opens_nothing() {
    let mut shell = shell();

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");

    press(&mut shell, "j p");
    let frame = screen(&mut shell);

    assert!(!frame.contains("Set price"), "{frame}");
}

#[test]
fn deleting_a_unit_an_account_in_the_opened_file_uses_is_refused() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    // xau, which nothing in the sample uses, with an Account in it in the file.
    common::ledger_file_with(&path, |storage| {
        let mut xau = storage
            .units
            .units()
            .unit(lib_core::UnitId::SEED_BTC)
            .expect("the seed has BTC");
        xau.id = lib_core::UnitId::new();
        xau.code = "XAU".to_string();
        xau.name = "Gold".to_string();
        let unused = lib_units::UnitUse::default();
        storage
            .units
            .split_mut(&unused)
            .units
            .upsert_unit(xau.clone());
        let mut account = storage.accounts.accounts().accounts()[0].clone();
        account.id = lib_core::AccountId::new();
        account.unit = xau.id;
        storage.accounts.accounts_mut().upsert_account(account);
    });
    let mut shell = common::cold_shell(None);
    open_file(&mut shell, &path);

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");

    press(&mut shell, "j j j d");
    let frame = screen(&mut shell);

    assert!(
        frame.contains(&lib_units::msg::units_deactivate_title("XAU")),
        "refused before the commit, offering Deactivate:\n{frame}"
    );
    assert!(frame.contains("XAU is used by"), "{frame}");
}

#[test]
fn deleting_a_unit_a_budget_in_the_opened_file_uses_is_refused() {
    use lib_budgets::BudgetRepository as _;

    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    // xau, which nothing in the sample uses, with only a Budget in it in the file (#952).
    common::ledger_file_with(&path, |storage| {
        let mut xau = storage
            .units
            .units()
            .unit(lib_core::UnitId::SEED_BTC)
            .expect("the seed has BTC");
        xau.id = lib_core::UnitId::new();
        xau.code = "XAU".to_string();
        xau.name = "Gold".to_string();
        let unused = lib_units::UnitUse::default();
        storage
            .units
            .split_mut(&unused)
            .units
            .upsert_unit(xau.clone());
        let mut budget = storage.budgets.budgets()[1].clone();
        budget.id = lib_core::BudgetId::new();
        budget.name = "Gold".to_string();
        budget.is_default = false;
        budget.unit = xau.id;
        budget.account_ids.clear();
        storage.budgets.upsert_budget(&budget);
    });
    let mut shell = common::cold_shell(None);
    open_file(&mut shell, &path);

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");

    press(&mut shell, "j j j d");
    let frame = screen(&mut shell);

    assert!(
        frame.contains(&lib_units::msg::units_deactivate_title("XAU")),
        "refused before the commit, offering Deactivate:\n{frame}"
    );
    assert!(
        frame.contains("XAU is used by") && frame.contains("budget"),
        "{frame}"
    );
}

#[test]
fn a_unit_only_the_sample_uses_can_be_deleted_from_the_opened_file() {
    use lib_database::InstitutionsStore;

    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("household.pldb");
    // The sample's btc Accounts are in aud in the file, and its Institution has no Usual unit, so
    // nothing in the file uses btc.
    common::ledger_file_with(&path, |storage| {
        for mut account in storage.accounts.accounts().accounts() {
            if account.unit == lib_core::UnitId::SEED_BTC {
                account.unit = lib_core::UnitId::SEED_AUD;
                storage.accounts.accounts_mut().upsert_account(account);
            }
        }
        for mut institution in storage.institutions.institutions().institutions() {
            if institution.usual_unit == Some(lib_core::UnitId::SEED_BTC) {
                institution.usual_unit = None;
                storage
                    .institutions
                    .institutions_mut()
                    .upsert_institution(institution);
            }
        }
    });
    let mut shell = common::cold_shell(None);
    open_file(&mut shell, &path);

    run_command(&mut shell, "settings units");

    press(&mut shell, "o");

    press(&mut shell, "j d");
    let dialog = screen(&mut shell);
    assert!(
        !dialog.contains(&lib_units::msg::units_deactivate_title("BTC")),
        "the sample's usage doesn't count:\n{dialog}"
    );
    type_text(&mut shell, "BTC");
    press(&mut shell, "Enter");
    let frame = screen(&mut shell);

    assert!(frame.contains("Deleted unit BTC"), "{frame}");
}

#[test]
fn f_on_a_frankfurter_unit_writes_this_weeks_price_and_shows_a_success_toast() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j");
    assert!(screen(&mut shell).contains("Frankfurter"));

    press(&mut shell, "f");
    assert_eq!(
        transport.urls(),
        ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
    );
    transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched EUR at 1.65 AUD"), "{frame}");
}

#[test]
fn f_on_a_coingecko_unit_asks_in_lower_case_and_writes_the_price() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j");
    let docked = common::screen_sized(&mut shell, 220, 60);
    assert!(docked.contains("Powered by CoinGecko"), "{docked}");

    press(&mut shell, "f");
    assert_eq!(
        transport.urls(),
        ["https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=aud"]
    );
    transport.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched BTC at 92,568.00 AUD"), "{frame}");
}

#[test]
fn f_after_a_429_waits_out_its_retry_after_and_a_tick_sends_it_once_the_clock_passes() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    // A Clock the test moves on, from midday on the fixture day.
    let now = std::sync::Arc::new(std::sync::Mutex::new(common::clock().now()));
    let read = std::sync::Arc::clone(&now);
    let clock = lib_core::Clock::east_of_utc(move || *read.lock().unwrap(), 0);
    let mut shell = common::fetching_shell_on(clock, transport.clone(), responses, |_| {});
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j f");
    transport.answer_last_with(429, "", Some("1"));
    shell.handle_event(Event::Tick);

    press(&mut shell, "f");
    shell.handle_event(Event::Tick);
    assert_eq!(
        transport.requests().len(),
        1,
        "held by CoinGecko's Retry-After"
    );
    let waiting = screen(&mut shell);
    assert!(waiting.contains("Waiting for CoinGecko, 1 s"), "{waiting}");

    let later = *now.lock().unwrap() + std::time::Duration::from_millis(1100);
    *now.lock().unwrap() = later;
    shell.handle_event(Event::Tick);

    assert_eq!(
        transport.requests().len(),
        2,
        "the tick sent the paced call"
    );
    transport.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    shell.handle_event(Event::Tick);
    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched BTC at 92,568.00 AUD"), "{frame}");
}

/// The device's Broker, a Custom source sending one header, for
/// [`abc_on_a_broker_and_bhp_on_yahoo`].
fn broker() -> lib_prices::PriceSourceRecord {
    lib_prices::PriceSourceRecord::Custom(lib_prices::CustomSource {
        note: None,
        id: lib_prices::custom_source_id("Broker"),
        name: "Broker".into(),
        endpoint: Some(lib_prices::Endpoint {
            address: "https://broker.example".to_string().into(),
            request: "/quote/{symbol}".to_string().into(),
            price_path: "/last".to_string().into(),
            auth: lib_prices::PriceSourceAuth::None,
            headers: vec![lib_prices::RequestHeader {
                name: "X-Client".to_string().into(),
                value: "ledger; v1".to_string().into(),
            }]
            .into(),
            batch: None,
            history: None,
        }),
        updates: lib_units::Updates::Hourly,
    })
}

/// Adds ABC on the device's [`broker`] and BHP on Yahoo Finance, both quoted in AUD.
fn abc_on_a_broker_and_bhp_on_yahoo(fakes: &mut lib_database::FakeStores) {
    for (code, source, symbol) in [("ABC", "Broker", "ABC"), ("BHP", "yahoo-finance", "BHP.AX")] {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            code.into(),
            code.into(),
            lib_core::UnitKind::Equity,
            lib_units::Precision::of_kind(lib_core::UnitKind::Equity),
            lib_core::UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: source.to_string(),
                symbol: symbol.into(),
            }),
        ));
    }
}

#[test]
fn f_on_a_custom_sources_and_a_yahoo_unit_sends_their_headers_and_writes_their_prices() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, _) = common::fetching_shell_on_device(
        transport.clone(),
        responses,
        &dir,
        &[broker()],
        abc_on_a_broker_and_bhp_on_yahoo,
    );
    // ABC, AUD, BHP, …
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "f");
    let (_, abc) = transport.requests().pop().expect("f on ABC sent a request");
    assert_eq!(abc.url, "https://broker.example/quote/ABC");
    assert_eq!(abc.headers, [("X-Client".into(), "ledger; v1".into())]);
    transport.answer_last(200, r#"{"last":12.5}"#);
    shell.handle_event(Event::Tick);
    assert!(
        screen(&mut shell).contains("Fetched ABC at 12.50 AUD"),
        "{}",
        screen(&mut shell)
    );

    press(&mut shell, "j j f");
    let (_, bhp) = transport.requests().pop().expect("f on BHP sent a request");
    assert_eq!(
        bhp.headers,
        [(
            "User-Agent".into(),
            format!("Personal-Ledger/{}", env!("CARGO_PKG_VERSION"))
        )]
    );
    transport.answer_last(
        200,
        r#"{"chart":{"result":[{"meta":{"regularMarketPrice":52.52}}],"error":null}}"#,
    );
    shell.handle_event(Event::Tick);
    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched BHP at 52.52 AUD"), "{frame}");
}

#[test]
fn closing_the_ledger_drops_in_flight_fetches_without_writing() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j f");
    assert_eq!(transport.requests().len(), 1);

    run_command(&mut shell, "close");
    transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(!frame.contains("Fetched EUR"), "{frame}");
}

#[test]
fn f_answered_not_found_warns_and_flags_the_row_the_weekly_prices_and_last_fetch() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j f");
    transport.answer_last(404, r#"{"message":"not found"}"#);
    shell.handle_event(Event::Tick);

    let frame = large(&mut shell);
    // The Toast's text is cut to its box.
    assert!(
        frame.contains("! Couldn't fetch EUR: Frankfurter has no"),
        "{frame}"
    );
    assert!(frame.contains("Flags           fetch failed"), "{frame}");
    assert!(frame.contains("⚠ fetch failed"), "{frame}");

    let docked = common::screen_sized(&mut shell, 220, 60);
    assert!(docked.contains("Last fetch"), "{docked}");
    assert!(docked.contains("Failed just now · Not found"), "{docked}");
}

#[test]
fn f_failing_its_round_warns_and_shows_the_reason_in_last_updated() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j f");
    transport.answer(
        transport.requests()[0].0,
        lib_prices::TransportOutcome::Failed(lib_prices::TransportError::Offline),
    );
    shell.handle_event(Event::Tick);

    let frame = large(&mut shell);
    assert!(
        frame.contains("! Couldn't fetch from Frankfurter"),
        "{frame}"
    );
    let row = frame
        .lines()
        .find(|line| line.starts_with("Frankfurter"))
        .unwrap_or_else(|| panic!("no Frankfurter row:\n{frame}"));
    assert!(row.trim_end().ends_with("Offline"), "{row}");
}

#[test]
fn an_out_of_date_price_flags_the_weekly_prices_heading() {
    // The sample's btc, its prices written a day ago: past twice CoinGecko's 15 minutes.
    let ports = lib_units::fake::InMemoryPorts::sample(
        common::clock().now() - std::time::Duration::from_hours(24),
    );
    let (mut shell, _) = common::shell_on(
        Box::new(ports),
        std::rc::Rc::new(lib_database::InMemoryCommit::default()),
    );
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j");
    let frame = large(&mut shell);

    assert!(frame.contains("WEEKLY PRICES  BTC · CoinGecko"), "{frame}");
    assert!(frame.contains("⚠ Out of date"), "{frame}");
}

/// A Large terminal, tall enough for the weekly prices region to list every week it holds.
fn large(shell: &mut bin_tui::shell::Shell) -> String {
    common::screen_sized(shell, 160, 48)
}

#[test]
fn the_weekly_prices_region_draws_the_selected_units_price_history() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j");
    let frame = large(&mut shell);

    assert!(frame.contains("WEEKLY PRICES  BTC · CoinGecko"), "{frame}");
    assert!(frame.contains("this week · provisional"), "{frame}");
    for column in ["WEEK", "OPEN", "HIGH", "LOW", "CLOSE", "CHANGE"] {
        assert!(frame.contains(column), "{column} missing:\n{frame}");
    }
    let provisional = frame
        .lines()
        .filter(|line| line.contains(" provisional ") && !line.contains("this week"))
        .count();
    assert_eq!(provisional, 1, "only this week's row is tagged:\n{frame}");
    assert!(
        frame.contains("Newest week first · 12 of 52 weeks  ·  enter all prices"),
        "{frame}"
    );
}

#[test]
fn the_weekly_prices_region_keeps_the_last_unit_while_a_price_source_is_selected() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j Tab");
    let frame = large(&mut shell);

    assert!(frame.contains("WEEKLY PRICES  BTC · CoinGecko"), "{frame}");
}

#[test]
fn the_weekly_prices_region_says_why_the_base_and_an_unpriced_unit_have_no_prices() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    let base = large(&mut shell);
    assert!(
        base.contains("AUD is the base unit: everything is valued in it, so it has no price."),
        "{base}"
    );

    press(&mut shell, "j j");
    let vas = large(&mut shell);
    assert!(vas.contains("WEEKLY PRICES  VAS"), "{vas}");
    assert!(
        !vas.contains("VAS · "),
        "a Unit with no source names none: {vas}"
    );
    assert!(
        vas.contains("VAS has no prices yet. A fetch or backfill will fill this."),
        "{vas}"
    );
}

#[test]
fn a_priced_by_hand_units_week_shows_its_close_with_no_open_high_or_low() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j p");
    type_text(&mut shell, "42");
    press(&mut shell, "Enter");
    let frame = large(&mut shell);

    let row = frame
        .lines()
        .find(|line| line.contains("42.00") && line.contains("provisional"))
        .unwrap_or_else(|| panic!("no week of 42.00:\n{frame}"));
    assert_eq!(
        row.matches('—').count(),
        4,
        "OPEN, HIGH, LOW and CHANGE: {row}"
    );
    assert!(frame.contains("Newest week first · 1 of 1 week"), "{frame}");
}

#[test]
fn a_medium_terminal_shows_week_close_and_change_only() {
    let mut shell = shell();
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j");
    let frame = common::screen_sized(&mut shell, 96, 48);

    assert!(
        frame.contains("CLOSE") && frame.contains("CHANGE"),
        "{frame}"
    );
    assert!(!frame.contains("OPEN"), "{frame}");
    assert!(frame.contains("148,212.40"), "{frame}");
    assert!(
        frame
            .lines()
            .any(|line| line.contains("WEEKLY PRICES  BTC · CoinGecko")),
        "the heading names the Unit before the flag, which gives way:\n{frame}"
    );
}

#[test]
fn f_on_a_price_source_row_fetches_its_units_and_toasts_the_start_then_the_outcome() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab j f");

    assert_eq!(
        transport.urls(),
        ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
    );
    let started = screen(&mut shell);
    assert!(
        started.contains("Fetching prices from Frankfurter"),
        "{started}"
    );
    assert!(
        started.contains("Fetching\u{2026}"),
        "the row says so:\n{started}"
    );

    press(&mut shell, "f");
    assert_eq!(
        transport.requests().len(),
        1,
        "a second press sends nothing"
    );
    assert!(
        screen(&mut shell).contains("Already fetching prices from Frankfurter"),
        "a second press says so"
    );

    transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched EUR at 1.65 AUD"), "{frame}");
}

#[test]
fn coingeckos_edit_dialog_takes_a_masked_demo_key_and_remove_key_clears_it() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, conf) = common::device_shell(&dir, &[], "");
    // The sources list by name, so CoinGecko is first.
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab");
    let pane = common::screen_sized(&mut shell, 220, 60);
    assert!(
        pane.contains("API key") && pane.contains("Not set"),
        "{pane}"
    );

    press(&mut shell, "e");
    press(&mut shell, "Tab Tab");
    type_text(&mut shell, "demo");
    let typed = screen(&mut shell);
    assert!(
        typed.contains("\u{2022}\u{2022}\u{2022}\u{2022}"),
        "{typed}"
    );
    assert!(!typed.contains("demo"), "never drawn:\n{typed}");
    press(&mut shell, "Enter");
    let saved = common::screen_sized(&mut shell, 220, 60);
    assert!(saved.contains("Saved"), "{saved}");
    let written = common::read(&conf);
    assert!(
        written.contains("[Price-Source-coingecko]") && written.contains("api_key = \"demo\"\n"),
        "the key lands in this device's file: {written}"
    );

    press(&mut shell, "e");
    let open = screen(&mut shell);
    assert!(
        open.contains("Key saved · leave blank to keep it"),
        "{open}"
    );
    assert!(open.contains("[ Remove key ]"), "{open}");
    press(&mut shell, "Tab Tab Tab Enter");
    let removed = screen(&mut shell);
    assert!(!removed.contains("[ Remove key ]"), "{removed}");
    press(&mut shell, "Enter");

    let cleared = common::screen_sized(&mut shell, 220, 60);
    assert!(cleared.contains("Not set"), "{cleared}");
    assert!(
        !common::read(&conf).contains("api_key"),
        "{}",
        common::read(&conf)
    );
}

/// A file above the user's setting CoinGecko and a Custom source, Site, as a system file would.
const ABOVE: &str = "[Price-Source-coingecko]\nname = \"Coins\"\nupdates = daily\n\n\
                     [Price-Source-site]\nname = \"Site\"\nupdates = daily\n\
                     address = \"https://site.example\"\nrequest = \"/{symbol}\"\nprice_path = \"/p\"\n";

#[test]
fn a_source_a_file_above_the_users_sets_refuses_edit_and_delete_naming_the_file() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, conf) = common::device_shell(&dir, &[], ABOVE);
    run_command(&mut shell, "settings units");
    // The sources list by name: Coins first.
    press(&mut shell, "o Tab");
    let pane = common::screen_sized(&mut shell, 220, 60);
    assert!(pane.contains("Coins"), "{pane}");

    press(&mut shell, "e Enter");
    let refused = common::screen_sized(&mut shell, 220, 60);
    assert_eq!(
        refused.matches("sets this price source").count(),
        2,
        "the key note and Save's refusal name the file:\n{refused}"
    );
    press(&mut shell, "Esc");

    // Coins, Frankfurter, then Site.
    press(&mut shell, "j j");
    let pane = common::screen_sized(&mut shell, 220, 60);
    assert!(
        pane.contains("Site · custom") || pane.contains("https://site.example"),
        "{pane}"
    );
    press(&mut shell, "d");
    type_text(&mut shell, "Site");
    press(&mut shell, "Enter");
    let refused = common::screen_sized(&mut shell, 220, 60);
    assert!(
        refused.contains("Type Site to confirm") && refused.contains("sets this price source"),
        "Delete is refused, naming the file:\n{refused}"
    );
    assert_eq!(common::read(&conf), "", "the user's file is never written");
}

#[test]
fn t_on_a_price_source_row_tests_its_first_unit_and_answers_with_one_toast_writing_nothing() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab j t");
    assert_eq!(
        transport.urls(),
        ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
    );
    press(&mut shell, "t");
    assert!(
        screen(&mut shell).contains("Already testing Frankfurter"),
        "a second press says so"
    );
    assert_eq!(transport.requests().len(), 1);

    transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(
        frame.contains("Frankfurter works: EUR · 1.65 AUD"),
        "{frame}"
    );
    assert!(
        !frame.contains("Fetched EUR"),
        "a test writes no price:\n{frame}"
    );
}

#[test]
fn a_built_ins_edit_dialog_tests_its_symbol_field_inline() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab e");
    let open = screen(&mut shell);
    assert!(open.contains("[ Test ]"), "{open}");
    assert!(
        open.contains("bitcoin"),
        "the Symbol starts on CoinGecko's:\n{open}"
    );
    assert!(open.contains("Quoted in AUD, the base unit."), "{open}");
    assert!(open.contains("A test writes nothing."), "{open}");

    // Past Updates and the API key to the Symbol, where Enter tests.
    press(&mut shell, "Tab Tab Tab Enter");
    assert_eq!(
        transport.urls(),
        ["https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=aud"]
    );
    assert!(screen(&mut shell).contains("Testing…"));
    transport.answer_last(200, r#"{"bitcoin":{"aud":92568}}"#);
    shell.handle_event(Event::Tick);
    // The price passed, so the test asks CoinGecko's history too and is out until it lands.
    assert!(
        transport.urls()[1].contains("/coins/bitcoin/market_chart/range?"),
        "{:?}",
        transport.urls()
    );
    transport.answer_last(200, r#"{"prices":[[1792454400000,92000]]}"#);
    shell.handle_event(Event::Tick);

    let tested = screen(&mut shell);
    assert!(
        tested.contains("History · 1 point · newest Oct 20, 2026 · 92,000.00 AUD"),
        "{tested}"
    );
    assert!(tested.contains("Price found"), "{tested}");
    assert!(
        tested.contains("bitcoin · 92,568.00 AUD · tested"),
        "{tested}"
    );
    assert!(!tested.contains("Fetched BTC"), "{tested}");
}

#[test]
fn test_on_an_unsaved_custom_source_shows_no_price_and_its_response_indented() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab n");
    type_text(&mut shell, "Broker");
    // Past Note and Updates.
    press(&mut shell, "Tab Tab Tab");
    type_text(&mut shell, "https://broker.example");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/quote/{symbol}");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/last");
    // The form is taller than the usual terminal until focus moves down it.
    let incomplete = common::screen_sized(&mut shell, common::WIDTH, 60);
    assert!(
        incomplete.contains("Type a symbol to test."),
        "{incomplete}"
    );

    // Past Headers, Authentication and the History section.
    press(&mut shell, "Tab Tab Tab Tab Tab Tab Tab Tab");
    type_text(&mut shell, "ABC");
    press(&mut shell, "Enter");
    assert_eq!(transport.urls(), ["https://broker.example/quote/ABC"]);
    transport.answer_last(200, r#"{"price":12.5}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(frame.contains("No price"), "{frame}");
    assert!(frame.contains("Response · HTTP 200"), "{frame}");
    assert!(frame.contains(r#"    "price": 12.5"#), "indented:\n{frame}");
    assert!(frame.contains("Add price source"), "the form stays open");
}

/// Adds AED, quoted in aud, on Frankfurter, with an Account in it opened in June 2019, so every
/// week since then wants a Weekly Price. Its code sorts first, so opening the Units View selects it.
#[expect(
    clippy::expect_used,
    reason = "test helper: the sample has Accounts and the date is a literal"
)]
fn aed_held_since_2019(fakes: &mut lib_database::FakeStores) {
    let aed = lib_units::UnitRow::new(
        "AED".into(),
        "UAE Dirham".into(),
        lib_core::UnitKind::Currency,
        lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
        lib_core::UnitId::SEED_AUD,
        Some(lib_units::PriceLink {
            source: "frankfurter".into(),
            symbol: "AED".into(),
        }),
    );
    let mut account = fakes
        .accounts
        .accounts
        .accounts
        .first()
        .cloned()
        .expect("the sample has Accounts");
    account.id = lib_core::AccountId::new();
    account.name = "Dirham savings".into();
    account.unit = aed.id;
    account.opened_at = lib_core::Date::ymd(2019, 6, 5);
    fakes.accounts.accounts.accounts.push(account);
    fakes.units.units.units.push(aed);
}

/// The history request sent for AED.
#[expect(
    clippy::expect_used,
    reason = "test helper: no history request for AED should fail the test"
)]
fn aed_history(transport: &lib_prices::fake::FakeTransport) -> (lib_prices::RequestId, String) {
    transport
        .requests()
        .into_iter()
        .map(|(id, request)| (id, request.url))
        .find(|(_, url)| url.contains("/v2/rates?base=AED"))
        .expect("opening the Ledger asked AED's history")
}

#[test]
fn a_unit_with_accounts_opened_in_2019_fills_its_empty_weeks_back_to_then_on_open() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell_with(transport.clone(), responses, aed_held_since_2019);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    let (id, url) = aed_history(&transport);
    assert!(url.contains("&from=2019-06-03&"), "{url}");
    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(frame.contains("Fetching history\u{2026}"), "{frame}");

    // The TUI reads the real day, so the source answers for last week, whenever that is.
    let last_week = lib_units::WeeklyPrice::week_of(common::TODAY).add_days(-7);
    transport.answer(
        id,
        lib_prices::TransportOutcome::Answered {
            status: 200,
            body: format!(r#"[{{"date":"{last_week}","base":"AED","quote":"AUD","rate":2.3456}}]"#),
            retry_after: None,
        },
    );
    shell.handle_event(Event::Tick);

    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(
        frame.contains("2.35"),
        "last week's backfilled close:\n{frame}"
    );
    assert!(!frame.contains("Fetching history"), "{frame}");
    assert!(
        !frame.contains("Fetched AED"),
        "a backfill never toasts:\n{frame}"
    );
}

#[test]
fn a_failed_backfill_says_so_in_place_and_raises_no_toast() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell_with(transport.clone(), responses, aed_held_since_2019);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    let (id, _) = aed_history(&transport);

    transport.answer(
        id,
        lib_prices::TransportOutcome::Failed(lib_prices::TransportError::Offline),
    );
    shell.handle_event(Event::Tick);

    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(
        frame.contains("History failed \u{b7} Offline \u{b7} tries again in"),
        "{frame}"
    );
    assert!(!frame.contains("Couldn't fetch"), "never a Toast:\n{frame}");
    assert!(!frame.contains("fetch failed"), "{frame}");
}

#[test]
fn a_custom_sources_history_request_is_typed_and_tested_after_its_price() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "Tab n");
    type_text(&mut shell, "Broker");
    // Past Note and Updates.
    press(&mut shell, "Tab Tab Tab");
    type_text(&mut shell, "https://broker.example");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/quote/{symbol}");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/last");
    press(&mut shell, "Tab Tab Tab");
    type_text(&mut shell, "/history/{symbol}?from={from}&to={to}");
    let frame = common::screen_sized(&mut shell, 220, 80);
    assert!(frame.contains("History request"), "{frame}");
    assert!(frame.contains("Fill in Date path to test."), "{frame}");
    // Series: List of points, then the series, date and close paths.
    press(&mut shell, "Tab Tab");
    type_text(&mut shell, "/data");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/d");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/c");
    press(&mut shell, "Tab");
    type_text(&mut shell, "ABC");
    press(&mut shell, "Enter");
    transport.answer_last(200, r#"{"last":12.5}"#);
    shell.handle_event(Event::Tick);

    let asked = transport.urls();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(
        asked[1].starts_with("https://broker.example/history/ABC?from="),
        "{asked:?}"
    );
    transport.answer_last(
        200,
        r#"{"data":[{"d":"2026-11-19","c":1.2},{"d":1795132800,"c":"1.2345"}]}"#,
    );
    shell.handle_event(Event::Tick);

    let frame = common::screen_sized(&mut shell, 220, 80);
    assert!(frame.contains("Price found"), "{frame}");
    assert!(
        frame.contains("History · 2 points · newest Nov 20, 2026 · 1.23 AUD"),
        "{frame}"
    );
}

/// Adds AAA on a Custom source whose history is a list of `[ms, close]` pairs, AAB on one keyed
/// by date and AAC on one with no history request, each created three weeks ago. Their codes sort
/// first, so opening the Units View selects AAA.
fn custom_units(fakes: &mut lib_database::FakeStores) {
    let created = common::TODAY.add_days(-3 * 7);
    for (code, source) in [("AAA", "Pairs"), ("AAB", "Keyed"), ("AAC", "Plain")] {
        let mut unit = lib_units::UnitRow::new(
            code.into(),
            code.into(),
            lib_core::UnitKind::Custom,
            lib_units::Precision::of_kind(lib_core::UnitKind::Custom),
            lib_core::UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: source.to_string(),
                symbol: code.into(),
            }),
        );
        unit.created_on = Some(created);
        fakes.units.units.units.push(unit);
    }
}

/// The device's Custom sources [`custom_units`] links to: Pairs, whose history is a list of
/// `[ms, close]` pairs, Keyed, keyed by date, and Plain, with no history request.
fn custom_sources() -> Vec<lib_prices::PriceSourceRecord> {
    let mut records = Vec::new();
    let mut source = |name: &str, history: Option<lib_prices::HistoryEndpoint>| {
        lib_prices::add_custom_source(
            &mut records,
            name.into(),
            lib_prices::Endpoint {
                address: "https://rates.example".to_string().into(),
                request: "/{symbol}".to_string().into(),
                price_path: "/price".to_string().into(),
                auth: lib_prices::PriceSourceAuth::None,
                headers: Vec::new().into(),
                batch: None,
                history: history.map(lib_prices::HistoryRef::from),
            },
            lib_units::Updates::Daily,
        );
    };
    source(
        "Pairs",
        Some(lib_prices::HistoryEndpoint {
            request: "/pairs/{symbol}?from={from_unix}&to={to_unix}"
                .to_string()
                .into(),
            series_path: "/prices".to_string().into(),
            date_path: "/0".to_string().into(),
            price_path: "/1".to_string().into(),
            shape: lib_prices::SeriesShape::Points,
        }),
    );
    source(
        "Keyed",
        Some(lib_prices::HistoryEndpoint {
            request: "/keyed/{symbol}?from={from}&to={to}".to_string().into(),
            series_path: "/rates".to_string().into(),
            date_path: "".into(),
            price_path: "/{quote}".to_string().into(),
            shape: lib_prices::SeriesShape::Keyed,
        }),
    );
    source("Plain", None);
    records
}

#[test]
fn a_custom_source_backfills_from_either_shape_and_one_without_a_history_request_says_so() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, _) = common::fetching_shell_on_device(
        transport.clone(),
        responses,
        &dir,
        &custom_sources(),
        custom_units,
    );
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    let history = |path: &str| {
        transport
            .requests()
            .into_iter()
            .find(|(_, request)| request.url.contains(path))
            .map(|(id, _)| id)
    };
    assert!(
        !transport
            .urls()
            .iter()
            .any(|url| url.contains("AAC") && url != "https://rates.example/AAC"),
        "no history request, no backfill: only its price is asked"
    );

    // The TUI reads the real day, so each source answers for last week, whenever that is.
    let last_week = lib_units::WeeklyPrice::week_of(common::TODAY).add_days(-7);
    let millis = lib_core::Timestamp::at(last_week, lib_core::TimeOfDay::MIDNIGHT).unix_millis();
    let answer = |id, body: String| {
        transport.answer(
            id,
            lib_prices::TransportOutcome::Answered {
                status: 200,
                body,
                retry_after: None,
            },
        );
    };
    answer(
        history("/pairs/AAA").expect("AAA asked its history"),
        format!(r#"{{"prices":[[{millis},3.4567]]}}"#),
    );
    answer(
        history("/keyed/AAB").expect("AAB asked its history"),
        format!(r#"{{"rates":{{"{last_week}":{{"AUD":"5.6789"}}}}}}"#),
    );
    shell.handle_event(Event::Tick);

    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(frame.contains("3.46"), "AAA's backfilled close:\n{frame}");
    press(&mut shell, "j");
    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(frame.contains("5.68"), "AAB's backfilled close:\n{frame}");
    press(&mut shell, "j");
    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(
        frame.contains("Plain has no history request, so past weeks fill only by hand"),
        "{frame}"
    );
    assert!(!frame.contains("Fetching history"), "{frame}");
}

#[test]
fn z_in_btcs_prices_view_steps_to_daily_prices_naming_the_grain_and_back_to_weekly() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j Enter");
    assert!(large(&mut shell).contains("WEEKLY CLOSE"));

    press(&mut shell, "z");
    let fetching = large(&mut shell);
    assert!(fetching.contains("DAILY CLOSE"), "{fetching}");
    assert!(
        fetching.contains("Fetching daily prices from CoinGecko…"),
        "{fetching}"
    );
    let url = transport.urls().last().cloned().unwrap_or_default();
    assert!(
        url.starts_with("https://api.coingecko.com/api/v3/coins/bitcoin/market_chart/range"),
        "{url}"
    );

    let yesterday = common::TODAY.pred();
    let ms = lib_core::Timestamp::at(yesterday, lib_core::TimeOfDay::MIDNIGHT).unix_millis();
    transport.answer_last(200, &format!(r#"{{"prices":[[{ms},91234.5]]}}"#));
    shell.handle_event(Event::Tick);
    let daily = large(&mut shell);
    assert!(daily.contains("DAILY PRICES"), "{daily}");
    assert!(daily.contains("91,234.50"), "{daily}");
    assert!(!daily.contains("Fetched"), "no Toast:\n{daily}");

    press(&mut shell, "z z");
    assert!(large(&mut shell).contains("WEEKLY CLOSE"));
}

#[test]
fn a_failed_daily_request_says_why_in_place_without_a_toast() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j Enter z");
    transport.answer_last(404, "{}");
    shell.handle_event(Event::Tick);

    let frame = large(&mut shell);
    assert!(
        frame.contains("Couldn't fetch: CoinGecko has no bitcoin in AUD. Press z to go back"),
        "{frame}"
    );
    assert!(!frame.contains("Couldn't fetch BTC"), "no Toast:\n{frame}");
}

#[test]
fn units_fetch_all_from_the_palette_fetches_every_source_and_lands_each_price() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell(transport.clone(), responses);

    run_command(&mut shell, "units fetch-all");

    assert_eq!(
        transport.urls(),
        [
            "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=aud",
            "https://api.frankfurter.dev/v2/rate/EUR/AUD"
        ]
    );
    let started = screen(&mut shell);
    assert!(started.contains("Fetching"), "{started}");

    let coingecko = transport.requests()[0].0;
    transport.answer(
        coingecko,
        lib_prices::TransportOutcome::Answered {
            status: 200,
            body: r#"{"bitcoin":{"aud":92568}}"#.to_string(),
            retry_after: None,
        },
    );
    transport.answer_last(200, r#"{"base":"EUR","quote":"AUD","rate":1.6512}"#);
    shell.handle_event(Event::Tick);

    let frame = screen(&mut shell);
    assert!(frame.contains("Fetched BTC at 92,568.00 AUD"), "{frame}");
    assert!(frame.contains("Fetched EUR at 1.65 AUD"), "{frame}");
    assert!(!frame.contains("Fetching\u{2026}"), "{frame}");
}

/// Links BTC to "Broker", a Custom source this device lacks, so it reads Not on this device.
fn btc_on_a_broker_this_device_lacks(fakes: &mut lib_database::FakeStores) {
    for unit in &mut fakes.units.units.units {
        if unit.id == lib_core::UnitId::SEED_BTC
            && let Some(link) = &mut unit.link
        {
            link.source = "Broker".into();
        }
    }
}

/// The Units View, fetching through `transport`, with BTC (its source not on this device)
/// selected, on a device whose `personal-ledger.conf` in the folder returned holds no source.
#[expect(
    clippy::expect_used,
    reason = "test helper: a temporary directory that can't be made fails the test"
)]
fn on_btc_not_on_this_device(
    transport: lib_prices::fake::FakeTransport,
    responses: std::sync::mpsc::Receiver<lib_prices::PriceResponse>,
) -> (bin_tui::shell::Shell, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, _) = common::fetching_shell_on_device(
        transport,
        responses,
        &dir,
        &[],
        btc_on_a_broker_this_device_lacks,
    );
    run_command(&mut shell, "settings units");
    press(&mut shell, "o j");
    (shell, dir)
}

#[test]
fn a_unit_not_on_this_device_reads_so_in_the_table_and_summary_and_is_never_fetched() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let (mut shell, _dir) = on_btc_not_on_this_device(transport.clone(), responses);

    let frame = large(&mut shell);
    assert!(frame.contains("Broker · not on this device"), "{frame}");
    assert!(
        frame.contains("p add price source"),
        "p offers it:\n{frame}"
    );

    press(&mut shell, "f");
    assert!(
        !transport.urls().iter().any(|url| url.contains("bitcoin")),
        "{:?}",
        transport.urls()
    );
}

#[test]
fn p_adds_the_missing_source_under_its_name_and_the_unit_reads_it_and_fetches() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let (mut shell, dir) = on_btc_not_on_this_device(transport.clone(), responses);

    press(&mut shell, "p");
    let open = large(&mut shell);
    assert!(open.contains("Add price source"), "{open}");
    assert!(open.contains("Broker"), "the name is filled in:\n{open}");
    // From Updates, Name being read-only, to Address, Request and Price path.
    press(&mut shell, "Tab");
    type_text(&mut shell, "https://broker.example");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/q/{symbol}");
    press(&mut shell, "Tab");
    type_text(&mut shell, "/last");
    press(&mut shell, "Enter");

    let frame = large(&mut shell);
    assert!(!frame.contains("not on this device"), "{frame}");
    let conf = common::read(&dir.path().join("personal-ledger.conf"));
    assert!(
        conf.contains("[Price-Source-broker]\nname = \"Broker\"\n"),
        "the source lands in this device's file: {conf}"
    );
    assert!(
        transport
            .urls()
            .contains(&"https://broker.example/q/bitcoin".to_string()),
        "the Unit reads its source and fetches: {:?}",
        transport.urls()
    );
}

#[test]
fn cancel_on_add_price_source_leaves_the_unit_not_on_this_device() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let (mut shell, _dir) = on_btc_not_on_this_device(transport, responses);

    press(&mut shell, "p");
    assert!(large(&mut shell).contains("Add price source"));
    press(&mut shell, "Esc");

    let frame = large(&mut shell);
    assert!(frame.contains("Broker · not on this device"), "{frame}");
}

#[test]
fn editing_the_broker_source_rewrites_its_section_and_keeps_every_other_line() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, conf) = common::device_shell(&dir, &[broker()], "");
    let before = common::read(&conf);
    assert!(before.contains("[Price-Source-broker]"), "{before}");
    run_command(&mut shell, "settings units");
    // The sources list by name: Broker first.
    press(&mut shell, "o Tab");
    let pane = common::screen_sized(&mut shell, 220, 60);
    assert!(pane.contains("Broker"), "{pane}");

    // The Edit dialog opens on Updates, Hourly; Right steps it to Daily.
    press(&mut shell, "e Right Enter");
    let saved = common::screen_sized(&mut shell, 220, 60);
    assert!(saved.contains("Saved"), "{saved}");

    let after = common::read(&conf);
    assert!(
        after.contains("[Price-Source-broker]\nname = \"Broker\"\nupdates = daily\n"),
        "the section takes the new Updates: {after}"
    );
    for line in before.lines().filter(|line| !line.starts_with("updates")) {
        assert!(after.contains(line), "`{line}` is kept: {after}");
    }
}

#[test]
fn deleting_the_broker_source_with_its_name_typed_back_removes_its_section() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (mut shell, conf) = common::device_shell(&dir, &[broker()], "");
    assert!(common::read(&conf).contains("[Price-Source-broker]"));
    run_command(&mut shell, "settings units");
    press(&mut shell, "o Tab");

    press(&mut shell, "d");
    type_text(&mut shell, "Broker");
    press(&mut shell, "Enter");
    let deleted = common::screen_sized(&mut shell, 220, 60);
    assert!(!deleted.contains("Type Broker to confirm"), "{deleted}");

    let after = common::read(&conf);
    assert!(
        !after.contains("[Price-Source-broker]"),
        "the section is removed from this device's file: {after}"
    );
}

#[test]
fn a_unit_on_a_request_less_source_shows_its_note_in_the_pane() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let sources = [lib_prices::PriceSourceRecord::Custom(
        lib_prices::CustomSource {
            id: lib_prices::custom_source_id("Ledgerbook"),
            name: "Ledgerbook".into(),
            endpoint: None,
            note: Some("Ask the broker".into()),
            updates: lib_units::Updates::Daily,
        },
    )];
    let (mut shell, _) = common::device_shell_with(&dir, &sources, "", |fakes| {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            "HAND".into(),
            "Hand priced".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            lib_units::UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: "Ledgerbook".into(),
                symbol: String::new(),
            }),
        ));
    });
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j");
    let frame = common::screen_sized(&mut shell, 220, 60);
    assert!(frame.contains("Ask the broker"), "{frame}");
}

#[test]
fn a_unit_on_a_request_less_source_out_of_date_draws_price_due() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let sources = [lib_prices::PriceSourceRecord::Custom(
        lib_prices::CustomSource {
            id: lib_prices::custom_source_id("Ledgerbook"),
            name: "Ledgerbook".into(),
            endpoint: None,
            note: None,
            updates: lib_units::Updates::Daily,
        },
    )];
    let (mut shell, _) = common::device_shell_with(&dir, &sources, "", |fakes| {
        let mut hand = lib_units::UnitRow::new(
            "HAND".into(),
            "Hand priced".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            lib_units::UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: "Ledgerbook".into(),
                symbol: String::new(),
            }),
        );
        hand.record_price(
            "1.5".parse().expect("a decimal"),
            common::clock().today(),
            common::clock().now() - std::time::Duration::from_secs(49 * 3600),
        );
        fakes.units.units.units.push(hand);
    });
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    press(&mut shell, "j j j");
    let frame = large(&mut shell);
    assert!(frame.contains("price due"), "{frame}");
}

#[test]
fn f_on_a_linked_base_unit_is_not_offered_and_asks_nothing() {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut shell = common::fetching_shell_with(transport.clone(), responses, |fakes| {
        for unit in &mut fakes.units.units.units {
            if unit.id == lib_core::UnitId::SEED_AUD {
                unit.link = Some(lib_units::PriceLink {
                    source: "frankfurter".into(),
                    symbol: "AUD".into(),
                });
            }
        }
    });
    run_command(&mut shell, "settings units");
    press(&mut shell, "o");
    assert!(screen(&mut shell).contains("AUD"));

    press(&mut shell, "f");
    shell.handle_event(Event::Tick);

    assert!(
        transport.urls().is_empty(),
        "the base Unit has no price to fetch"
    );
    assert!(!screen(&mut shell).contains("Fetched AUD"));
}
