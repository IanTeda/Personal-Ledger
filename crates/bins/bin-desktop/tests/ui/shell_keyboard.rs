//! The Shell driven by keys alone: `g` jumps, the primary rail's browse-and-commit, focus
//! zone cycling, the rail toggle, the modes the global keys enter and leave, and the order a key
//! is offered in (`bin_desktop`'s `input::route_key`), each step winning a key a later one also
//! binds, Undo and Redo as keys the Shell keeps, the status message answering one key, the hints naming rebound keys, and the rail's
//! badges following a commit. Assertions read `NavState` and the rail counts back from `Root`,
//! never pixels.

#![expect(
    clippy::expect_used,
    reason = "test support: a sample row or count the test relies on missing should fail it loudly"
)]

use lib_core::configuration::KeyBindingConfig;
use std::time::Duration;

use super::common;

use bin_desktop::{
    WindowSize,
    navigation::nav::{FocusZone, InputMode, Noun, RailMode},
};
use common::Harness;
use gpui::TestAppContext;
use lib_shell::RailCounts;

fn focus(ui: &mut Harness<'_>) -> FocusZone {
    ui.read(|shell| shell.nav().focus())
}

fn mode(ui: &mut Harness<'_>) -> InputMode {
    ui.read(|shell| shell.nav().mode())
}

fn rail(ui: &mut Harness<'_>) -> RailMode {
    ui.rail()
}

/// Every `g` jump's default chord and the Noun it lands on.
fn jumps() -> impl Iterator<Item = (&'static str, Noun)> {
    lib_shell::keymap::GLOBAL_BINDINGS
        .iter()
        .filter_map(|binding| match binding.event {
            lib_shell::ShellCommand::Jump(noun) => Some((binding.chord, noun)),
            _ => None,
        })
        .filter(|(chord, _)| !chord.is_empty())
}

#[gpui::test]
fn starts_on_dashboard_in_normal_mode_with_focus_in_the_view(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(focus(&mut ui), FocusZone::View);
    assert_eq!(mode(&mut ui), InputMode::Normal);
    assert_eq!(rail(&mut ui), RailMode::Expanded);
}

#[gpui::test]
fn every_g_jump_lands_on_its_noun(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for (chord, noun) in jumps() {
        ui.press(chord);
        assert_eq!(ui.noun(), noun, "{chord}");
    }
}

#[gpui::test]
fn the_header_is_the_wordmark_alone_on_every_view(app: &mut TestAppContext) {
    for window_size in [WindowSize::Medium, WindowSize::Large] {
        let mut ui = Harness::new(app);
        ui.resize_to(window_size);
        let wordmark = ui.bounds("topbar-brand").size;
        for (chord, _) in jumps() {
            ui.press(chord);
            assert_eq!(
                ui.bounds("topbar-brand").size,
                wordmark,
                "{chord} at {window_size:?}: no View suffix"
            );
        }
    }
}

#[gpui::test]
fn g_followed_by_an_unbound_key_changes_nothing(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g t");

    ui.press("g z");

    assert_eq!(ui.noun(), Noun::Transactions);
    // The chord was consumed: a bare `l` is not half of a new one.
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn escape_clears_a_pending_g(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g escape t");

    assert_eq!(ui.noun(), Noun::Dashboard, "`t` after Esc is not a jump");
}

#[gpui::test]
fn a_g_jump_survives_a_slow_second_key_on_the_wall_clock(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g");
    // Real time only: the executor's clock stands still, so the pending `g` is still live.
    std::thread::sleep(bin_desktop::shell::router::PENDING_G_TIMEOUT + Duration::from_millis(100));
    ui.press("t");

    assert_eq!(ui.noun(), Noun::Transactions);
}

#[gpui::test]
fn a_pending_g_lapses_once_the_executor_clock_passes_its_timeout(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("g");
    ui.advance_clock(bin_desktop::shell::router::PENDING_G_TIMEOUT + Duration::from_millis(1));
    ui.press("t");

    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "`t` after a lapsed `g` is not a jump"
    );
}

#[gpui::test]
fn tab_cycles_focus_between_the_view_and_the_primary_rail(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g t");

    ui.press("tab");
    assert_eq!(focus(&mut ui), FocusZone::PrimaryRail);
    ui.press("tab");
    assert_eq!(focus(&mut ui), FocusZone::View);
    ui.press("shift-tab");
    assert_eq!(focus(&mut ui), FocusZone::PrimaryRail);
}

