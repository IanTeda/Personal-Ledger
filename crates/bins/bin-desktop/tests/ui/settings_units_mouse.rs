//! The Settings Units page driven by clicks, on in-memory Units ports. Wiring and drawing only: a
//! click on a row, a menu entry, a **+**, a pane button or a Dialog control reaches the `lib-units`
//! Presenter as an event, and the page or Dialog draws the view model it builds. The rules are the
//! Presenter tests' in `lib-units`.

#![expect(
    clippy::expect_used,
    reason = "test code: a row missing from the page should fail the test loudly"
)]

use super::common;
use bin_desktop::shell::router::{SettingsPriceSourcesPageSnapshot, SettingsUnitsSnapshot};

use bin_desktop::{WindowSize, navigation::nav::Noun};
use common::{Harness, no_unit_users};
use gpui::TestAppContext;
use lib_core::{InstitutionId, UnitId};
use lib_database::FakeStores;
use lib_toast::{Notice, ToastKind};

fn on_units_at(app: &mut TestAppContext, size: WindowSize) -> Harness<'_> {
    to_units_at(Harness::new(app), size)
}

/// As [`on_units`], on stores no Unit is in use in, so a seeded Unit can be deleted.
fn on_units_unused(app: &mut TestAppContext) -> Harness<'_> {
    to_units_at(Harness::arrange(app, no_unit_users), WindowSize::Large)
}

fn on_units_with(app: &mut TestAppContext, arrange: impl FnOnce(&mut FakeStores)) -> Harness<'_> {
    to_units_at(
        Harness::arrange(app, |fakes| {
            no_unit_users(fakes);
            arrange(fakes);
        }),
        WindowSize::Large,
    )
}

fn to_units_at(mut ui: Harness<'_>, size: WindowSize) -> Harness<'_> {
    ui.resize_to(size);
    ui.press("g s");
    assert_eq!(ui.noun(), Noun::Settings);
    ui.click("settings-index-Units");
    assert_eq!(ui.settings_frame().page, "Units");
    ui
}

fn on_units(app: &mut TestAppContext) -> Harness<'_> {
    on_units_at(app, WindowSize::Large)
}

#[gpui::test]
fn a_notice_queued_while_a_dialog_handles_a_click_shows_once_the_click_returns(
    app: &mut TestAppContext,
) {
    let mut ui = on_units(app);
    ui.click("settings-add-unit");
    assert_eq!(ui.dialog(), Some("AddUnit"));

    ui.queue_notice(Notice::Toast(ToastKind::Info, "Quote fetched".into()));
    ui.click("add-unit-type");

    assert_eq!(ui.dialog(), Some("AddUnit"), "the Dialog stays open");
    assert_eq!(ui.toast_texts(), ["Quote fetched"]);
}

/// The selected Unit's code.
fn selected(ui: &mut Harness<'_>) -> String {
    ui.settings::<SettingsUnitsSnapshot>()
        .units
        .into_iter()
        .find(|unit| unit.selected)
        .map(|unit| unit.code)
        .unwrap_or_default()
}

#[gpui::test]
fn a_click_on_a_units_last_price_selects_its_row(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("unit-last-1");
    assert_eq!(selected(&mut ui), "BTC");
}

