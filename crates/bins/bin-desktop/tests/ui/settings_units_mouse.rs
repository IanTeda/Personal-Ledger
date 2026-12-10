//! The Settings Units page driven by clicks, on in-memory Units ports. Wiring and drawing only: a
//! click on a row, a menu entry, a **+**, a pane button or a Dialog control reaches the `lib-units`
//! Presenter as an event, and the page or Dialog draws the view model it builds. The rules are the
//! Presenter tests' in `lib-units`.

#![expect(
    clippy::expect_used,
    reason = "test code: a row missing from the page should fail the test loudly"
)]

use super::common;
use bin_desktop::shell::router::{
    PriceSourcesFocused, SettingsPriceSourcesSnapshot, SettingsUnitsSnapshot,
};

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

/// The focused table's selected row: a Unit's code, or a Price Source's name while the Price
/// Sources table has focus.
fn selected(ui: &mut Harness<'_>) -> String {
    if ui.settings::<PriceSourcesFocused>().0 {
        ui.settings::<SettingsPriceSourcesSnapshot>()
            .sources
            .into_iter()
            .find(|source| source.selected)
            .map(|source| source.name)
            .unwrap_or_default()
    } else {
        ui.settings::<SettingsUnitsSnapshot>()
            .units
            .into_iter()
            .find(|unit| unit.selected)
            .map(|unit| unit.code)
            .unwrap_or_default()
    }
}

#[gpui::test]
fn a_click_on_a_units_last_price_selects_its_row(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("unit-last-1");
    assert_eq!(selected(&mut ui), "BTC");
}

