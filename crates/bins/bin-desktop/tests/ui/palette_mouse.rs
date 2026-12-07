//! The command palette opened and driven with the mouse. The status line's `:` hint opens it; a
//! click on a result row selects it, a double-click runs it as enter does, hovering a row shows its
//! description on the bar without moving the selection, and the wheel steps the selection a row a
//! notch (#1723). The input takes the mouse as every text box does: a click places the caret and a
//! drag selects.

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

    ui.press("a c c o u n t s space n e w");

    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(
        drawn.signatures.first().map(String::as_str),
        Some(":accounts new [name]")
    );
    assert_eq!(drawn.status.as_deref(), Some("[name] Everyday Spending"));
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
    assert_eq!(at_rest.unavailable[dashboard], None);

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

/// The open palette's match list, which, filtered, has no group headers, so a match's index is
/// its visible row's.
fn matches(ui: &mut Harness<'_>) -> Vec<&'static str> {
    ui.read(|s| s.palette_snapshot())
        .map(|palette| palette.matches)
        .unwrap_or_default()
}

/// The visible row of the listed Command `name`, in a filtered palette whose rows all fit.
#[expect(
    clippy::panic,
    reason = "a test helper: a Command not listed fails the test"
)]
fn row_of(ui: &mut Harness<'_>, name: &str) -> String {
    let row = matches(ui)
        .iter()
        .position(|matched| *matched == name)
        .unwrap_or_else(|| panic!("{name} is listed"));
    format!("palette-row-{row}")
}

fn selected(ui: &mut Harness<'_>) -> Option<&'static str> {
    ui.read(|s| s.palette_snapshot()).and_then(|p| p.selected)
}

#[gpui::test]
fn a_click_on_a_row_selects_it_and_typing_still_filters(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let before = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(before.selected, Some("settings general"));
    assert_eq!(ui.palette_drawn().expect("open").status, None);

    let row = row_of(&mut ui, "settings ai-connections");
    ui.click(&row);

    assert_eq!(selected(&mut ui), Some("settings ai-connections"));
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("unavailable \u{2014} not yet built"),
        "the status line follows the selection"
    );
    let clicked = ui.palette_drawn().expect("open").description;
    assert!(clicked.is_some(), "the bar follows the selection");
    assert_ne!(clicked, before.description);

    ui.press("a i");
    let typed = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(typed.input, "settings ai", "the input kept the keys");
    assert!(
        typed.matches.len() < before.matches.len(),
        "typing still filters"
    );
    assert_eq!(typed.matches.first(), Some(&"settings ai-connections"));
}

/// Double-clicks `:help`'s row and checks it ran: the palette closed and Help opened.
fn double_click_runs_help(mut ui: Harness<'_>) {
    ui.press(": h e l");

    let row = row_of(&mut ui, "help");
    ui.double_click(&row);

    assert_eq!(ui.read(|s| s.palette_snapshot()), None, "it ran");
    assert!(ui.read(|s| s.help_open()));
}

#[gpui::test]
fn a_double_click_on_a_row_runs_its_command(app: &mut TestAppContext) {
    double_click_runs_help(Harness::new(app));
}

#[gpui::test]
fn a_double_click_runs_its_command_with_select_unbound(app: &mut TestAppContext) {
    double_click_runs_help(Harness::with_keybindings(
        app,
        KeyBindingConfig::overriding("select", ""),
    ));
}

#[gpui::test]
fn a_double_click_on_an_unavailable_row_is_refused_with_its_reason(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    ui.press(": c l o");

    let row = row_of(&mut ui, "close");
    ui.double_click(&row);

    let palette = ui.read(|s| s.palette_snapshot()).expect("still open");
    assert_eq!(palette.selected, Some("close"));
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("unavailable \u{2014} No Ledger open")
    );
}