/// The open row menu's entries as their slugs.
fn menu(ui: &mut Harness<'_>) -> Option<Vec<&'static str>> {
    ui.settings::<SettingsUnitsSnapshot>().menu.map(|menu| {
        menu.entries
            .into_iter()
            .map(|entry| entry.action.slug())
            .collect()
    })
}

#[gpui::test]
fn clicking_the_units_index_entry_swaps_to_the_page(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g s");
    ui.click("settings-index-Accounts");
    assert_eq!(ui.settings_frame().page, "Accounts");

    ui.click("settings-index-Units");
    assert_eq!(ui.settings_frame().page, "Units");
    assert!(ui.is_drawn("settings-units-table"));
    assert!(
        !ui.is_drawn("settings-price-sources-table"),
        "Price Sources have their own page"
    );
}

#[gpui::test]
fn clicking_a_row_selects_it_and_focuses_the_page(app: &mut TestAppContext) {
    let mut ui = on_units(app);

    ui.click("unit-row-2");
    assert_eq!(selected(&mut ui), "VAS");
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn double_clicking_a_row_opens_its_edit_dialog(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.double_click("unit-row-1");
    assert_eq!(ui.dialog(), Some("EditUnit"));
    assert_eq!(ui.dialog_value("code").as_deref(), Some("BTC"));
    ui.click("edit-unit-cancel");
}

#[gpui::test]
fn a_right_click_opens_the_rows_menu_and_an_entry_runs_its_action(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-1");
    assert_eq!(selected(&mut ui), "BTC");
    assert_eq!(
        menu(&mut ui),
        Some(vec!["prices", "edit-unit", "delete-unit"])
    );
    assert!(ui.is_drawn("settings-units-menu"));

    ui.click("settings-units-menu-delete-unit");
    assert_eq!(menu(&mut ui), None);
    assert_eq!(ui.dialog(), Some("DeleteUnit"));
}

#[gpui::test]
fn a_press_outside_the_menu_closes_it(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-1");
    assert!(menu(&mut ui).is_some());

    ui.click("unit-row-0");
    assert_eq!(menu(&mut ui), None);
    assert_eq!(ui.dialog(), None);
}

#[gpui::test]
fn the_delete_dialogs_cancel_button_closes_it(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    assert_eq!(ui.dialog(), Some("DeleteUnit"));

    ui.click("delete-unit-cancel");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "VAS"]);
}

#[gpui::test]
fn deleting_a_unit_by_mouse_removes_its_row_once_the_code_is_typed(app: &mut TestAppContext) {
    let mut ui = on_units_with(app, common::unquote_units);
    let before = ui.unit_codes();

    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    for ch in before[0].chars() {
        ui.press(&ch.to_string());
    }
    ui.click("delete-unit-confirm");
    let after = ui.unit_codes();
    assert_eq!(after.len(), before.len() - 1);
    assert!(!after.contains(&before[0]));
}

#[gpui::test]
fn the_plus_button_opens_the_add_unit_dialog(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    assert!(
        !ui.is_drawn("settings-add-price-source"),
        "no table of sources here"
    );
    ui.click("settings-add-unit");
    assert_eq!(ui.dialog(), Some("AddUnit"));
    ui.click("add-unit-cancel");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "VAS"]);
}

#[gpui::test]
fn the_add_unit_controls_and_confirm_button_add_the_unit(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("settings-add-unit");
    ui.click("add-unit-confirm");
    assert_eq!(ui.dialog(), Some("AddUnit"), "disabled until Code and Name");

    ui.press("g o l d");
    ui.click("add-unit-type");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("true"));
    ui.click("add-unit-type-option-4");
    assert_eq!(ui.dialog_value("kind").as_deref(), Some("Commodity"));
    ui.click("add-unit-name");
    ui.press("G o l d");
    ui.click("add-unit-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.unit_rows().iter().find(|row| row.0 == "GOLD"),
        Some(&(
            "GOLD".to_string(),
            "Gold".to_string(),
            "Commodity".to_string()
        ))
    );
}

#[gpui::test]
fn choosing_a_source_by_click_shows_the_symbol_field(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("settings-add-unit");
    assert!(!ui.is_drawn("add-unit-symbol"));
    assert_eq!(
        ui.dialog_value("visible").as_deref(),
        Some("Code|Type|Name|Precision|Source|Quote")
    );

    ui.click("add-unit-source");
    let sources = ui.dialog_value("sources").unwrap_or_default();
    assert_eq!(sources.split('|').next(), Some("None (priced by hand)"));
    let custom_or_built_in = sources
        .split('|')
        .position(|source| source != "None (priced by hand)")
        .expect("a fetching source on offer");
    ui.click(&format!("add-unit-source-option-{custom_or_built_in}"));
    assert_eq!(
        ui.dialog_value("visible").as_deref(),
        Some("Code|Type|Name|Precision|Source|Symbol|Quote")
    );
    assert!(ui.is_drawn("add-unit-symbol"));
}

#[gpui::test]
fn the_base_units_disabled_deactivate_button_leaves_the_dialog_open(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    assert!(ui.is_drawn("delete-unit-base-note"));

    ui.click("delete-unit-confirm");
    assert_eq!(ui.dialog(), Some("DeleteUnit"));
    assert_eq!(ui.inactive_unit_codes(), Vec::<String>::new());
}

#[gpui::test]
fn the_edit_dialog_draws_the_usage_line(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-edit-unit");
    assert!(ui.is_drawn("unit-form-usage"));
}