#[gpui::test]
fn tab_reaches_the_context_rail_with_a_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": r e p o r t s enter");

    ui.press("tab");
    assert_eq!(focus(&mut ui), FocusZone::PrimaryRail);
    ui.press("tab");
    assert_eq!(focus(&mut ui), FocusZone::ContextRail);
    ui.press("tab");
    assert_eq!(focus(&mut ui), FocusZone::View);
    ui.press("shift-tab");
    assert_eq!(focus(&mut ui), FocusZone::ContextRail);
}

#[gpui::test]
fn the_primary_rail_browses_without_committing_until_enter(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("tab");

    ui.press("j j");
    assert_eq!(ui.read(|s| s.nav().primary_highlight()), Noun::Documents);
    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "browsing alone does not navigate"
    );
    assert_eq!(focus(&mut ui), FocusZone::PrimaryRail);

    ui.press("enter");
    assert_eq!(ui.noun(), Noun::Documents);
    assert_eq!(focus(&mut ui), FocusZone::View);
}

#[gpui::test]
fn the_primary_rail_jumps_to_its_first_and_last_rows(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("tab");

    ui.press("shift-g");
    assert_eq!(ui.read(|s| s.nav().primary_highlight()), Noun::Settings);
    ui.press("g g");
    assert_eq!(ui.read(|s| s.nav().primary_highlight()), Noun::Dashboard);
    ui.press("k");
    assert_eq!(
        ui.read(|s| s.nav().primary_highlight()),
        Noun::Dashboard,
        "clamps at the first row"
    );
}

#[gpui::test]
fn b_toggles_the_primary_rail(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("b");
    assert_eq!(rail(&mut ui), RailMode::Collapsed);
    ui.press("b");
    assert_eq!(rail(&mut ui), RailMode::Expanded);
}

#[gpui::test]
fn the_rail_is_icons_at_medium_and_expanded_at_large(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.resize_to(WindowSize::Medium);
    assert_eq!(rail(&mut ui), RailMode::Collapsed);
    assert!(ui.is_drawn("primary-rail-collapsed-Budgets"));

    ui.resize_to(WindowSize::Large);
    assert_eq!(rail(&mut ui), RailMode::Expanded);
    assert!(ui.is_drawn("primary-rail-Budgets"));
}

#[gpui::test]
fn b_holds_only_until_the_window_crosses_a_breakpoint(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.resize_to(WindowSize::Medium);

    ui.press("b");
    assert_eq!(
        rail(&mut ui),
        RailMode::Expanded,
        "b expands the Medium rail"
    );

    ui.resize_to(WindowSize::Large);
    assert_eq!(rail(&mut ui), RailMode::Expanded, "Large's own default");
    ui.press("b");
    assert_eq!(rail(&mut ui), RailMode::Collapsed);

    ui.resize_to(WindowSize::Medium);
    assert_eq!(rail(&mut ui), RailMode::Collapsed, "Medium's own default");
    ui.resize_to(WindowSize::Large);
    assert_eq!(
        rail(&mut ui),
        RailMode::Expanded,
        "the override made at Large dropped when the window left Large"
    );
}

#[gpui::test]
fn start_with_the_rail_hidden_applies_at_large_and_x_large(app: &mut TestAppContext) {
    let mut config = lib_config::Config::default();
    config.display.start_sidebar_minimised = true;
    let mut ui = Harness::with_configuration(app, &config, &[]);

    for window_size in [WindowSize::XLarge, WindowSize::Large, WindowSize::Medium] {
        ui.resize_to(window_size);
        assert_eq!(rail(&mut ui), RailMode::Collapsed, "at {window_size:?}");
    }

    ui.resize_to(WindowSize::Large);
    ui.press("b");
    assert_eq!(rail(&mut ui), RailMode::Expanded, "b still overrides it");
}

#[gpui::test]
fn the_palette_help_and_insert_modes_enter_and_leave_with_escape(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("tab");

    for (keys, expected) in [
        (":", InputMode::Command),
        ("?", InputMode::Dialog),
        ("a", InputMode::Insert),
    ] {
        ui.press(keys);
        assert_eq!(mode(&mut ui), expected, "{keys}");
        ui.press("escape");
        assert_eq!(mode(&mut ui), InputMode::Normal, "escape after {keys}");
        assert_eq!(
            focus(&mut ui),
            FocusZone::PrimaryRail,
            "focus restored after {keys}"
        );
    }
}

