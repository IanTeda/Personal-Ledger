//! The command palette opened with the mouse. Palette result rows have no click handler, so the
//! only mouse entry is the status line's `:` hint; running a result is a keyboard flow. The input
//! takes the mouse as every text box does: a click places the caret and a drag selects.

use super::common;
use lib_core::configuration::KeyBindingConfig;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

#[gpui::test]
fn clicking_the_command_hint_opens_the_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.click("hint-command");

    assert!(ui.read(|s| s.palette_snapshot()).is_some());
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Command);
}

#[gpui::test]
fn a_palette_opened_by_click_is_driven_by_keys(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("t r a n s a c t i o n s enter");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
}

#[gpui::test]
fn the_command_hint_does_nothing_outside_normal_mode(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("?");

    ui.click("hint-command");

    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Dialog);
}

#[gpui::test]
fn a_palette_opened_by_click_lists_each_command_with_its_live_key(app: &mut TestAppContext) {
    let mut ui =
        Harness::with_keybindings(app, KeyBindingConfig::overriding("jump_dashboard", "g h"));

    ui.click("hint-command");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    let key = |name: &str| {
        let row = palette.matches.iter().position(|matched| *matched == name);
        row.map(|row| palette.keys[row].clone())
    };
    assert_eq!(key("dashboard").as_deref(), Some("g h"));
    assert_eq!(key("units set-base").as_deref(), Some("B"));
    assert_eq!(key("toasts").as_deref(), Some("\u{2014}"));
}

#[gpui::test]
fn a_module_command_runs_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("t a g s space m e r g e enter");

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.dialog(), Some("MergeTags"));
}

// One Command of each of the Shell's tables, each from a palette opened by a click.

#[gpui::test]
fn help_runs_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("h e l p enter");

    assert!(ui.read(|s| s.help_open()));
}

#[gpui::test]
fn dashboard_runs_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("d a s h b o a r d enter");

    assert_eq!(ui.read(|s| s.palette_snapshot()), None, "it ran");
    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn close_runs_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("c l o s e enter");

    assert_eq!(ui.ledger_path(), None);
}

#[gpui::test]
fn toasts_toggle_runs_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("t o a s t s space t o g g l e enter");

    assert!(!ui.toasts().on);
}

#[gpui::test]
fn a_dropped_command_matches_nothing_in_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("s e a r c h");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, None);
    assert!(palette.matches.is_empty());
}

/// The point just right of the boundary before character `index` of the palette's input, on its
/// text's row: where a click puts the caret at `index`. The x is the input shaped as the row draws
/// it, extra-bold at 15px, so it follows the window's text system rather than a hard-coded width.
fn input_point(ui: &mut Harness<'_>, index: usize) -> gpui::Point<gpui::Pixels> {
    let input = ui
        .read(|s| s.palette_snapshot())
        .map(|palette| palette.input)
        .unwrap_or_default();
    ui.text_point_styled(
        "palette-input-text",
        &input,
        index,
        gpui::px(15.0),
        |style| {
            style.font_family = bin_desktop::theme::type_scale::FONT_FAMILY.into();
            style.font_weight = gpui::FontWeight::EXTRA_BOLD;
        },
    )
}

#[gpui::test]
fn a_click_in_the_palettes_input_places_the_caret(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": b u d");

    let at = input_point(&mut ui, 1);
    let none = gpui::Modifiers::none();
    ui.cx.simulate_mouse_down(at, gpui::MouseButton::Left, none);
    ui.cx.simulate_mouse_up(at, gpui::MouseButton::Left, none);
    ui.cx.run_until_parked();

    let placed = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(placed.input_caret, 1);
    assert_eq!(placed.input_selection, None);
    ui.press("i");
    assert_eq!(
        ui.read(|s| s.palette_snapshot())
            .map(|palette| palette.input),
        Some("biud".to_string()),
        "typing goes in at the click"
    );
}

#[gpui::test]
fn a_drag_in_the_palettes_input_selects_what_it_crosses(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": b u d g e t s");

    let (from, to) = (input_point(&mut ui, 1), input_point(&mut ui, 4));
    let none = gpui::Modifiers::none();
    ui.cx
        .simulate_mouse_down(from, gpui::MouseButton::Left, none);
    ui.cx.simulate_mouse_move(to, gpui::MouseButton::Left, none);
    ui.cx.simulate_mouse_up(to, gpui::MouseButton::Left, none);
    ui.cx.run_until_parked();

    let dragged = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(dragged.input_selection, Some(1..4));
    assert_eq!(dragged.input_caret, 4);
    assert_eq!(dragged.input, "budgets", "a selection changes no text");
}

#[gpui::test]
fn a_palette_opened_by_click_draws_placeholders_and_previews_the_argument(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("o p e n");

    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(
        drawn.signatures.first().map(String::as_str),
        Some(":open [path]")
    );
    assert_eq!(
        drawn.status.as_deref(),
        Some("[path] ~/ledgers/household.pldb")
    );
    ui.bounds("palette-status");
}