#[gpui::test]
fn the_delete_confirm_button_deactivates_a_unit_in_use(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    assert_eq!(ui.dialog_value("in_use").as_deref(), Some("true"));

    ui.click("delete-unit-confirm");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.inactive_unit_codes(), ["BTC"]);

    ui.right_click("unit-row-1");
    assert_eq!(
        menu(&mut ui),
        Some(vec![
            "prices",
            "edit-unit",
            "reactivate-unit",
            "delete-unit"
        ])
    );
    ui.click("settings-units-menu-reactivate-unit");
    assert!(ui.inactive_unit_codes().is_empty());
}

#[gpui::test]
fn the_new_base_select_moves_the_base_by_click(app: &mut TestAppContext) {
    let mut ui = on_units_with(app, common::unquote_units);
    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    ui.click("delete-unit-new-base");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("true"));
    ui.click("delete-unit-new-base-option-1");
    assert_eq!(
        ui.dialog_value("new_base").as_deref(),
        Some("VAS — Vanguard Aus Shares")
    );
    ui.press("a u d");
    ui.click("delete-unit-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.base_unit_code().as_deref(), Some("VAS"));
}

#[gpui::test]
fn an_institutions_usual_unit_select_reassigns_it_by_click(app: &mut TestAppContext) {
    let mut ui = on_units_unused(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    assert_eq!(
        ui.dialog_value("usual_units").as_deref(),
        Some("Cryptocurrency Exchange=None")
    );
    ui.click("delete-unit-usual-unit-0");
    assert_eq!(ui.dialog_value("select_open").as_deref(), Some("true"));
    ui.click("delete-unit-usual-unit-0-option-2");
    assert_eq!(
        ui.dialog_value("usual_units").as_deref(),
        Some("Cryptocurrency Exchange=VAS — Vanguard Aus Shares")
    );
    ui.press("b t c");
    ui.click("delete-unit-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.unit_codes(), ["AUD", "VAS"]);
    assert_eq!(
        ui.usual_unit_code(InstitutionId::SEED_CRYPTO_EXCHANGE)
            .as_deref(),
        Some("VAS")
    );
}

#[gpui::test]
fn the_named_base_units_two_selects_are_each_chosen_by_click(app: &mut TestAppContext) {
    let mut ui = on_units_with(app, |fakes| {
        common::unquote_units(fakes);
        common::name_usual_unit(fakes, InstitutionId::SEED_WESTPAC, UnitId::SEED_AUD);
    });
    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    ui.click("delete-unit-new-base");
    ui.click("delete-unit-new-base-option-1");
    ui.click("delete-unit-usual-unit-0");
    assert_eq!(
        ui.dialog_value("focused").as_deref(),
        Some("Westpac Banking")
    );
    ui.click("delete-unit-usual-unit-0-option-1");
    ui.press("a u d");
    ui.click("delete-unit-confirm");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.base_unit_code().as_deref(), Some("VAS"));
    assert_eq!(
        ui.usual_unit_code(InstitutionId::SEED_WESTPAC).as_deref(),
        Some("BTC")
    );
}

#[gpui::test]
fn confirming_a_named_unit_untouched_by_click_leaves_its_institution_on_none(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_unused(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    ui.press("b t c");
    ui.click("delete-unit-confirm");

    assert_eq!(ui.unit_codes(), ["AUD", "VAS"]);
    assert_eq!(
        ui.usual_unit_code(InstitutionId::SEED_CRYPTO_EXCHANGE),
        None
    );
}

#[gpui::test]
fn cancel_on_a_named_units_delete_reassigns_nothing(app: &mut TestAppContext) {
    let mut ui = on_units_unused(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    ui.click("delete-unit-usual-unit-0");
    ui.click("delete-unit-usual-unit-0-option-1");
    ui.click("delete-unit-cancel");

    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "VAS"]);
    assert_eq!(
        ui.usual_unit_code(InstitutionId::SEED_CRYPTO_EXCHANGE)
            .as_deref(),
        Some("BTC")
    );
}

#[gpui::test]
fn at_x_large_the_pane_draws_its_groups_and_its_buttons_open_the_dialogs(app: &mut TestAppContext) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    for group in ["unit", "source", "price", "accounts", "activity"] {
        assert!(ui.is_drawn(&format!("units-pane-{group}")), "{group}");
    }

    ui.click("units-pane-add-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    ui.click("add-price-source-cancel");
    ui.click("unit-row-1");
    ui.click("units-pane-edit-unit");
    assert_eq!(ui.dialog(), Some("EditUnit"));
    assert_eq!(ui.dialog_value("code").as_deref(), Some("BTC"));
}

#[gpui::test]
fn at_x_large_the_pane_draws_a_units_accounts(app: &mut TestAppContext) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    ui.click("unit-row-1");
    let page = ui.settings::<SettingsUnitsSnapshot>();
    let accounts = page
        .pane
        .expect("docked")
        .groups
        .into_iter()
        .find_map(|group| match group {
            lib_units::presenter::PaneGroup::Accounts(accounts) => Some(accounts),
            _ => None,
        })
        .expect("an ACCOUNTS group");
    assert!(!accounts.rows.is_empty(), "BTC's sample Accounts");
    assert!(accounts.rows.iter().all(|row| {
        row.value
            .as_deref()
            .is_some_and(|value| value.ends_with(" AUD"))
    }));
    assert!(
        accounts.rows.iter().all(|row| {
            row.balance
                .strip_suffix(" BTC")
                .and_then(|amount| amount.split_once('.'))
                .is_some_and(|(_, places)| places.len() == 8)
        }),
        "BTC's balances show at its Precision of 8"
    );
}