/// The selected match, and the first other match.
#[expect(
    clippy::expect_used,
    reason = "a test helper: a palette with no selection or one match fails the test"
)]
fn selected_and_another(
    selected: Option<&'static str>,
    matches: &[&'static str],
) -> (&'static str, &'static str) {
    let selected = selected.expect("a Command is selected");
    let other = *matches
        .iter()
        .find(|name| **name != selected)
        .expect("a second match");
    (selected, other)
}

#[gpui::test]
fn hovering_a_row_shows_its_description_and_leaving_gives_the_bar_back(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let before = ui.read(|s| s.palette_snapshot()).expect("open");
    let (selected, other) = selected_and_another(before.selected, &before.matches);

    let row = row_of(&mut ui, other);
    ui.hover(&row);

    let hovered = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(
        hovered.selected,
        Some(selected),
        "hover leaves the selection"
    );
    assert_ne!(hovered.description, before.description);
    assert!(hovered.description.is_some());
    assert_eq!(
        ui.palette_drawn().expect("open").description,
        hovered.description,
        "the bar draws the hovered row's description"
    );

    ui.hover("palette-input");

    let left = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(
        left.description, before.description,
        "the bar is given back"
    );
    assert_eq!(left.selected, Some(selected));
}

#[gpui::test]
fn moving_from_a_row_onto_a_group_header_gives_the_bar_back(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(":");
    ui.press("down");
    let before = ui.read(|s| s.palette_snapshot()).expect("open");
    let (_, other) = selected_and_another(before.selected, &before.matches);
    let selected_description = before.description.clone();

    // At rest the first visible row is the first group's header, the row below it its first match.
    ui.hover("palette-row-1");
    let hovered = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(hovered.hovered, Some(other), "the first match is hovered");
    assert_ne!(hovered.description, selected_description);

    ui.hover("palette-row-0");

    let header = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(
        header.description, selected_description,
        "the bar gives back the selected row's description"
    );
    assert_eq!(
        ui.palette_drawn().expect("open").description,
        selected_description
    );
    assert_eq!(
        ui.palette_drawn().expect("open").hovered,
        None,
        "a header rests the hover on no row"
    );
}

#[gpui::test]
fn hovering_the_selected_row_shades_no_row(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(":");
    ui.press("down");
    // After one step the selected match is the second one, at row 2 below the first group's header.
    let selected = ui
        .read(|s| s.palette_snapshot())
        .expect("open")
        .selected
        .expect("a Command is selected");

    ui.hover("palette-row-2");

    let hovered = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(
        hovered.hovered,
        Some(selected),
        "the model names the selected row as hovered"
    );
    assert_eq!(
        ui.palette_drawn().expect("open").hovered,
        None,
        "the selected row keeps its own shade, so no row is drawn as hovered"
    );
}

#[gpui::test]
fn a_step_key_after_hovering_a_row_leaves_no_row_hovered(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(":");
    ui.press("down");
    ui.hover("palette-row-1");
    assert!(
        ui.palette_drawn().expect("open").hovered.is_some(),
        "the hovered row is drawn as hovered"
    );

    ui.press("down");

    let stepped = ui.read(|s| s.palette_snapshot()).expect("open");
    assert_eq!(
        ui.palette_drawn().expect("open").hovered,
        None,
        "the step clears the hover on the rows drawn"
    );
    assert!(stepped.selected.is_some());
}

/// The wheel turned over the palette's first row by `delta`.
fn wheel(ui: &mut Harness<'_>, delta: gpui::ScrollDelta) {
    let position = ui.bounds("palette-row-0").center();
    ui.wheel_at(position, delta);
}

#[gpui::test]
fn a_wheel_notch_moves_the_selection_one_row_down_then_up(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let rows = matches(&mut ui);
    assert_eq!(selected(&mut ui), Some(rows[0]));

    wheel(&mut ui, gpui::ScrollDelta::Lines(gpui::point(0.0, -3.0)));
    assert_eq!(selected(&mut ui), Some(rows[1]), "a notch down");

    wheel(&mut ui, gpui::ScrollDelta::Lines(gpui::point(0.0, -3.0)));
    assert_eq!(selected(&mut ui), Some(rows[2]), "another notch down");

    wheel(&mut ui, gpui::ScrollDelta::Lines(gpui::point(0.0, 3.0)));
    assert_eq!(selected(&mut ui), Some(rows[1]), "a notch up");
}

#[gpui::test]
fn a_trackpads_smooth_deltas_add_up_to_a_row_a_step(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let rows = matches(&mut ui);
    let half = gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-18.0)));

    wheel(&mut ui, half);
    assert_eq!(selected(&mut ui), Some(rows[0]), "half a row moves nothing");

    wheel(&mut ui, half);
    assert_eq!(
        selected(&mut ui),
        Some(rows[1]),
        "a row's height steps once"
    );
}

#[gpui::test]
fn a_partial_trackpad_delta_does_not_carry_into_a_reopened_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let rows = matches(&mut ui);
    let half = gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-18.0)));
    wheel(&mut ui, half);
    assert_eq!(selected(&mut ui), Some(rows[0]), "half a row moves nothing");

    ui.press("esc");
    ui.press(": s e t t i n g s space");
    let rows = matches(&mut ui);
    let reopened = selected(&mut ui);

    wheel(&mut ui, half);
    assert_eq!(
        selected(&mut ui),
        reopened,
        "the first delta's half row is not carried"
    );
    assert_eq!(reopened, Some(rows[0]));
}