#[gpui::test]
fn help_swallows_keys_and_a_second_question_mark_closes_it(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("?");
    ui.press("g t b");
    assert_eq!(
        ui.noun(),
        Noun::Dashboard,
        "nothing behind the overlay reacts"
    );
    assert_eq!(mode(&mut ui), InputMode::Dialog);

    ui.press("?");
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn esc_closes_the_undo_list_and_does_nothing_else(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g t");
    ui.click("topbar-undo-menu");

    ui.press("escape");

    assert!(!ui.read(|s| s.undo_menu_open()));
    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(mode(&mut ui), InputMode::Normal);
}

#[gpui::test]
fn u_and_ctrl_r_move_entries_across_now_in_the_undo_list(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g s l");
    ui.press("l j l");
    let labels = |ui: &mut Harness<'_>| {
        let history = ui.read(|s| s.history());
        let labels = |rows: Vec<lib_shell::HistoryRow>| -> Vec<String> {
            rows.into_iter().map(|row| row.label).collect()
        };
        (labels(history.undo), labels(history.redo))
    };
    let (undo, redo) = labels(&mut ui);
    assert_eq!(
        undo,
        [
            "Start view changed to Last view",
            "On start changed to Start with no Ledger open"
        ]
    );
    assert!(redo.is_empty());

    ui.press("u");
    ui.click("topbar-undo-menu");

    assert!(ui.is_drawn("topbar-history-redo-1"));
    assert!(ui.is_drawn("topbar-history-undo-1"));
    assert!(!ui.is_drawn("topbar-history-undo-2"));
    assert_eq!(
        labels(&mut ui),
        (
            vec!["On start changed to Start with no Ledger open".to_string()],
            vec!["Start view changed to Last view".to_string()]
        )
    );

    ui.press("escape");
    assert!(!ui.read(|s| s.undo_menu_open()));
    ui.press("u");
    assert!(!ui.read(|s| s.history()).can_undo);

    ui.click("topbar-undo-menu");
    assert!(ui.is_drawn("topbar-history-empty"));
    assert!(ui.is_drawn("topbar-history-redo-2"), "both above NOW");
    ui.press("escape");
    ui.press("ctrl-r ctrl-r");
    assert_eq!(labels(&mut ui).0, undo);
}

// Undo and Redo (#1243): kept globals, which with nothing recorded yet say so.

fn status(ui: &mut Harness<'_>) -> Option<String> {
    ui.read(|shell| shell.status_message())
}

#[gpui::test]
fn u_and_ctrl_r_say_there_is_nothing_to_undo_or_redo_on_every_view(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for (chord, noun) in jumps() {
        ui.press(chord);
        ui.press("u");
        assert_eq!(
            status(&mut ui).as_deref(),
            Some("Nothing to undo"),
            "{noun:?}"
        );
        ui.press("ctrl-r");
        assert_eq!(
            status(&mut ui).as_deref(),
            Some("Nothing to redo"),
            "{noun:?}"
        );
        assert_eq!(ui.noun(), noun, "Undo and Redo never navigate");
        assert_eq!(mode(&mut ui), InputMode::Normal);
    }
}

#[gpui::test]
fn a_dialogs_text_field_types_u_and_takes_ctrl_r_before_the_shell(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    to_units(&mut ui);
    ui.press("n");

    ui.press("u");
    ui.press("ctrl-r");

    assert_eq!(
        ui.dialog_value("code").as_deref(),
        Some("U"),
        "typed, not Undo"
    );
    assert_eq!(status(&mut ui), None);
    assert_eq!(mode(&mut ui), InputMode::Dialog);
}

#[gpui::test]
fn the_palette_types_u_and_keeps_ctrl_r_for_its_history(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press(": u");
    assert_eq!(
        ui.read(|shell| shell.palette_snapshot().map(|palette| palette.input))
            .as_deref(),
        Some("u")
    );
    ui.press("ctrl-r");

    assert_eq!(status(&mut ui), None, "not Redo");
    assert_eq!(mode(&mut ui), InputMode::Command);
}

#[gpui::test]
fn the_palette_lists_no_undo_or_redo_which_stay_keys(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(":");

    let palette = ui
        .read(|shell| shell.palette_snapshot())
        .expect("the palette is open");
    assert!(!palette.matches.contains(&"undo"));
    assert!(!palette.matches.contains(&"redo"));

    ui.press("escape u");
    assert_eq!(status(&mut ui).as_deref(), Some("Nothing to undo"));
}