#[gpui::test]
fn a_click_on_precision_focuses_it_for_typing(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("unit-row-1");
    ui.press("e");
    assert_eq!(ui.dialog(), Some("EditUnit"));
    assert_eq!(ui.dialog_value("precision").as_deref(), Some("8"));

    ui.click("edit-unit-precision");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Precision"));
    ui.press("backspace 4");
    ui.click("edit-unit-confirm");
    assert_eq!(ui.dialog(), None);

    ui.click("unit-row-1");
    ui.press("e");
    assert_eq!(ui.dialog_value("precision").as_deref(), Some("4"));
}

#[gpui::test]
fn edit_units_precision_arrows_step_it(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("unit-row-1");
    ui.press("e");
    assert_eq!(ui.dialog_value("precision").as_deref(), Some("8"));

    ui.click("edit-unit-precision-down");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Precision"));
    ui.click("edit-unit-precision-down");
    ui.click("edit-unit-precision-up");
    ui.click("edit-unit-confirm");
    assert_eq!(ui.dialog(), None);

    ui.click("unit-row-1");
    ui.press("e");
    assert_eq!(ui.dialog_value("precision").as_deref(), Some("7"));
}

#[gpui::test]
fn the_base_glyph_follows_the_unit_picked_on_ledger(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    assert_eq!(ui.base_unit_code().as_deref(), Some("AUD"));
    ui.click("settings-index-Ledger");
    ui.click("settings-ledger-base-unit");
    ui.click("settings-ledger-base-unit-option-1");
    ui.click("settings-index-Units");
    assert_ne!(ui.base_unit_code().as_deref(), Some("AUD"));
}

#[gpui::test]
fn deleting_a_unit_other_units_quote_shows_the_refusal_and_keeps_it(app: &mut TestAppContext) {
    let mut ui = on_units_unused(app);
    ui.right_click("unit-row-0");
    ui.click("settings-units-menu-delete-unit");
    ui.press("a u d");
    ui.click("delete-unit-confirm");

    assert_eq!(ui.dialog(), Some("DeleteUnit"));
    assert!(
        ui.dialog_value("refusal")
            .is_some_and(|text| text.starts_with("AUD is the quote unit of 2 other units")),
        "the refusal says how many units quote it"
    );
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "VAS"]);
}

/// A device holding Ledgerbook, a Custom source with no request, and a Ledger with HAND on it,
/// quoted in aud and never priced: HAND is priced by hand.
fn on_units_with_hand_on_ledgerbook(app: &mut TestAppContext) -> Harness<'_> {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let ledgerbook = lib_prices::PriceSourceRecord::Custom(lib_prices::CustomSource {
        id: lib_prices::custom_source_id("Ledgerbook"),
        name: "Ledgerbook".into(),
        endpoint: None,
        note: None,
        updates: lib_units::Updates::Daily,
    });
    let ui = Harness::fetching_with(app, (transport, responses), vec![ledgerbook], |fakes| {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            "HAND".into(),
            "Hand priced".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: "Ledgerbook".into(),
                symbol: String::new(),
            }),
        ));
    });
    to_units_at(ui, WindowSize::Large)
}