#[gpui::test]
fn a_palette_opened_by_click_in_a_narrow_window_gives_a_cut_signature_whole(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.resize(gpui::size(gpui::px(420.0), gpui::px(900.0)));
    ui.click("hint-command");

    ui.press("b u d g e t s space b u d g");

    let drawn = ui.palette_drawn().expect("open");
    assert!(drawn.signatures[0].ends_with('\u{2026}'));
    assert_eq!(
        drawn.status.as_deref(),
        Some("budgets budget-category [category] [amount]")
    );
}

#[gpui::test]
fn a_palette_opened_by_click_with_no_ledger_lists_close_unavailable_and_runs_nothing(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    ui.click("hint-command");

    let at_rest = ui.read(|s| s.palette_snapshot()).expect("open");
    let dashboard = at_rest
        .matches
        .iter()
        .position(|name| *name == "dashboard")
        .expect("dashboard is listed");
    assert_eq!(
        at_rest.unavailable[dashboard],
        Some(lib_shell::Unavailable::NoOpenLedger)
    );

    ui.press("c l o s e");
    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("close"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NoOpenLedger)
    );
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("unavailable \u{2014} No Ledger open")
    );

    ui.press("enter");

    assert!(ui.read(|s| s.palette_snapshot()).is_some(), "still open");
    assert!(!ui.refused_without_ledger());
}

#[gpui::test]
fn a_screen_not_yet_built_runs_from_a_palette_opened_by_click_to_its_placeholder(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("a c c o u n t s enter");

    assert_eq!(ui.noun(), Noun::Accounts);
    assert!(ui.is_drawn("placeholder-view"));
    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
}

#[gpui::test]
fn a_palette_opened_by_click_draws_each_rows_colon_and_the_thumb_while_it_overflows(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    let drawn = ui.palette_drawn().expect("open");
    assert!(drawn.signatures.iter().all(|s| s.starts_with(':')));
    assert!(ui.is_drawn("palette-thumb"));
    assert!(ui.is_drawn("palette-more-below"));

    ui.press("e x i t");
    // A selector once drawn stays findable, so the list that fits is read from what it draws.
    let fits = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(fits.more_below, 0);
    assert!(!fits.thumb);
}

#[gpui::test]
fn a_settings_and_a_colour_command_run_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("s e t t i n g s space l o g s enter");

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.settings_frame().page, "Logs");

    // The page's own hints replace the status line's `:` hint.
    ui.press(":");
    ui.press("c o l o u r - t h e m e space n o r d enter");

    assert_eq!(ui.colour_choice().0.as_deref(), Some("nord"));
    assert_eq!(ui.settings_frame().page, "Display");
}

#[gpui::test]
fn an_unbuilt_settings_command_is_unavailable_from_a_palette_opened_by_click(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("s e t t i n g s space h i s t o r y");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("settings history"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );
}

#[gpui::test]
fn an_institutions_and_an_unbuilt_accounts_command_from_a_palette_opened_by_click(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("a c c o u n t s space r e a c t i v a t e");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("accounts reactivate"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );
    ui.press("escape");

    ui.click("hint-command");
    ui.press("i n s t i t u t i o n s space n e w enter");

    assert!(
        ui.dialog()
            .is_some_and(|dialog| dialog.contains("Institution"))
    );
}

#[gpui::test]
fn a_payees_command_and_an_unbuilt_one_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("p a y e e s space r e a c t i v a t e");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("payees reactivate"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );
    ui.press("escape");

    ui.click("hint-command");
    ui.press("p a y e e s space n e w enter");

    assert!(ui.dialog().is_some_and(|dialog| dialog.contains("Payee")));
}

#[gpui::test]
fn a_budgets_command_and_an_unbuilt_reports_one_from_a_palette_opened_by_click(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("r e p o r t s");

    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("reports"));
    assert_eq!(
        palette.unavailable[0],
        Some(lib_shell::Unavailable::NotYetBuilt)
    );
    ui.press("escape");

    ui.click("hint-command");
    ui.press("b u d g e t s space s e t - a m o u n t");
    let palette = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(palette.selected, Some("budgets set-amount"));
    assert_eq!(palette.unavailable[0], None);
}

#[gpui::test]
fn a_balance_checks_action_runs_from_a_palette_opened_by_click_to_its_placeholder(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("b a l a n c e - c h e c k s space n e w enter");

    assert_eq!(ui.noun(), Noun::BalanceChecks);
    assert!(ui.is_drawn("placeholder-view"));
    assert_eq!(ui.read(|s| s.palette_snapshot()), None);
}

#[gpui::test]
fn a_transactions_import_from_a_palette_opened_by_click(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.click("hint-command");

    ui.press("t r a n s a c t i o n s space i m p o r t enter");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.import().is_some());
}