// The key route: each step wins a key a later step also binds.

/// Takes `ui` to the Settings Units page, a module's View, with keyboard focus on it.
fn to_units(ui: &mut Harness<'_>) {
    ui.press("g s j j j j j j j l");
    assert_eq!(ui.settings_frame().page, "Units");
    assert!(ui.settings_frame().page_focused);
}

#[gpui::test]
fn an_open_dialog_takes_a_key_the_shell_keeps(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    to_units(&mut ui);
    ui.press("n");
    let before = rail(&mut ui);

    ui.press("b");

    assert_eq!(
        ui.dialog_value("code").as_deref(),
        Some("B"),
        "typed, not the rail toggle"
    );
    assert_eq!(rail(&mut ui), before);
}

#[gpui::test]
fn the_palette_takes_a_key_the_shell_keeps(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let before = rail(&mut ui);

    ui.press(": b");

    let input = ui.read(|shell| shell.palette_snapshot().map(|palette| palette.input));
    assert_eq!(input.as_deref(), Some("b"));
    assert_eq!(rail(&mut ui), before);
}

#[gpui::test]
fn a_key_the_shell_keeps_wins_over_a_module_binding_on_it(app: &mut TestAppContext) {
    let mut ui = Harness::with_keybindings(app, KeyBindingConfig::overriding("new", "b"));
    to_units(&mut ui);
    let before = rail(&mut ui);

    ui.press("b");

    assert_eq!(ui.dialog(), None, "the rail toggle, not New unit");
    assert_ne!(rail(&mut ui), before);
}

#[gpui::test]
fn a_module_binding_wins_over_its_hosts_own_key(app: &mut TestAppContext) {
    let mut ui = Harness::with_keybindings(app, KeyBindingConfig::overriding("new", "h"));
    to_units(&mut ui);

    ui.press("h");

    assert_eq!(ui.dialog(), Some("AddUnit"));
    ui.press("escape");
    assert!(
        ui.settings_frame().page_focused,
        "Settings' own `h` didn't step back to the index"
    );
}

#[gpui::test]
fn a_views_own_key_wins_over_the_shells_fallback(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g f");

    ui.press("a");
    assert_ne!(
        mode(&mut ui),
        InputMode::Insert,
        "Documents' `a`, not Insert"
    );

    ui.press("escape g b tab");
    assert_eq!(
        focus(&mut ui),
        FocusZone::View,
        "Budgets' `tab` switches its tab"
    );
}

#[gpui::test]
fn the_shell_falls_back_on_a_key_no_view_takes(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    ui.press("a");
    assert_eq!(mode(&mut ui), InputMode::Insert);

    ui.press("escape g t tab");
    assert_eq!(focus(&mut ui), FocusZone::PrimaryRail);
    ui.press("end");
    assert_eq!(
        ui.read(|shell| shell.nav().primary_highlight()),
        Noun::Settings,
        "`end` moves the rail as it moves a list"
    );
}

#[gpui::test]
fn an_override_moves_a_global_key_and_frees_its_default(app: &mut TestAppContext) {
    let mut config = KeyBindingConfig::overriding("sidebar_toggle", "ctrl+b");
    config
        .bindings
        .insert("jump_settings".to_string(), "g z".to_string());
    let mut ui = Harness::with_keybindings(app, config);
    let before = rail(&mut ui);

    ui.press("b");
    assert_eq!(rail(&mut ui), before, "`b` is no longer bound");
    ui.press("ctrl-b");
    assert_ne!(rail(&mut ui), before);

    ui.press("g z");
    assert_eq!(ui.noun(), Noun::Settings);
}

#[gpui::test]
fn the_old_toggle_rail_name_rebinds_nothing(app: &mut TestAppContext) {
    let mut ui =
        Harness::with_keybindings(app, KeyBindingConfig::overriding("toggle_rail", "ctrl+b"));
    let before = rail(&mut ui);

    ui.press("ctrl-b");
    assert_eq!(rail(&mut ui), before, "`toggle_rail` binds no key");
    ui.press("b");
    assert_ne!(rail(&mut ui), before, "`b` still toggles the sidebar");
}