#[gpui::test]
fn clicking_a_unit_on_a_request_less_source_shows_its_note_in_the_pane(app: &mut TestAppContext) {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let ledgerbook = lib_prices::PriceSourceRecord::Custom(lib_prices::CustomSource {
        id: lib_prices::custom_source_id("Ledgerbook"),
        name: "Ledgerbook".into(),
        endpoint: None,
        note: Some("Ask the broker".into()),
        updates: lib_units::Updates::Daily,
    });
    let ui = Harness::fetching_with(app, (transport, responses), vec![ledgerbook], |fakes| {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            "HAND".into(),
            "Hand priced".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            UnitId::SEED_AUD,
            Some(lib_units::PriceLink {
                source: "Ledgerbook".into(),
                symbol: String::new(),
            }),
        ));
    });
    let mut ui = to_units_at(ui, WindowSize::XLarge);
    ui.click("unit-row-2");

    let facts: Vec<(String, String)> = ui
        .settings::<SettingsUnitsSnapshot>()
        .pane
        .expect("docked at X-Large")
        .groups
        .into_iter()
        .filter_map(|group| match group {
            lib_units::presenter::PaneGroup::Source(source) => Some(source.facts),
            _ => None,
        })
        .flatten()
        .map(|fact| (fact.label, fact.value))
        .collect();
    assert!(
        facts.contains(&("Note".to_string(), "Ask the broker".to_string())),
        "{facts:?}"
    );
    assert!(facts.iter().all(|(label, _)| label != "URL"), "{facts:?}");
}

#[gpui::test]
fn the_set_price_menu_entry_sets_a_price_on_a_unit_on_a_request_less_source(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_with_hand_on_ledgerbook(app);
    assert_eq!(ui.unit_codes(), ["AUD", "BTC", "HAND", "VAS"]);

    ui.right_click("unit-row-2");
    let entries = menu(&mut ui).expect("HAND has a menu");
    assert!(entries.contains(&"set-price"), "{entries:?}");
    assert!(
        !entries.contains(&"fetch-now"),
        "Ledgerbook has no request: {entries:?}"
    );
    ui.click("settings-units-menu-set-price");
    assert_eq!(ui.dialog(), Some("SetPrice"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("Set price — HAND")
    );
    ui.click("set-price-close");
    ui.press("3");
    ui.click("set-price-confirm");

    assert_eq!(ui.dialog(), None);
    let hand = ui
        .settings::<SettingsUnitsSnapshot>()
        .units
        .into_iter()
        .find(|unit| unit.code == "HAND")
        .expect("HAND is listed");
    assert_eq!(hand.last_price, "3.00 AUD");
}

#[gpui::test]
fn the_set_price_menu_entry_and_pane_button_open_set_price_and_confirm_sets_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    ui.right_click("unit-row-2");
    ui.click("settings-units-menu-set-price");
    assert_eq!(ui.dialog(), Some("SetPrice"));
    ui.click("set-price-cancel");
    assert_eq!(ui.dialog(), None);
    ui.right_click("unit-row-1");
    assert!(
        !menu(&mut ui)
            .expect("BTC has a menu")
            .contains(&"set-price"),
        "BTC is priced by CoinGecko"
    );
    // The open menu draws over the rows under btc, so it closes before vas is clicked.
    ui.press("escape");
    ui.click("unit-row-2");

    ui.click("units-pane-set-price");
    assert_eq!(ui.dialog(), Some("SetPrice"));
    ui.click("set-price-week");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Week"));
    ui.click("set-price-close");
    ui.press("7 . 5");
    ui.click("set-price-confirm");

    assert_eq!(ui.dialog(), None);
    let prices: Vec<_> = ui
        .settings::<SettingsUnitsSnapshot>()
        .pane
        .expect("docked at X-Large")
        .groups
        .into_iter()
        .filter_map(|group| match group {
            lib_units::presenter::PaneGroup::Source(source) => Some(source.facts),
            _ => None,
        })
        .flatten()
        .filter(|fact| fact.label == "Last price")
        .map(|fact| fact.value)
        .collect();
    assert_eq!(prices, ["7.50 AUD"]);
}