/// The focused table's open row menu's entries as their slugs.
fn menu(ui: &mut Harness<'_>) -> Option<Vec<&'static str>> {
    let entries = if ui.settings::<PriceSourcesFocused>().0 {
        ui.settings::<SettingsPriceSourcesSnapshot>()
            .menu
            .map(|menu| menu.entries)
    } else {
        ui.settings::<SettingsUnitsSnapshot>()
            .menu
            .map(|menu| menu.entries)
    };
    entries.map(|entries| {
        entries
            .into_iter()
            .map(|entry| entry.action.slug())
            .collect()
    })
}

fn source_row(ui: &mut Harness<'_>, name: &str) -> String {
    let index = ui
        .settings::<SettingsPriceSourcesSnapshot>()
        .sources
        .iter()
        .position(|source| source.name == name)
        .expect("a source by that name is listed");
    format!("price-source-row-{index}")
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
    assert!(ui.is_drawn("settings-price-sources-table"));
}

#[gpui::test]
fn clicking_a_row_selects_it_and_focuses_the_page(app: &mut TestAppContext) {
    let mut ui = on_units(app);

    ui.click("unit-row-2");
    assert_eq!(selected(&mut ui), "VAS");
    assert!(ui.settings_frame().page_focused);
    let row = source_row(&mut ui, "Frankfurter");
    ui.click(&row);
    assert_eq!(selected(&mut ui), "Frankfurter");
}

#[gpui::test]
fn double_clicking_a_row_opens_its_edit_dialog(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.double_click("unit-row-1");
    assert_eq!(ui.dialog(), Some("EditUnit"));
    assert_eq!(ui.dialog_value("code").as_deref(), Some("BTC"));
    ui.click("edit-unit-cancel");

    let row = source_row(&mut ui, "CoinGecko");
    ui.double_click(&row);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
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
    let row = source_row(&mut ui, "CoinGecko");
    ui.right_click(&row);
    assert_eq!(menu(&mut ui), Some(vec!["test-source", "edit-source"]));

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
fn the_plus_buttons_open_their_tables_add_dialogs(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("settings-add-price-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
    ui.click("add-price-source-cancel");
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
fn choosing_a_source_by_click_shows_the_symbol_and_quote_fields(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("settings-add-unit");
    assert!(!ui.is_drawn("add-unit-symbol"));
    assert_eq!(
        ui.dialog_value("visible").as_deref(),
        Some("Code|Type|Name|Precision|Source")
    );

    ui.click("add-unit-source");
    let sources = ui.dialog_value("sources").unwrap_or_default();
    let custom_or_built_in = sources
        .split('|')
        .position(|source| source != "Manual entry")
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
fn a_built_ins_updates_control_and_save_button_rename_it(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "Frankfurter");
    ui.double_click(&row);
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    assert!(ui.is_drawn("edit-built-in-source-facts"));

    ui.click("edit-built-in-source-updates-2");
    assert_eq!(ui.dialog_value("updates").as_deref(), Some("Daily"));
    ui.press("x");
    ui.click("edit-built-in-source-confirm");

    assert_eq!(ui.dialog(), None);
    let names: Vec<String> = ui
        .settings::<SettingsPriceSourcesSnapshot>()
        .sources
        .into_iter()
        .map(|source| source.name)
        .collect();
    assert!(names.contains(&"Frankfurterx".to_string()));
}

#[gpui::test]
fn manual_entry_opens_no_menu_and_no_dialog(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "Manual entry");
    ui.right_click(&row);
    assert_eq!(menu(&mut ui), None);
    ui.double_click(&row);
    assert_eq!(ui.dialog(), None);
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
    ui.click("units-pane-open-source");
    assert!(
        ui.settings::<PriceSourcesFocused>().0,
        "Open source focuses the Price Sources table"
    );
    assert_eq!(selected(&mut ui), "CoinGecko");
    ui.click("units-pane-edit-source");
    assert_eq!(ui.dialog(), Some("EditBuiltInPriceSource"));
    ui.click("edit-built-in-source-cancel");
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
fn the_menus_test_entry_tests_the_source_and_its_edit_dialogs_button_tests_inline(
    app: &mut TestAppContext,
) {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let mut ui = Harness::fetching(app, (transport.clone(), responses), |_| {});
    ui.resize_to(WindowSize::Large);
    ui.press("g s");
    ui.click("settings-index-Units");
    let row = source_row(&mut ui, "CoinGecko");
    ui.right_click(&row);
    ui.click("settings-units-menu-test-source");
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
    ui.click("settings-units-menu-edit-source");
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
fn clicking_add_price_source_opens_its_dialog(app: &mut TestAppContext) {
    let mut ui = on_units(app);

    ui.click("settings-add-price-source");
    assert_eq!(ui.dialog(), Some("AddPriceSource"));
}

#[gpui::test]
fn clicking_a_custom_sources_headers_field_focuses_it_for_typing(app: &mut TestAppContext) {
    let mut ui = on_units(app);
    ui.click("settings-add-price-source");

    ui.click("price-source-headers");
    assert_eq!(ui.dialog_value("field").as_deref(), Some("Headers"));
    ui.press("a : space b");

    assert_eq!(ui.dialog_value("headers").as_deref(), Some("a: b"));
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
fn clicking_a_unit_shows_its_price_history_and_a_price_source_keeps_it(app: &mut TestAppContext) {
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

    ui.click("price-source-row-0");
    assert_eq!(unit(&mut ui), UnitId::SEED_BTC);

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

#[gpui::test]
fn clicking_a_source_whose_round_failed_shows_its_reason_and_last_fetch(app: &mut TestAppContext) {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let ui = Harness::fetching(app, (transport.clone(), responses), |fakes| {
        fakes.units.units.units.push(lib_units::UnitRow::new(
            "EUR".into(),
            "Euro".into(),
            lib_core::UnitKind::Currency,
            lib_units::Precision::of_kind(lib_core::UnitKind::Currency),
            lib_units::PriceLink {
                source: "frankfurter".into(),
                symbol: "EUR".into(),
                quote: UnitId::SEED_AUD,
            },
        ));
    });
    let mut ui = to_units_at(ui, WindowSize::XLarge);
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

    let row = source_row(&mut ui, "Frankfurter");
    assert!(ui.is_drawn(&row.replace("row", "failed")));
    ui.click(&row);

    assert_eq!(selected(&mut ui), "Frankfurter");
    let view = ui.settings::<SettingsPriceSourcesSnapshot>();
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
fn fetch_price_now_is_in_the_unit_and_source_row_menus_and_the_pane_and_clicking_it_fetches(
    app: &mut TestAppContext,
) {
    let (transport, responses) = lib_prices::fake::FakeTransport::channel();
    let ui = Harness::fetching(app, (transport.clone(), responses), |_| {});
    let mut ui = to_units_at(ui, WindowSize::XLarge);

    // BTC is on CoinGecko, so its menu offers Fetch price now ahead of Delete.
    ui.right_click("unit-row-1");
    assert_eq!(
        menu(&mut ui),
        Some(vec!["prices", "edit-unit", "fetch-now", "delete-unit"])
    );
    ui.press("escape");

    // Manual entry's Units take a price by hand, so there is nothing to fetch.
    ui.right_click("unit-row-2");
    assert!(
        !menu(&mut ui)
            .expect("VAS has a menu")
            .contains(&"fetch-now")
    );
    ui.press("escape");

    let coingecko = source_row(&mut ui, "CoinGecko");
    ui.right_click(&coingecko);
    assert_eq!(
        menu(&mut ui),
        Some(vec!["fetch-now", "test-source", "edit-source"])
    );
    ui.click("settings-units-menu-fetch-now");

    assert!(
        transport
            .urls()
            .iter()
            .all(|url| url.contains("api.coingecko.com")),
        "{:?}",
        transport.urls()
    );
    assert!(!transport.urls().is_empty());
    assert!(
        ui.toast_texts()
            .contains(&"Fetching prices from CoinGecko\u{2026}".to_string())
    );
    ui.click("units-pane-fetch-now");
    assert!(
        ui.toast_texts()
            .contains(&"Already fetching prices from CoinGecko".to_string())
    );
}

#[gpui::test]
fn clicking_coingeckos_key_field_takes_a_demo_key_and_remove_key_clears_it(
    app: &mut TestAppContext,
) {
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "CoinGecko");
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
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "CoinGecko");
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
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "CoinGecko");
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
    let mut ui = on_units(app);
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
    let mut ui = on_units(app);
    let row = source_row(&mut ui, "CoinGecko");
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

/// Links BTC to "Broker", a Custom source this device lacks, so it reads Not on this device.
fn btc_on_a_broker_this_device_lacks(fakes: &mut FakeStores) {
    let btc = fakes
        .units
        .units
        .units
        .iter_mut()
        .find(|unit| unit.id == UnitId::SEED_BTC)
        .expect("btc is seeded");
    btc.link.source = "Broker".into();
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
fn each_table_draws_its_own_pane_and_keeps_its_selection_while_the_other_has_focus(
    app: &mut TestAppContext,
) {
    let mut ui = on_units_at(app, WindowSize::XLarge);
    ui.click("unit-row-1");
    assert!(ui.is_drawn("units-pane-unit"), "the Units table's pane");

    let frankfurter = source_row(&mut ui, "Frankfurter");
    ui.click(&frankfurter);
    assert!(ui.settings::<PriceSourcesFocused>().0);
    assert!(
        ui.is_drawn("units-pane-values"),
        "the Price Sources table's pane"
    );
    assert!(
        ui.settings::<SettingsUnitsSnapshot>()
            .units
            .iter()
            .any(|unit| unit.selected && unit.code == "BTC"),
        "the Units table keeps BTC selected"
    );

    ui.click("unit-row-0");
    assert!(!ui.settings::<PriceSourcesFocused>().0);
    assert!(
        ui.settings::<SettingsPriceSourcesSnapshot>()
            .sources
            .iter()
            .any(|source| source.selected && source.name == "Frankfurter"),
        "the Price Sources table keeps Frankfurter selected"
    );
}