#[gpui::test]
fn a_status_message_answers_its_key_and_clears_on_the_next(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let status = |ui: &mut Harness<'_>| ui.read(|shell| shell.status_message());

    ui.press("g x");
    let message = status(&mut ui).expect("`g x` says it is no jump");
    assert!(message.contains("g x"), "{message}");

    ui.press("j");
    assert_eq!(status(&mut ui), None, "the next key clears it");
}

#[gpui::test]
fn the_shell_hints_name_a_rebound_key(app: &mut TestAppContext) {
    let mut ui = Harness::with_keybindings(
        app,
        KeyBindingConfig::overriding("sidebar_toggle", "ctrl+b"),
    );

    let keys: Vec<String> = ui
        .read(|shell| shell.shell_hints_snapshot())
        .into_iter()
        .map(|(key, _)| key)
        .collect();

    assert_eq!(keys, [":", "?", "ctrl+b"]);
}

/// The rail's badge counts, which a Ledger being open gives.
fn badges(ui: &mut Harness<'_>) -> RailCounts {
    ui.read(|shell| shell.rail_counts())
        .expect("a Ledger is open, so the rail has counts")
}

#[gpui::test]
fn the_rail_counts_the_sample_ledger_and_holds_none_once_it_closes(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let counts = badges(&mut ui);
    assert!(
        counts.bills_attention > 0,
        "the sample has Bills needing attention"
    );
    assert!(
        counts.budgets_over > 0,
        "the sample's default Budget is over somewhere"
    );
    assert!(
        counts.documents_inbox > 0,
        "the sample has Documents in the Inbox"
    );

    ui.press(": c l o s e enter");

    assert!(!ui.read(|shell| shell.ledger_open()));
    assert_eq!(ui.read(|shell| shell.rail_counts()), None);
}

#[gpui::test]
fn paying_a_bill_needing_attention_drops_the_bills_badge(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let before = badges(&mut ui);
    ui.press("g w");
    // The Bills page lists the entries needing attention first.
    assert_ne!(ui.bills().rows[0].status, "Paid");

    ui.press("p right enter");

    assert_eq!(ui.bills().dialog, None, "the payment saved");
    assert_eq!(
        badges(&mut ui),
        RailCounts {
            bills_attention: before.bills_attention - 1,
            ..before
        }
    );
}

#[gpui::test]
fn a_new_default_budget_moves_the_budgets_badge(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let before = badges(&mut ui);
    assert_eq!(before.budgets_over, 4, "Personal spending is over in four");
    ui.press("g b");
    ui.press(": b u d g e t s space m a n a g e enter");
    assert_eq!(ui.budgets().dialog.as_deref(), Some("Manage"));

    // Joint household becomes the default, so the badge counts its over-budget Categories.
    ui.press("j *");

    assert_eq!(
        ui.budgets().manage_rows.unwrap_or_default()[1],
        ("Joint household".to_string(), true, false)
    );
    assert_eq!(
        badges(&mut ui),
        RailCounts {
            budgets_over: 2,
            ..before
        },
        "Joint household is over in two Categories this month"
    );
}

#[gpui::test]
fn filing_a_document_drops_the_documents_badge(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let before = badges(&mut ui);
    ui.press("g f i");
    // A receipt with a strong match, so the picker's preselected record files it.
    for _ in 0..200 {
        if ui.documents().selected_file.as_deref() == Some("IMG_4471.jpg") {
            break;
        }
        ui.press("j");
    }
    assert_eq!(
        ui.documents().selected_file.as_deref(),
        Some("IMG_4471.jpg")
    );

    ui.press("l enter");

    assert_eq!(ui.documents().dialog, None, "the Document filed");
    assert_eq!(
        badges(&mut ui),
        RailCounts {
            documents_inbox: before.documents_inbox - 1,
            ..before
        }
    );
}

#[gpui::test]
fn moving_a_cursor_or_scrolling_recounts_no_badge(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    // A first input past the Ledger opening, so any read it asks for has been made.
    ui.press("g h");
    let reads = ui.stores(|stores| stores.documents.borrow().inbox_reads());

    ui.press("j j k");
    ui.press("g w");
    ui.press("j j k");
    ui.press("g f");
    ui.press("j j k");
    ui.press("g h");
    ui.press("j j ctrl+d");

    assert_eq!(
        ui.stores(|stores| stores.documents.borrow().inbox_reads()),
        reads,
        "a cursor move or a scroll writes nothing, so no badge is counted again"
    );
}