#[gpui::test]
fn the_headers_undo_takes_back_a_deactivation_and_its_list_redoes_it(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    ui.click("delete-unit-confirm");
    assert_eq!(ui.inactive_unit_codes(), ["BTC"]);

    ui.click("topbar-undo");
    assert!(ui.inactive_unit_codes().is_empty(), "BTC is active again");

    ui.click("topbar-undo-menu");
    ui.click("topbar-history-redo-1");
    assert_eq!(ui.inactive_unit_codes(), ["BTC"]);
}

#[gpui::test]
fn the_headers_undo_takes_back_a_unit_deleted_by_mouse(app: &mut TestAppContext) {
    let mut ui = on_units_with(app, common::unquote_units);
    let before = ui.unit_codes();
    ui.right_click("unit-row-1");
    ui.click("settings-units-menu-delete-unit");
    ui.press("b t c");
    ui.click("delete-unit-confirm");
    assert!(!ui.unit_codes().contains(&"BTC".to_string()));

    ui.click("topbar-undo");

    let mut after = ui.unit_codes();
    after.sort();
    assert_eq!(after, before, "BTC back");
}

#[gpui::test]
fn clicking_a_unit_shows_its_price_history(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    let unit = |ui: &mut Harness<'_>| {
        ui.settings::<SettingsUnitsSnapshot>()
            .history
            .expect("a PRICE HISTORY")
            .unit
    };
    ui.click("unit-row-1");
    assert_eq!(unit(&mut ui), UnitId::SEED_BTC);
    assert!(ui.is_drawn("units-history-row-0"));

    ui.click("unit-row-2");
    assert_eq!(unit(&mut ui), UnitId::SEED_VAS);
    assert!(ui.is_drawn("units-history-empty"));
}

#[gpui::test]
fn a_click_on_price_history_selects_nothing(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("unit-row-1");
    ui.click("units-history-row-0");

    let page = ui.settings::<SettingsUnitsSnapshot>();
    let selected: Vec<_> = page
        .units
        .iter()
        .filter(|unit| unit.selected)
        .map(|unit| unit.code.as_str())
        .collect();
    assert_eq!(selected, ["BTC"]);
    assert!(
        ui.settings::<Option<bin_desktop::shell::router::UnitPricesSnapshot>>()
            .is_none()
    );
}

/// Links BTC to "Broker", a Custom source this device lacks, so it reads Not on this device.
fn btc_on_a_broker_this_device_lacks(fakes: &mut FakeStores) {
    let btc = fakes
        .units
        .units
        .units
        .iter_mut()
        .find(|unit| unit.id == UnitId::SEED_BTC)
        .expect("btc is seeded");
    if let Some(link) = &mut btc.link {
        link.source = "Broker".into();
    }
}

fn btc_line(ui: &mut Harness<'_>) -> lib_units::presenter::UnitLine {
    ui.settings::<SettingsUnitsSnapshot>()
        .units
        .into_iter()
        .find(|unit| unit.code == "BTC")
        .expect("BTC is listed")
}

/// The Units page at X-Large with BTC, whose source this device lacks, clicked.
fn on_btc_not_on_this_device(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = to_units_at(
        Harness::arrange(app, btc_on_a_broker_this_device_lacks),
        WindowSize::XLarge,
    );
    ui.click("unit-row-1");
    assert_eq!(selected(&mut ui), "BTC");
    ui
}

#[gpui::test]
fn a_unit_not_on_this_device_draws_so_and_its_pane_button_adds_the_source_by_click(
    app: &mut TestAppContext,
) {
    let mut ui = on_btc_not_on_this_device(app);
    assert_eq!(
        btc_line(&mut ui).price_source,
        "Broker · not on this device"
    );
    assert!(ui.is_drawn("units-pane-add-linked-source"));

    ui.click("units-pane-add-linked-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Broker"));
    ui.click("price-source-name");
    ui.press("x");
    assert_eq!(
        ui.dialog_value("name").as_deref(),
        Some("Broker"),
        "the name is read-only"
    );
    ui.click("price-source-address");
    ui.press("h t t p s : / / b . e x a m p l e");
    ui.click("price-source-request");
    ui.press("/ q");
    ui.click("price-source-price-path");
    ui.press("/ l a s t");
    ui.click("add-price-source-confirm");

    assert_eq!(ui.dialog(), None);
    let btc = btc_line(&mut ui);
    assert_eq!(btc.price_source, "Broker");
    assert!(!btc.not_on_device);
    assert!(
        ui.is_drawn("units-pane-open-source"),
        "the pane draws the source it now reads"
    );
}

#[gpui::test]
fn the_add_dialogs_cancel_button_leaves_the_unit_not_on_this_device(app: &mut TestAppContext) {
    let mut ui = on_btc_not_on_this_device(app);
    ui.click("units-pane-add-linked-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));

    ui.click("add-price-source-cancel");

    assert_eq!(ui.dialog(), None);
    assert!(btc_line(&mut ui).not_on_device);
    assert!(ui.is_drawn("units-pane-add-linked-source"));
}

#[gpui::test]
fn the_panes_open_source_button_steps_settings_to_price_sources_and_back_returns_with_the_row_kept(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    ui.click("unit-row-1");
    assert!(ui.is_drawn("units-pane-open-source"));

    ui.click("units-pane-open-source");

    assert_eq!(ui.settings_frame().page, "PriceSources");
    let selected_source = ui
        .settings::<SettingsPriceSourcesPageSnapshot>()
        .rows
        .into_iter()
        .find(|row| row.line.selected)
        .map(|row| row.line.name);
    assert_eq!(
        selected_source.as_deref(),
        Some("CoinGecko"),
        "BTC's source"
    );

    ui.click("topbar-back");
    assert_eq!(ui.settings_frame().page, "Units");
    assert_eq!(selected(&mut ui), "BTC", "the row as it was left");

    ui.click("topbar-forward");
    assert_eq!(ui.settings_frame().page, "PriceSources");
}

#[gpui::test]
fn a_unit_with_no_sources_pane_offers_add_price_source_and_its_click_opens_the_dialog(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    ui.click("unit-row-2");
    assert_eq!(selected(&mut ui), "VAS", "VAS is priced by hand");
    assert!(ui.is_drawn("units-pane-add-source"));
    assert!(
        !ui.is_drawn("units-pane-open-source"),
        "it has no source to open"
    );
    assert!(!ui.is_drawn("units-pane-add-linked-source"));

    ui.click("units-pane-add-source");

    assert_eq!(ui.dialog(), Some("AddPriceSource"));
}

#[gpui::test]
fn at_x_large_add_price_source_on_a_hand_priced_unit_saves_with_a_toast_on_units(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    assert_eq!(selected(&mut ui), "AUD", "AUD has no source");

    ui.click("units-pane-add-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    ui.type_word("broker");
    // Past Note and Updates.
    ui.press("tab tab tab");
    ui.type_word("h");
    ui.press("tab");
    ui.type_word("p");
    ui.press("tab");
    ui.type_word("q");
    ui.press("enter");

    assert_eq!(ui.dialog(), None, "{:?}", ui.dialog_value("refusal"));
    assert_eq!(ui.settings_frame().page, "Units", "Units stays showing");
    assert!(
        ui.visible_toasts().contains(&(
            "Success".to_string(),
            "Saved price source broker".to_string()
        )),
        "Price Sources isn't showing, so the save Toasts on Units at X-Large"
    );
}

#[gpui::test]
fn a_linked_base_units_menu_offers_neither_fetch_price_now_nor_set_price(app: &mut TestAppContext) {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let ui = Harness::fetching_with(app, (transport, responses), Vec::new(), |fakes| {
        for unit in &mut fakes.units.units.units {
            if unit.id == UnitId::SEED_AUD {
                unit.link = Some(lib_units::PriceLink {
                    source: "frankfurter".into(),
                    symbol: "AUD".into(),
                });
            }
        }
    });
    let mut ui = to_units_at(ui, WindowSize::XLarge);
    assert_eq!(ui.unit_codes()[0], "AUD");

    ui.click("unit-row-0");
    let pane = ui
        .settings::<SettingsUnitsSnapshot>()
        .pane
        .expect("a docked pane");
    let dormant = pane.groups.iter().any(|group| match group {
        lib_units::presenter::PaneGroup::Source(source) => source
            .facts
            .iter()
            .any(|fact| fact.value == "Not priced while it is the base unit"),
        _ => false,
    });
    assert!(dormant, "the pane says the base unit is not priced");

    ui.right_click("unit-row-0");
    let entries = menu(&mut ui).expect("AUD has a menu");
    assert!(
        !entries.contains(&"fetch-now") && !entries.contains(&"set-price"),
        "{entries:?}"
    );
}
