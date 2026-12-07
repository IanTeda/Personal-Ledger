//! The command palette driven by keys alone: opening and closing, filtering, selection, tab
//! completion, `^r` history and running commands. Assertions read `PaletteSnapshot` and `NavState`
//! back from `Root`, never pixels.

#![expect(
    clippy::expect_used,
    reason = "test code: a missing palette or result should fail the test loudly"
)]

use super::common;
use bin_desktop::shell::router::{
    SettingsAccountsSnapshot, SettingsTagsSnapshot, UnitPricesSnapshot,
};
use lib_core::configuration::KeyBindingConfig;
use lib_shell::Unavailable;

use bin_desktop::navigation::nav::{InputMode, Noun};
use bin_desktop::shell::router::PaletteSnapshot;
use common::{Harness, empty_tags, new_ledger};
use gpui::TestAppContext;

fn palette(ui: &mut Harness<'_>) -> Option<PaletteSnapshot> {
    ui.read(|shell| shell.palette_snapshot())
}

fn open_palette(ui: &mut Harness<'_>) -> PaletteSnapshot {
    ui.press(":");
    palette(ui).expect("`:` opens the palette")
}

#[gpui::test]
fn colon_opens_an_empty_palette_and_escape_closes_it(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert_eq!(palette(&mut ui), None);

    let open = open_palette(&mut ui);
    assert_eq!(open.input, "");
    assert!(open.matches.len() > 1, "every command is listed at rest");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Command);

    ui.press("escape");
    assert_eq!(palette(&mut ui), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

/// How many Commands `docs/commands.md` lists: its table rows with a Command, not a key alone.
fn reference_command_total() -> usize {
    lib_commands::reference::reference().commands.len()
}

/// The Commands the palette lists at rest, every row whether in view or not.
fn listed_at_rest(ui: &mut Harness<'_>) -> usize {
    let open = open_palette(ui);
    assert_eq!(open.input, "");
    open.matches.len()
}

#[gpui::test]
fn at_rest_with_no_ledger_open_the_palette_lists_every_command_of_the_reference(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    assert_eq!(listed_at_rest(&mut ui), reference_command_total());
}

#[gpui::test]
fn at_rest_with_a_ledger_open_the_palette_lists_every_command_of_the_reference(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    assert_eq!(listed_at_rest(&mut ui), reference_command_total());
}

#[gpui::test]
fn typing_filters_and_ranks_prefix_matches_first(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let all = open_palette(&mut ui).matches.len();

    ui.press("b u d");

    let filtered = palette(&mut ui).expect("still open");
    assert_eq!(filtered.input, "bud");
    assert!(filtered.matches.len() < all);
    assert!(filtered.matches.iter().all(|name| !name.is_empty()));
    assert_eq!(filtered.matches.first(), Some(&"budgets"));
    assert_eq!(filtered.selected, Some("budgets"));
}

#[gpui::test]
fn backspace_widens_the_filter_again(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b u d");
    let narrow = palette(&mut ui).expect("open").matches.len();

    ui.press("backspace backspace");

    let wider = palette(&mut ui).expect("open");
    assert_eq!(wider.input, "b");
    assert!(wider.matches.len() >= narrow);
}

#[gpui::test]
fn a_query_that_matches_nothing_selects_nothing(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("z z z q");

    let none = palette(&mut ui).expect("open");
    assert!(none.matches.is_empty());
    assert_eq!(none.selected, None);
}

#[gpui::test]
fn enter_with_no_match_just_closes_the_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("z z z q");

    ui.press("enter");

    assert_eq!(palette(&mut ui), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    assert_eq!(ui.noun(), Noun::Dashboard);
}

#[gpui::test]
fn up_and_down_move_the_selection_and_clamp_at_the_ends(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b u d");
    let names = palette(&mut ui).expect("open").matches;
    assert!(names.len() >= 2, "budgets and its verbs");

    ui.press("down");
    assert_eq!(palette(&mut ui).expect("open").selected, Some(names[1]));
    ui.press("up");
    assert_eq!(palette(&mut ui).expect("open").selected, Some(names[0]));
    ui.press("up");
    assert_eq!(
        palette(&mut ui).expect("open").selected,
        Some(names[0]),
        "clamps at the first result"
    );

    for _ in 0..names.len() + 2 {
        ui.press("down");
    }
    assert_eq!(
        palette(&mut ui).expect("open").selected,
        names.last().copied(),
        "clamps at the last result"
    );
}

#[gpui::test]
fn tab_completes_the_input_to_the_selected_command(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b u d down");
    let selected = palette(&mut ui).expect("open").selected.expect("a result");

    ui.press("tab");

    // A Command that takes Arguments completes with a trailing space to type them after.
    assert_eq!(palette(&mut ui).expect("open").input.trim_end(), selected);
}

#[gpui::test]
fn enter_runs_the_selected_navigation_command_and_closes(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("t r a n s a c t i o n s enter");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(palette(&mut ui), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn a_palette_command_lands_where_the_g_jump_does(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g b");
    let via_jump = ui.noun();
    ui.press("g d");

    open_palette(&mut ui);
    ui.press("b u d g e t s enter");

    assert_eq!(ui.noun(), via_jump);
}

#[gpui::test]
fn the_palette_swallows_g_jumps_and_other_normal_keys(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("g l");

    assert_eq!(ui.noun(), Noun::Dashboard);
    assert_eq!(palette(&mut ui).expect("open").input, "gl");
}

#[gpui::test]
fn control_r_recalls_previously_run_commands_newest_first(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b i l l s enter");
    open_palette(&mut ui);
    ui.press("b u d g e t s enter");
    assert_eq!(
        ui.read(|s| s.command_history().to_vec()),
        vec!["budgets".to_string(), "bills".to_string()]
    );

    open_palette(&mut ui);
    ui.press("ctrl-r");
    assert_eq!(palette(&mut ui).expect("open").input, "budgets");
    ui.press("ctrl-r");
    assert_eq!(palette(&mut ui).expect("open").input, "bills");
    ui.press("ctrl-r");
    assert_eq!(
        palette(&mut ui).expect("open").input,
        "bills",
        "clamps at the oldest entry"
    );
}

#[gpui::test]
fn control_r_with_no_history_does_nothing(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("ctrl-r");

    assert_eq!(palette(&mut ui).expect("open").input, "");
}

#[gpui::test]
fn running_the_same_command_twice_keeps_one_history_entry(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    for _ in 0..2 {
        open_palette(&mut ui);
        ui.press("b i l l s enter");
    }

    assert_eq!(
        ui.read(|s| s.command_history().to_vec()),
        vec!["bills".to_string()]
    );
}

/// Types `text` into whatever has the keys, a space as `space`.
fn type_text(ui: &mut Harness<'_>, text: &str) {
    for ch in text.chars() {
        ui.press(&if ch == ' ' {
            "space".to_string()
        } else {
            ch.to_string()
        });
    }
}

/// Runs `command` from a freshly opened palette.
fn run(ui: &mut Harness<'_>, command: &str) {
    open_palette(ui);
    type_text(ui, command);
    assert_eq!(
        palette(ui).expect("open").selected,
        Some(command),
        "{command} is the top match"
    );
    ui.press("enter");
}

/// The key column `name`'s row draws while the palette is open at rest.
fn key_of(ui: &mut Harness<'_>, name: &str) -> String {
    let open = open_palette(ui);
    let row = open
        .matches
        .iter()
        .position(|matched| *matched == name)
        .expect("the command is listed");
    ui.press("escape");
    open.keys[row].clone()
}

#[gpui::test]
fn a_rebound_key_shows_in_the_palette(app: &mut TestAppContext) {
    let mut ui =
        Harness::with_keybindings(app, KeyBindingConfig::overriding("jump_dashboard", "g h"));

    assert_eq!(key_of(&mut ui, "dashboard"), "g h");
    assert_eq!(key_of(&mut ui, "units set-base"), "B");
}

#[gpui::test]
fn an_unbound_command_shows_a_dash(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    assert_eq!(key_of(&mut ui, "toasts"), "\u{2014}");
}

#[gpui::test]
fn the_global_keymaps_commands_are_listed(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let open = open_palette(&mut ui);

    for name in [
        "open",
        "new",
        "close",
        "exit",
        "help",
        "sidebar toggle",
        "toasts",
        "toasts toggle",
        "toasts test",
        "dashboard",
        "cash",
        "credit-cards",
        "investments",
        "loans",
        "notifications",
    ] {
        assert!(open.matches.contains(&name), "{name}");
    }
    for hidden in ["back", "insert", "open_command_popup"] {
        assert!(!open.matches.contains(&hidden), "{hidden}");
    }
}

#[gpui::test]
fn help_runs_from_the_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "help");

    assert!(ui.read(|s| s.help_open()));
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Dialog);
}

#[gpui::test]
fn a_dropped_command_is_no_match(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    for dropped in [
        "search",
        "data",
        "messages",
        "dismiss",
        "focus-next",
        "undo",
        "toggle-rail",
    ] {
        open_palette(&mut ui);
        type_text(&mut ui, dropped);
        let typed = palette(&mut ui).expect("open");
        assert!(!typed.matches.contains(&dropped), "{dropped} is no Command");
        assert_ne!(typed.selected, Some(dropped));
        ui.press("escape");
    }
}

#[gpui::test]
fn sidebar_toggle_runs_from_the_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let before = ui.rail();

    run(&mut ui, "sidebar toggle");

    assert_ne!(ui.rail(), before);
}

#[gpui::test]
fn units_set_base_runs_on_the_units_page_from_another_view_in_one_input(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert_eq!(ui.noun(), Noun::Dashboard);
    open_palette(&mut ui);
    type_text(&mut ui, "units set-base");
    let commits = ui.commits();

    ui.press("enter");

    assert_eq!(ui.noun(), Noun::Settings);
    assert_eq!(ui.dialog(), Some("SetBaseUnit"));
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Dialog);
    assert_eq!(
        ui.commits() - commits,
        1,
        "the event is sent once, as `B` sends it"
    );
}

#[gpui::test]
fn payees_delete_runs_on_the_payees_page(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "payees delete");

    assert_eq!(ui.dialog(), Some("DeletePayee"));
}

#[gpui::test]
fn bills_pay_runs_on_the_row_the_bills_page_last_had_selected(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g w");
    let row = ui
        .bills()
        .rows
        .iter()
        .position(|row| row.plan == "Telstra Internet")
        .expect("Telstra Internet is due this month");
    for _ in 0..row {
        ui.press("j");
    }
    ui.press("g d");

    run(&mut ui, "bills pay");

    assert_eq!(ui.noun(), Noun::Bills);
    assert_eq!(ui.bills().dialog.as_deref(), Some("Pay"));
}

#[gpui::test]
fn tags_merge_runs_the_tags_merge_binding(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "tags merge");

    assert_eq!(ui.dialog(), Some("MergeTags"));
}

#[gpui::test]
fn tags_merge_with_no_tag_says_it_is_not_available_and_opens_no_dialog(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, empty_tags);

    run(&mut ui, "tags merge");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.read(|s| s.status_message()).as_deref(),
        Some(":tags merge \u{2014} not available here right now")
    );
}

#[gpui::test]
fn a_categories_command_the_page_does_not_take_says_so(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    // Nothing is selected until the page is moved in, so there is no Category to add under.
    run(&mut ui, "categories new-child");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.read(|s| s.status_message()).as_deref(),
        Some(":categories new-child \u{2014} not available here right now")
    );
}

#[gpui::test]
fn an_accepted_module_command_sets_no_status(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "tags merge");

    assert_eq!(ui.read(|s| s.status_message()), None);
}

#[gpui::test]
fn toasts_opens_the_toast_history(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "toasts");

    assert!(ui.toasts().history_open);
}

#[gpui::test]
fn toasts_toggle_turns_the_toasts_off_and_on_again(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert!(ui.toasts().on);

    run(&mut ui, "toasts toggle");
    assert!(!ui.toasts().on, "off");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);

    run(&mut ui, "toasts toggle");
    assert!(ui.toasts().on, "on again");
}

#[gpui::test]
fn dashboard_runs_from_the_palette_as_g_d_does(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g w");

    run(&mut ui, "dashboard");

    assert_eq!(ui.noun(), Noun::Dashboard);
}

#[gpui::test]
fn a_bills_command_of_the_other_tab_shows_that_tab_first(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g w");
    assert_eq!(ui.bills().tab, "Schedule");

    run(&mut ui, "bills edit");

    assert_eq!(ui.bills().tab, "Planner");
    assert_eq!(ui.bills().dialog.as_deref(), Some("Edit"));
}

#[gpui::test]
fn a_units_command_closes_an_open_prices_view_first(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g s j j j j j j l j enter");
    assert!(
        ui.settings::<Option<UnitPricesSnapshot>>().is_some(),
        "enter opens the prices view"
    );

    run(&mut ui, "units set-base");

    assert!(ui.settings::<Option<UnitPricesSnapshot>>().is_none());
    assert_eq!(ui.dialog(), Some("SetBaseUnit"));
}

/// The bare `units` and `institutions` are dropped for `:settings <page>`, so neither is a row and
/// the `:<domain> settings` alias reaches the page rather than a module's Dialog.
#[gpui::test]
fn the_dropped_units_and_institutions_nouns_are_aliases_of_their_settings_pages(
    app: &mut TestAppContext,
) {
    for (noun, page) in [("units", "Units"), ("institutions", "Institutions")] {
        let mut ui = Harness::new(app);
        let at_rest = open_palette(&mut ui);
        assert!(!at_rest.matches.contains(&noun), "{noun} is listed");
        type_text(&mut ui, &format!("{noun} settings"));
        ui.press("enter");

        let frame = ui.settings_frame();
        assert_eq!(frame.page, page, ":{noun} settings opens its page");
        assert!(frame.page_focused, ":{noun} settings leaves focus in it");
        assert_eq!(ui.dialog(), None, ":{noun} settings opens no Dialog");
    }
}

#[gpui::test]
fn a_rebound_back_closes_the_palette_and_esc_no_longer_does(app: &mut TestAppContext) {
    let mut ui = Harness::with_keybindings(app, KeyBindingConfig::overriding("back", "ctrl+g"));
    open_palette(&mut ui);
    ui.press("b u d");

    ui.press("escape");
    assert_eq!(
        palette(&mut ui).expect("esc no longer closes it").input,
        "bud"
    );

    ui.press("ctrl-g");
    assert_eq!(palette(&mut ui), None);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn rebound_dialog_keys_move_complete_and_run_in_the_palette(app: &mut TestAppContext) {
    let mut config = KeyBindingConfig::overriding("select_next", "ctrl+j");
    for (command, chord) in [("next_field", "ctrl+t"), ("select", "ctrl+y")] {
        config
            .bindings
            .insert(command.to_string(), chord.to_string());
    }
    let mut ui = Harness::with_keybindings(app, config);
    open_palette(&mut ui);
    ui.press("b u d");
    let names = palette(&mut ui).expect("open").matches;

    ui.press("ctrl-j");
    assert_eq!(palette(&mut ui).expect("open").selected, Some(names[1]));
    ui.press("ctrl-t");
    assert_eq!(palette(&mut ui).expect("open").input.trim_end(), names[1]);

    ui.press("escape");
    open_palette(&mut ui);
    ui.press("b i l l s ctrl-y");
    assert_eq!(ui.noun(), Noun::Bills);
    assert_eq!(palette(&mut ui), None);
}

#[gpui::test]
fn a_rebound_history_back_recalls_and_control_r_no_longer_does(app: &mut TestAppContext) {
    let mut ui =
        Harness::with_keybindings(app, KeyBindingConfig::overriding("history_back", "ctrl+b"));
    open_palette(&mut ui);
    ui.press("b i l l s enter");
    open_palette(&mut ui);

    ui.press("ctrl-r");
    assert_eq!(palette(&mut ui).expect("open").input, "");

    ui.press("ctrl-b");
    assert_eq!(palette(&mut ui).expect("open").input, "bills");
}

/// A palette Command that writes runs on its page through the root Router, inside the `enter`'s
/// one input: the copied Budget lands in that one commit.
#[gpui::test]
fn budgets_duplicate_writes_on_the_budgets_page_in_one_input(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "budgets duplicate");
    let before = ui.budgets().budget;
    let commits = ui.commits();

    ui.press("enter");

    assert_eq!(ui.noun(), Noun::Budgets);
    assert!(ui.dialog().is_some(), "the copy opens to be renamed");
    assert_ne!(
        ui.budgets().budget,
        before,
        "the copy is written and on show"
    );
    assert_eq!(ui.commits() - commits, 1, "the write commits once");
}

/// A Ledger arranged with no Tag before the Shell is built says `:tags merge` is not available,
/// as one emptied after would (#1117).
#[gpui::test]
fn tags_merge_on_a_ledger_arranged_with_no_tag_opens_no_dialog(app: &mut TestAppContext) {
    let mut ui = Harness::arrange(app, |fakes| fakes.tags.tags.tags.clear());

    run(&mut ui, "tags merge");

    assert_eq!(ui.dialog(), None);
    assert_eq!(
        ui.read(|s| s.status_message()).as_deref(),
        Some(":tags merge \u{2014} not available here right now")
    );
}

#[gpui::test]
fn a_page_key_rebound_while_the_app_runs_shows_in_the_palette(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert_eq!(key_of(&mut ui, "units set-base"), "B");

    ui.rebind(&KeyBindingConfig::overriding(
        lib_units::keymap::SET_BASE,
        "ctrl+b",
    ));

    assert_eq!(key_of(&mut ui, "units set-base"), "ctrl+b");
    assert_eq!(
        key_of(&mut ui, "bills pay"),
        "p",
        "the other pages keep theirs"
    );
}

#[gpui::test]
fn the_dashboard_needs_no_ledger_for_its_command_or_its_key(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    ui.press("g s");
    let open = open_palette(&mut ui);
    assert_eq!(unavailable_of(&open, "dashboard"), Some(None));
    ui.press("escape");

    ui.press("g d");

    assert_eq!(ui.noun(), Noun::Dashboard);
}

#[gpui::test]
fn module_commands_stay_listed_unavailable_once_the_ledger_closes(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let open = open_palette(&mut ui);
    assert_eq!(unavailable_of(&open, "units set-base"), Some(None));
    ui.press("escape");

    run(&mut ui, "close");

    let closed = open_palette(&mut ui);
    for module in [
        "units set-base",
        "bills pay",
        "budgets switch",
        "tags merge",
    ] {
        assert_eq!(
            unavailable_of(&closed, module),
            Some(Some(Unavailable::NoOpenLedger)),
            "{module}"
        );
    }
    assert!(
        closed.matches.contains(&"settings units"),
        "the Settings commands stay"
    );
}

#[gpui::test]
fn module_commands_are_listed_unavailable_with_no_ledger_from_start_up(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let open = open_palette(&mut ui);

    assert_eq!(
        unavailable_of(&open, "units set-base"),
        Some(Some(Unavailable::NoOpenLedger))
    );
    assert_eq!(unavailable_of(&open, "settings general"), Some(None));
}

#[gpui::test]
fn exit_is_listed_and_closes_the_palette_with_no_ledger_without_a_refusal(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    open_palette(&mut ui);
    type_text(&mut ui, "exit");
    assert!(
        palette(&mut ui).expect("open").matches.contains(&"exit"),
        "exit is listed"
    );

    ui.press("enter");

    assert_eq!(palette(&mut ui), None);
    assert!(!ui.refused_without_ledger());
}

#[gpui::test]
fn open_replacing_the_open_ledger_keeps_the_palette_on_the_new_ledger(app: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a temporary directory");
    let other = folder.path().join("other.pldb");
    new_ledger(&other);
    let mut ui = Harness::new(app);
    ui.browse_from(folder.path());

    ui.press(": o p e n enter");
    ui.click("explorer-row-0");
    ui.double_click("explorer-row-0");

    assert_eq!(ui.ledger_path(), Some(other));
    let open = open_palette(&mut ui);
    assert_eq!(unavailable_of(&open, "units set-base"), Some(None));
}

#[gpui::test]
fn close_makes_the_ledger_commands_unavailable_and_a_cursor_move_does_not(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    ui.press("g w");

    let open = open_palette(&mut ui);
    assert_eq!(unavailable_of(&open, "units set-base"), Some(None));
    ui.press("escape");
    ui.press("j");

    run(&mut ui, "close");

    assert!(!ui.read(|shell| shell.ledger_open()));
    let closed = open_palette(&mut ui);
    assert_eq!(
        unavailable_of(&closed, "units set-base"),
        Some(Some(Unavailable::NoOpenLedger))
    );
}

#[gpui::test]
fn units_fetch_all_is_listed_unbound_and_fetches_every_fetching_source(app: &mut TestAppContext) {
    let (transport, responses) = lib_units::fake::FakeTransport::channel();
    let mut ui = Harness::fetching(app, (transport.clone(), responses), |_| {});
    assert_eq!(key_of(&mut ui, "units fetch-all"), "\u{2014}");

    run(&mut ui, "units fetch-all");

    assert!(
        transport
            .urls()
            .iter()
            .any(|url| url.contains("api.coingecko.com")),
        "the sample's BTC on CoinGecko is fetched whatever its age: {:?}",
        transport.urls()
    );
}

#[gpui::test]
fn a_pasted_command_is_drawn_and_runs_on_enter_as_a_typed_one_does(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        " transactions\n".to_string(),
    ));

    ui.press("ctrl-v");
    let pasted = palette(&mut ui).expect("open");
    assert_eq!(
        pasted.input, "transactions",
        "cleaned as a single-line paste"
    );
    assert_eq!(pasted.selected, Some("transactions"), "on the first match");
    assert!(ui.is_drawn("palette-input-text"), "the input's text drawn");

    ui.press("enter");
    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(palette(&mut ui), None);
}

#[gpui::test]
fn left_and_right_move_the_palettes_caret_and_leave_the_selected_command(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b u d down");
    let stepped = palette(&mut ui).expect("open").selected;

    ui.press("left left");
    let moved = palette(&mut ui).expect("open");
    assert_eq!(moved.input_caret, 1);
    assert_eq!(moved.selected, stepped, "a caret move keeps the selection");
    ui.press("right");
    assert_eq!(palette(&mut ui).expect("open").input_caret, 2);

    ui.press("tab");
    let completed = palette(&mut ui).expect("open");
    assert_eq!(
        completed.input_caret,
        completed.input.len(),
        "Tab: at the end"
    );
    assert_eq!(completed.input_selection, None);
}

/// A window narrow enough that the palette's longest signature, `budgets budget-category
/// [category] [amount]`, is wider than half its row.
fn narrow(ui: &mut Harness<'_>) {
    ui.resize(gpui::size(gpui::px(420.0), gpui::px(900.0)));
}

/// The hints beside a status: those still meaningful while the status line shows something else.
const STATUS_HINTS: &str = "tab complete \u{b7} enter run \u{b7} esc close";

#[gpui::test]
fn a_command_taking_an_argument_draws_its_placeholder_after_its_name(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    let at_rest = palette(&mut ui).expect("open");
    let signature = |name: &str| {
        at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .map(|row| at_rest.signatures[row].clone())
    };
    assert_eq!(signature("open").as_deref(), Some("open"));
    assert_eq!(signature("new").as_deref(), Some("new"));
    assert_eq!(
        signature("accounts new").as_deref(),
        Some("accounts new [name]")
    );
    assert_eq!(
        signature("accounts delete").as_deref(),
        Some("accounts delete [account]")
    );
    assert_eq!(signature("close").as_deref(), Some("close"), "no Argument");
    type_text(&mut ui, "accounts delete");
    let drawn = ui.palette_drawn().expect("open");
    assert!(
        drawn
            .signatures
            .contains(&":accounts delete [account]".to_string()),
        "drawn whole in a wide window: {:?}",
        drawn.signatures
    );
}

#[gpui::test]
fn a_selected_cut_signature_is_given_whole_in_the_status_line(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    narrow(&mut ui);
    open_palette(&mut ui);

    ui.press("b u d g e t s space b u d g");

    let snapshot = palette(&mut ui).expect("open");
    assert_eq!(snapshot.selected, Some("budgets budget-category"));
    let drawn = ui.palette_drawn().expect("open");
    let cut = &drawn.signatures[0];
    assert!(cut.ends_with('\u{2026}'), "cut with an ellipsis: {cut}");
    assert!(cut.len() < "budgets budget-category [category] [amount]".len());
    assert_eq!(
        drawn.status.as_deref(),
        Some("budgets budget-category [category] [amount]")
    );
    assert_eq!(drawn.hints, STATUS_HINTS);
}

#[gpui::test]
fn an_uncut_selected_row_leaves_the_keys_in_the_status_line(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("a c c o u n t s space d e l");

    assert_eq!(
        palette(&mut ui).expect("open").selected,
        Some("accounts delete")
    );
    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(drawn.signatures[0], ":accounts delete [account]");
    assert_eq!(drawn.status, None);
    assert!(
        drawn.hints.contains("history"),
        "every key: {}",
        drawn.hints
    );
}

#[gpui::test]
fn the_status_line_previews_the_argument_then_shows_it_as_typed(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    ui.press("a c c o u n t s space n e w");
    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(drawn.status.as_deref(), Some("[name] Everyday Spending"));
    assert_eq!(drawn.hints, STATUS_HINTS);

    ui.press("space S a v i n g s");
    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(drawn.status.as_deref(), Some("[name] Savings"));
}

#[gpui::test]
fn the_resolved_argument_outranks_a_cut_signature(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    narrow(&mut ui);
    open_palette(&mut ui);

    ui.press("b u d g e t s space b u d g e t - c a t e g o r y space d i n i n g");

    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(
        drawn.status.as_deref(),
        Some("[category] Dining \u{b7} [amount] 300.00")
    );
}

/// What the palette's rows say of `name`: `None` while it isn't listed, else why it can't run
/// now, `None` inside while it can.
fn unavailable_of(snapshot: &PaletteSnapshot, name: &str) -> Option<Option<Unavailable>> {
    snapshot
        .matches
        .iter()
        .zip(&snapshot.unavailable)
        .find(|(matched, _)| **matched == name)
        .map(|(_, unavailable)| *unavailable)
}

#[gpui::test]
fn with_no_ledger_close_is_listed_unavailable_and_enter_runs_nothing(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    let at_rest = open_palette(&mut ui);
    assert_eq!(
        unavailable_of(&at_rest, "close"),
        Some(Some(Unavailable::NoOpenLedger))
    );
    assert_eq!(unavailable_of(&at_rest, "dashboard"), Some(None));
    assert_eq!(unavailable_of(&at_rest, "open"), Some(None));
    assert_eq!(unavailable_of(&at_rest, "help"), Some(None));
    assert_eq!(unavailable_of(&at_rest, "toasts toggle"), Some(None));

    type_text(&mut ui, "close");
    assert_eq!(palette(&mut ui).expect("open").selected, Some("close"));
    let drawn = ui.palette_drawn().expect("open");
    assert_eq!(
        drawn.status.as_deref(),
        Some("unavailable \u{2014} No Ledger open")
    );
    assert_eq!(
        drawn.hints, "up/down select \u{b7} ctrl+r history \u{b7} esc close",
        "neither complete nor run"
    );

    ui.press("enter");

    let still = palette(&mut ui).expect("enter leaves the palette open");
    assert_eq!(still.input, "close");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Command);
    assert!(!ui.refused_without_ledger());
    ui.press("escape ctrl-r");
    ui.press(":");
    ui.press("ctrl-r");
    assert_eq!(
        palette(&mut ui).expect("open").input,
        "",
        "nothing ran, so nothing is in the history"
    );
}

#[gpui::test]
fn a_screen_not_yet_built_is_listed_unavailable_and_enter_shows_its_placeholder(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "cash");
    let typed = palette(&mut ui).expect("open");
    assert_eq!(typed.selected, Some("cash"));
    assert_eq!(
        unavailable_of(&typed, "cash"),
        Some(Some(Unavailable::NotYetBuilt))
    );
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("unavailable \u{2014} not yet built")
    );

    ui.press("enter");

    assert_eq!(palette(&mut ui), None, "the palette closes");
    assert_eq!(ui.noun(), Noun::Cash, "where `cash` will be");
    assert!(ui.is_drawn("placeholder-view"));
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    assert!(ui.toast_texts().is_empty(), "no Toast flashes");
}

#[gpui::test]
fn accounts_shows_the_accounts_placeholder_off_the_rail(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "accounts");
    let typed = palette(&mut ui).expect("open");
    assert_eq!(typed.selected, Some("accounts"));
    assert_eq!(
        unavailable_of(&typed, "accounts"),
        Some(Some(Unavailable::NotYetBuilt))
    );

    ui.press("enter");

    assert_eq!(ui.noun(), Noun::Accounts);
    assert!(ui.is_drawn("placeholder-view"));
    assert!(
        !ui.is_drawn("primary-rail-Accounts"),
        "the rail is unchanged"
    );
    assert_eq!(
        ui.read(|s| s.command_history().first().cloned()).as_deref(),
        Some("accounts")
    );
}

#[gpui::test]
fn balance_checks_shows_its_placeholder_off_the_rail(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "balance-checks");
    let typed = palette(&mut ui).expect("open");
    assert_eq!(typed.selected, Some("balance-checks"));
    assert_eq!(
        unavailable_of(&typed, "balance-checks"),
        Some(Some(Unavailable::NotYetBuilt))
    );

    ui.press("enter");

    assert_eq!(ui.noun(), Noun::BalanceChecks);
    assert!(ui.is_drawn("placeholder-view"));
    assert!(
        !ui.is_drawn("primary-rail-BalanceChecks"),
        "the rail is unchanged"
    );
}

#[gpui::test]
fn with_no_ledger_open_balance_checks_and_its_key_show_the_placeholder(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    open_palette(&mut ui);
    type_text(&mut ui, "balance-checks");
    assert_eq!(
        palette(&mut ui).expect("open").selected,
        Some("balance-checks")
    );

    ui.press("enter");

    assert_eq!(palette(&mut ui), None, "the palette closes");
    assert_eq!(ui.noun(), Noun::BalanceChecks);
    assert!(ui.is_drawn("placeholder-view"));
    assert_eq!(ui.dialog(), None, "no Dialog opens");
    assert!(ui.toast_texts().is_empty(), "no Toast flashes");
    assert!(!ui.refused_without_ledger());

    ui.press("g d");
    assert_eq!(ui.noun(), Noun::Dashboard);
    ui.press("g k");

    assert_eq!(ui.noun(), Noun::BalanceChecks, "the key shows it too");
    assert!(ui.is_drawn("placeholder-view"));
    assert_eq!(ui.dialog(), None, "no Dialog opens");
    assert!(ui.toast_texts().is_empty(), "no Toast flashes");
    assert!(!ui.refused_without_ledger());
}

/// Asserts the Balance checks rows are listed as `docs/commands.md` gives them, each not yet built.
fn assert_balance_checks_shown_not_yet_built(ui: &mut Harness<'_>) {
    let at_rest = open_palette(ui);
    for (name, signature, key) in [
        ("balance-checks", "balance-checks", "g k"),
        (
            "balance-checks new",
            "balance-checks new [account] [date] [balance]",
            "n",
        ),
        ("balance-checks edit", "balance-checks edit", "e"),
        ("balance-checks delete", "balance-checks delete", "d"),
    ] {
        assert!(at_rest.matches.contains(&name), "{name} is listed");
        let row = at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .expect("the row just found");
        assert_eq!(at_rest.signatures[row], signature, "{name}");
        assert_eq!(at_rest.keys[row], key, "{name}");
        assert_eq!(
            at_rest.unavailable[row],
            Some(Unavailable::NotYetBuilt),
            "{name}"
        );
    }
    ui.press("escape");
}

#[gpui::test]
fn balance_checks_actions_are_shown_not_yet_built_with_no_page_hosted(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    assert_balance_checks_shown_not_yet_built(&mut ui);
}

#[gpui::test]
fn balance_checks_actions_are_shown_not_yet_built_with_no_ledger_open(app: &mut TestAppContext) {
    let mut ui = Harness::without_ledger(app);
    assert_balance_checks_shown_not_yet_built(&mut ui);
}

#[gpui::test]
fn enter_on_a_balance_checks_action_shows_the_balance_checks_placeholder(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    for name in [
        "balance-checks new",
        "balance-checks edit",
        "balance-checks delete",
    ] {
        ui.press("g d");
        open_palette(&mut ui);
        type_text(&mut ui, name);
        assert_eq!(palette(&mut ui).expect("open").selected, Some(name));
        assert_eq!(
            ui.palette_drawn().expect("open").status.as_deref(),
            Some("unavailable \u{2014} not yet built"),
            "{name} is drawn muted as not yet built"
        );

        ui.press("enter");

        assert_eq!(palette(&mut ui), None, "{name}: the palette closes");
        assert_eq!(ui.noun(), Noun::BalanceChecks, "{name}");
        assert!(ui.is_drawn("placeholder-view"), "{name}");
        assert_eq!(ui.dialog(), None, "{name}: no Dialog opens");
        assert!(ui.toast_texts().is_empty(), "{name}: no Toast flashes");
    }
}

#[gpui::test]
fn every_row_in_view_draws_its_leading_colon(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    let drawn = ui.palette_drawn().expect("open");

    assert!(!drawn.signatures.is_empty());
    for signature in &drawn.signatures {
        assert!(signature.starts_with(':'), "{signature}");
    }
}

#[gpui::test]
fn an_overflowing_list_draws_the_thumb_and_the_more_line_and_one_that_fits_draws_neither(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    assert!(at_rest.more_below > 0);
    assert!(at_rest.thumb);
    assert!(ui.is_drawn("palette-thumb"));
    assert!(ui.is_drawn("palette-more-below"));

    type_text(&mut ui, "exit");

    // A selector once drawn stays findable, so the list that fits is read from what it draws.
    let typed = palette(&mut ui).expect("open");
    assert_eq!(typed.more_below, 0, "no \"N more below\" line");
    assert!(!typed.thumb, "no thumb");
}

#[gpui::test]
fn stepping_down_scrolls_the_rows_in_view_and_the_more_line_counts_down(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    let first = ui.palette_drawn().expect("open").signatures[0].clone();

    ui.press("down down down down down down down down down down down down down down");

    let stepped = palette(&mut ui).expect("open");
    assert!(stepped.more_below < at_rest.more_below);
    let drawn = ui.palette_drawn().expect("open");
    assert_ne!(drawn.signatures[0], first, "the window moved");
    let selected = stepped.selected.expect("a row is selected");
    assert!(
        drawn
            .signatures
            .iter()
            .any(|signature| signature.starts_with(&format!(":{selected}"))),
        "{selected} is in view: {:?}",
        drawn.signatures
    );
}

#[gpui::test]
fn each_settings_page_is_a_command_and_the_renamed_ones_run(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for page in [
        "general",
        "display",
        "ai-assistants",
        "logs",
        "about",
        "ledger",
        "units",
        "institutions",
        "accounts",
        "categories",
        "tags",
        "payees",
        "documents",
        "inventory",
        "sync-server",
        "backups",
        "history",
    ] {
        let name = format!("settings {page}");
        assert!(at_rest.matches.contains(&name.as_str()), "{name} is listed");
    }
    for dropped in ["settings tracing", "settings data-backup", "set"] {
        assert!(!at_rest.matches.contains(&dropped), "{dropped} is listed");
    }
    ui.press("escape");

    run(&mut ui, "settings logs");
    assert_eq!(ui.settings_frame().page, "Logs");
    run(&mut ui, "settings backups");
    assert_eq!(ui.settings_frame().page, "Backups");
}

#[gpui::test]
fn a_domain_page_is_also_reached_by_its_settings_alias(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "units settings");
    assert_eq!(
        palette(&mut ui).expect("open").selected,
        Some("settings units")
    );

    ui.press("enter");

    assert_eq!(ui.settings_frame().page, "Units");
    assert_eq!(
        ui.read(|s| s.command_history().first().cloned()).as_deref(),
        Some("settings units"),
        "the history keeps the Command, not the alias typed"
    );
}

#[gpui::test]
fn a_page_action_opens_its_page_then_runs_on_its_key(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run(&mut ui, "backups create");

    assert_eq!(ui.settings_frame().page, "Backups");
    let message = ui
        .settings_frame()
        .status_message
        .expect("a status message");
    assert!(message.to_lowercase().contains("backup"), "{message}");
    assert_eq!(key_of(&mut ui, "backups create"), "B");
    assert_eq!(key_of(&mut ui, "backups remove-api-keys"), "x");
    assert_eq!(key_of(&mut ui, "logs clear"), "c");
    assert_eq!(key_of(&mut ui, "sync-server sync"), "s");
}

#[gpui::test]
fn the_colour_commands_set_what_is_typed_and_show_display_with_no_value(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "colour-theme high");
    let typed = palette(&mut ui).expect("open");
    assert_eq!(typed.selected, Some("colour-theme"));
    assert_eq!(typed.argument.as_deref(), Some("<name> high"));

    ui.press("tab");
    assert_eq!(
        palette(&mut ui).expect("open").input,
        "colour-theme high-contrast"
    );
    ui.press("enter");

    assert_eq!(ui.colour_choice().0.as_deref(), Some("high_contrast"));
    assert_eq!(ui.settings_frame().page, "Display");

    run(&mut ui, "colour-appearance");
    assert_eq!(
        ui.colour_choice().1,
        Some("System".to_string()),
        "no value changes nothing"
    );
    assert_eq!(ui.settings_frame().page, "Display");

    open_palette(&mut ui);
    type_text(&mut ui, "colour-appearance dark");
    ui.press("enter");
    assert_eq!(ui.colour_choice().1, Some("Dark".to_string()));
    for dropped in ["theme nord", "appearance dark"] {
        open_palette(&mut ui);
        type_text(&mut ui, dropped);
        assert_ne!(palette(&mut ui).expect("open").selected, Some(dropped));
        ui.press("escape");
    }
}

#[gpui::test]
fn the_pages_and_actions_not_built_are_listed_unavailable_and_enter_says_so(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for name in ["settings history", "sync-server edit", "backups edit-git"] {
        assert_eq!(
            unavailable_of(&at_rest, name),
            Some(Some(Unavailable::NotYetBuilt)),
            "{name}"
        );
    }
    assert_eq!(unavailable_of(&at_rest, "settings logs"), Some(None));
    assert_eq!(
        unavailable_of(&at_rest, "settings ai-assistants"),
        Some(None)
    );
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "backups edit-git");
    ui.press("enter");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("backups edit-git")
    );
}

#[gpui::test]
fn with_no_ledger_a_this_ledger_page_is_unavailable_and_a_this_device_page_is_not(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    let at_rest = open_palette(&mut ui);

    assert_eq!(
        unavailable_of(&at_rest, "settings sync-server"),
        Some(Some(Unavailable::NoOpenLedger))
    );
    assert_eq!(unavailable_of(&at_rest, "settings logs"), Some(None));
    assert_eq!(unavailable_of(&at_rest, "colour-theme"), Some(None));
    assert_eq!(unavailable_of(&at_rest, "logs clear"), Some(None));
}

#[gpui::test]
fn the_accounts_institutions_and_units_tables_are_listed_as_the_reference_gives_them(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    let signature = |name: &str| {
        at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .map(|row| (at_rest.signatures[row].clone(), at_rest.keys[row].clone()))
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    for (name, signature_text, key) in [
        ("accounts", "accounts", "g a"),
        ("accounts new", "accounts new [name]", "n"),
        ("accounts edit", "accounts edit [account]", "e"),
        ("accounts delete", "accounts delete [account]", "d"),
        ("accounts deactivate", "accounts deactivate [account]", "a"),
        ("accounts reactivate", "accounts reactivate [account]", "r"),
        ("institutions new", "institutions new [name]", "n"),
        ("institutions edit", "institutions edit [institution]", "e"),
        (
            "institutions delete",
            "institutions delete [institution]",
            "d",
        ),
        ("units new", "units new [code]", "n"),
        ("units edit", "units edit [unit]", "e"),
        ("units delete", "units delete [unit]", "d"),
        ("units reactivate", "units reactivate [unit]", "r"),
        ("units set-base", "units set-base [unit]", "B"),
        ("units set-price", "units set-price [unit]", "p"),
        ("units fetch", "units fetch [unit]", "f"),
        ("units fetch-all", "units fetch-all", "\u{2014}"),
        ("units test", "units test", "t"),
    ] {
        assert_eq!(
            signature(name),
            (signature_text.to_string(), key.to_string()),
            "{name}"
        );
    }
    for dropped in [
        "units",
        "institutions",
        "units test-source",
        "units next-table",
        "accounts off",
        "accounts on",
        "accounts check",
    ] {
        assert!(!at_rest.matches.contains(&dropped), "{dropped} is listed");
    }
}

#[gpui::test]
fn a_renamed_units_command_runs_and_a_record_argument_runs_as_if_left_out(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);

    open_palette(&mut ui);
    type_text(&mut ui, "units new EUR");
    ui.press("enter");

    assert!(ui.dialog().is_some_and(|dialog| dialog.contains("Unit")));
    ui.press("escape");

    run(&mut ui, "units test");
    assert_eq!(ui.settings_frame().page, "Units");
}

#[gpui::test]
fn accounts_deactivate_and_reactivate_are_unavailable_not_yet_built_and_enter_says_so(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for name in ["accounts deactivate", "accounts reactivate"] {
        assert_eq!(
            unavailable_of(&at_rest, name),
            Some(Some(Unavailable::NotYetBuilt)),
            "{name}"
        );
    }
    for name in [
        "accounts new",
        "accounts edit",
        "units set-base",
        "institutions new",
    ] {
        assert_eq!(unavailable_of(&at_rest, name), Some(None), "{name}");
    }
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "accounts deactivate");
    ui.press("enter");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("accounts deactivate")
    );
}

#[gpui::test]
fn with_no_ledger_the_accounts_institutions_and_units_commands_are_unavailable(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::without_ledger(app);
    let at_rest = open_palette(&mut ui);

    for name in ["accounts new", "institutions edit", "units set-base"] {
        assert_ne!(
            unavailable_of(&at_rest, name),
            Some(None),
            "{name} is offered with no Ledger open"
        );
    }
}

#[gpui::test]
fn the_categories_tags_and_payees_tables_are_listed_as_the_reference_gives_them(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    let signature = |name: &str| {
        at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .map(|row| (at_rest.signatures[row].clone(), at_rest.keys[row].clone()))
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    for (name, signature_text, key) in [
        ("categories", "categories", "g c"),
        ("categories new", "categories new [name]", "n"),
        ("categories new-child", "categories new-child [name]", "N"),
        ("categories edit", "categories edit [category]", "e"),
        ("categories delete", "categories delete [category]", "d"),
        (
            "categories merge",
            "categories merge [category] [into]",
            "m",
        ),
        (
            "categories deactivate",
            "categories deactivate [category]",
            "a",
        ),
        (
            "categories reactivate",
            "categories reactivate [category]",
            "r",
        ),
        ("tags", "tags", "\u{2014}"),
        ("tags new", "tags new [name]", "n"),
        ("tags edit", "tags edit [tag]", "e"),
        ("tags remove", "tags remove [tag]", "x"),
        ("tags merge", "tags merge [tag] [into]", "m"),
        ("tags deactivate", "tags deactivate [tag]", "a"),
        ("tags reactivate", "tags reactivate [tag]", "r"),
        ("payees", "payees", "\u{2014}"),
        ("payees new", "payees new [name]", "n"),
        ("payees edit", "payees edit [payee]", "e"),
        ("payees delete", "payees delete [payee]", "d"),
        ("payees reactivate", "payees reactivate [payee]", "r"),
    ] {
        assert_eq!(
            signature(name),
            (signature_text.to_string(), key.to_string()),
            "{name}"
        );
    }
    for dropped in [
        "categories archive",
        "categories rename",
        "categories move",
        "categories tree",
        "tags delete",
        "tags off",
        "payees rename",
        "payees match",
        "payees default",
    ] {
        assert!(!at_rest.matches.contains(&dropped), "{dropped} is listed");
    }
}

#[gpui::test]
fn a_renamed_tags_command_runs_and_an_unbuilt_categories_row_says_so(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for name in [
        "categories merge",
        "categories deactivate",
        "tags reactivate",
        "payees reactivate",
    ] {
        assert_eq!(
            unavailable_of(&at_rest, name),
            Some(Some(Unavailable::NotYetBuilt)),
            "{name}"
        );
    }
    for name in [
        "categories new",
        "tags merge",
        "tags remove",
        "payees delete",
    ] {
        assert_eq!(unavailable_of(&at_rest, name), Some(None), "{name}");
    }
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "categories merge Groceries Dining");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    assert_eq!(
        ui.dialog_value("title").as_deref(),
        Some("categories merge")
    );
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "tags merge");
    ui.press("enter");
    assert!(ui.dialog().is_some_and(|dialog| dialog.contains("Tag")));
}

#[gpui::test]
fn the_bills_budgets_documents_inventory_and_reports_tables_are_listed_as_the_reference_gives_them(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    let signature = |name: &str| {
        at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .map(|row| (at_rest.signatures[row].clone(), at_rest.keys[row].clone()))
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    for (name, signature_text, key) in [
        ("bills", "bills", "g w"),
        ("bills new", "bills new [name]", "n"),
        ("bills edit", "bills edit [bill-plan]", "e"),
        ("bills pay", "bills pay", "p"),
        ("bills skip", "bills skip", "s"),
        ("budgets", "budgets", "g b"),
        ("budgets new", "budgets new [name]", "n"),
        ("budgets switch", "budgets switch [budget]", "B"),
        (
            "budgets budget-category",
            "budgets budget-category [category] [amount]",
            "c",
        ),
        (
            "budgets set-amount",
            "budgets set-amount [category] [amount]",
            "e",
        ),
        ("budgets stop", "budgets stop [category]", "s"),
        ("budgets fill", "budgets fill", "f"),
        ("budgets export", "budgets export", "x"),
        ("documents", "documents", "g f"),
        ("documents inbox", "documents inbox", "\u{2014}"),
        ("documents add", "documents add", "a"),
        ("documents import", "documents import", "I"),
        ("documents edit", "documents edit", "e"),
        ("documents accept-all", "documents accept-all", "Y"),
        ("document-types new", "document-types new [name]", "n"),
        (
            "document-types edit",
            "document-types edit [document-type]",
            "e",
        ),
        (
            "document-types remove",
            "document-types remove [document-type]",
            "x",
        ),
        ("locations new", "locations new [name]", "n"),
        ("locations edit", "locations edit [location]", "e"),
        ("locations remove", "locations remove [location]", "x"),
        ("areas new", "areas new [location]", "a"),
        ("areas edit", "areas edit", "e"),
        ("areas remove", "areas remove", "x"),
        ("inventory", "inventory", "\u{2014}"),
        ("reports", "reports", "\u{2014}"),
    ] {
        assert_eq!(
            signature(name),
            (signature_text.to_string(), key.to_string()),
            "{name}"
        );
    }
    for dropped in [
        "bills next-tab",
        "bills previous-period",
        "bills show-paid",
        "budgets next-tab",
        "budgets progress",
        "budgets plan",
        "budgets history",
        "inventory new",
        "inventory edit",
        "inventory remove",
        "inventory add-area",
    ] {
        assert!(!at_rest.matches.contains(&dropped), "{dropped} is listed");
    }
}

#[gpui::test]
fn a_renamed_inventory_command_runs_and_the_unbuilt_inventory_and_reports_rows_say_so(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for name in ["inventory", "reports"] {
        assert_eq!(
            unavailable_of(&at_rest, name),
            Some(Some(Unavailable::NotYetBuilt)),
            "{name}"
        );
    }
    for name in [
        "bills pay",
        "budgets stop",
        "documents edit",
        "locations new",
    ] {
        assert_eq!(unavailable_of(&at_rest, name), Some(None), "{name}");
    }
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "reports");
    ui.press("enter");
    assert_eq!(ui.noun(), Noun::Reports);
    assert!(ui.is_drawn("placeholder-view"));

    open_palette(&mut ui);
    type_text(&mut ui, "locations new");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("AddLocation"));
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "document-types new");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("AddDocumentType"));
}

#[gpui::test]
fn the_transactions_and_balance_checks_tables_are_listed_as_the_reference_gives_them(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    let signature = |name: &str| {
        at_rest
            .matches
            .iter()
            .position(|matched| *matched == name)
            .map(|row| (at_rest.signatures[row].clone(), at_rest.keys[row].clone()))
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    for (name, signature_text, key) in [
        ("transactions", "transactions", "g t"),
        ("transactions new", "transactions new [account]", "n"),
        ("transactions edit", "transactions edit", "e"),
        ("transactions delete", "transactions delete", "d"),
        ("transactions filter", "transactions filter", "f"),
        ("transactions import", "transactions import", "i"),
        ("balance-checks", "balance-checks", "g k"),
        (
            "balance-checks new",
            "balance-checks new [account] [date] [balance]",
            "n",
        ),
        ("balance-checks edit", "balance-checks edit", "e"),
        ("balance-checks delete", "balance-checks delete", "d"),
    ] {
        assert_eq!(
            signature(name),
            (signature_text.to_string(), key.to_string()),
            "{name}"
        );
    }
    for dropped in [
        "import",
        "balance-checks import",
        "txn",
        "transactions recent",
    ] {
        assert!(!at_rest.matches.contains(&dropped), "{dropped} is listed");
    }
}

#[gpui::test]
fn a_renamed_import_command_runs_and_an_unbuilt_transactions_row_says_so(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let at_rest = open_palette(&mut ui);
    for name in ["transactions delete", "balance-checks new"] {
        assert_eq!(
            unavailable_of(&at_rest, name),
            Some(Some(Unavailable::NotYetBuilt)),
            "{name}"
        );
    }
    assert_eq!(unavailable_of(&at_rest, "transactions import"), Some(None));
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "transactions delete");
    ui.press("enter");
    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
    ui.press("escape");

    open_palette(&mut ui);
    type_text(&mut ui, "transactions import");
    ui.press("enter");
    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.import().is_some());
}

/// `accounts delete` names its Account (#1598): Tab completes the name from the Ledger's
/// Accounts, the status line shows the Account resolved, and Enter opens the Delete account Dialog
/// on it, whichever row was selected.
#[gpui::test]
fn a_record_argument_completes_and_runs_on_the_record_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);

    type_text(&mut ui, "accounts delete Ho");
    ui.press("tab");
    assert_eq!(
        palette(&mut ui).expect("open").input,
        "accounts delete Home Loan"
    );
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("[account] Home Loan")
    );

    ui.press("enter");
    assert_eq!(palette(&mut ui), None);
    assert_eq!(ui.dialog(), Some("DeleteAccount"));
    assert_eq!(
        ui.settings::<SettingsAccountsSnapshot>()
            .selected_account
            .as_deref(),
        Some("Home Loan"),
        "the Account named, not the first row"
    );
}

/// A name that matches no Account is refused on the palette's status line: the palette stays
/// open, nothing is shown or opened, and nothing runs.
#[gpui::test]
fn a_name_matching_no_record_is_refused_and_nothing_runs(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let noun = ui.noun();
    open_palette(&mut ui);

    type_text(&mut ui, "accounts delete Rainy Day");
    assert_eq!(
        ui.palette_drawn().expect("open").status.as_deref(),
        Some("[account] no account named \"Rainy Day\"")
    );
    ui.press("enter");

    let still = palette(&mut ui).expect("the palette stays open");
    assert_eq!(still.input, "accounts delete Rainy Day");
    assert_eq!(ui.dialog(), None);
    assert_eq!(ui.noun(), noun, "nothing is shown");
    assert!(
        ui.read(|s| s.command_history().to_vec()).is_empty(),
        "nothing ran"
    );
}

/// Types `typed`, Tab-completes the record it ends on to `completed` and runs it (#1613).
fn run_naming(ui: &mut Harness<'_>, typed: &str, completed: &str) {
    open_palette(ui);
    type_text(ui, typed);
    ui.press("tab");
    assert_eq!(palette(ui).expect("open").input, completed);
    ui.press("enter");
    assert_eq!(palette(ui), None, "the Command ran");
}

/// Every record Argument runs on the record it names (#1613), one test per `RecordKind` beside
/// `accounts delete` above: the Dialog opens on that record, not the page's selected row.
#[gpui::test]
fn institutions_edit_runs_on_the_institution_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(
        &mut ui,
        "institutions edit am",
        "institutions edit American Express",
    );

    assert_eq!(ui.dialog(), Some("EditInstitution"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("American Express"));
}

#[gpui::test]
fn units_edit_runs_on_the_unit_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "units edit v", "units edit VAS");

    assert_eq!(ui.dialog(), Some("EditUnit"));
    assert_eq!(ui.dialog_value("code").as_deref(), Some("VAS"));
}

#[gpui::test]
fn units_set_base_opens_with_the_unit_named_chosen(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "units set-base v", "units set-base VAS");

    assert_eq!(ui.dialog(), Some("SetBaseUnit"));
    assert_eq!(
        ui.dialog_value("base").as_deref(),
        Some("VAS \u{2014} Vanguard Aus Shares"),
        "the Unit named, not the base Unit"
    );
}

#[gpui::test]
fn categories_delete_runs_on_the_category_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(
        &mut ui,
        "categories delete gro",
        "categories delete Groceries",
    );

    assert_eq!(ui.dialog(), Some("DeleteCategory"));
}

#[gpui::test]
fn tags_remove_runs_on_the_tag_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "tags remove gi", "tags remove gift");

    assert_eq!(ui.dialog(), Some("RemoveTag"));
    assert_eq!(
        ui.settings::<SettingsTagsSnapshot>()
            .selected_tag
            .as_deref(),
        Some("gift"),
        "the Tag named, not the first row"
    );
}

#[gpui::test]
fn tags_merge_opens_with_both_tags_chosen(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "tags merge gift sh", "tags merge gift shared");

    assert_eq!(ui.dialog(), Some("MergeTags"));
    assert_eq!(ui.dialog_value("source").as_deref(), Some("gift"));
    assert_eq!(ui.dialog_value("target").as_deref(), Some("shared"));
}

#[gpui::test]
fn payees_edit_runs_on_the_payee_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "payees edit ca", "payees edit Cafe Vittoria");

    assert_eq!(ui.dialog(), Some("EditPayee"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Cafe Vittoria"));
}

#[gpui::test]
fn locations_edit_runs_on_the_location_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "locations edit st", "locations edit Storage unit");

    assert_eq!(ui.dialog(), Some("EditLocation"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Storage unit"));
}

#[gpui::test]
fn budgets_set_amount_opens_the_dialog_with_the_amount_typed(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    open_palette(&mut ui);
    type_text(&mut ui, "budgets set-amount din");
    ui.press("tab");
    type_text(&mut ui, " 123");
    assert_eq!(
        palette(&mut ui).expect("open").input,
        "budgets set-amount Dining 123"
    );
    ui.press("enter");

    assert_eq!(ui.dialog(), Some("EditLimit"));
    assert_eq!(ui.dialog_value("amount").as_deref(), Some("123"));
}

#[gpui::test]
fn budgets_switch_runs_on_the_budget_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(
        &mut ui,
        "budgets switch pers",
        "budgets switch Personal spending",
    );

    assert_eq!(ui.dialog(), None, "the Budget is shown, no Switcher opens");
}

#[gpui::test]
fn bills_edit_runs_on_the_bill_plan_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(&mut ui, "bills edit re", "bills edit Rent");

    assert_eq!(ui.dialog(), Some("Edit"));
    assert_eq!(ui.dialog_value("name").as_deref(), Some("Rent"));
}

#[gpui::test]
fn document_types_edit_runs_on_the_document_type_named(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);

    run_naming(
        &mut ui,
        "document-types edit warr",
        "document-types edit Warranties & manuals",
    );

    assert_eq!(ui.dialog(), Some("EditDocumentType"));
    assert_eq!(
        ui.dialog_value("name").as_deref(),
        Some("Warranties & manuals")
    );
}

#[gpui::test]
fn the_name_column_holds_still_while_the_at_rest_list_scrolls(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    let top = open_palette(&mut ui);
    assert!(top.more_below > 0, "the list overflows its window");
    let at_top = ui.palette_drawn().expect("open").name_column;
    for _ in 0..40 {
        ui.press("down");
    }
    let scrolled = palette(&mut ui).expect("open");
    assert!(scrolled.more_below < top.more_below, "the window moved");
    let after = ui.palette_drawn().expect("open").name_column;
    assert_eq!(
        at_top, after,
        "the name column changed as the list scrolled"
    );
}

// The description bar (#1718) reads the selected row's description, whatever the row's group.

fn bar(ui: &mut Harness<'_>) -> Option<String> {
    ui.palette_drawn().and_then(|drawn| drawn.description)
}

#[gpui::test]
fn moving_the_selection_changes_the_description_bar(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": s e t t i n g s space");
    let first = bar(&mut ui);
    assert!(first.is_some(), "a selected Command has a description");

    ui.press("down");

    let second = bar(&mut ui);
    assert!(second.is_some());
    assert_ne!(first, second);
    assert_eq!(second, palette(&mut ui).expect("open").description);
}

#[gpui::test]
fn a_recent_row_shows_its_description_on_the_bar(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    ui.press("b i l l s enter");

    open_palette(&mut ui);
    ui.press("ctrl-r");

    let open = palette(&mut ui).expect("open");
    assert_eq!(
        open.selected,
        Some("bills"),
        "the recalled Command is selected"
    );
    assert!(bar(&mut ui).is_some_and(|text| !text.is_empty()));
}

#[gpui::test]
fn an_unavailable_row_shows_its_description_and_the_reason_stays_on_the_status_line(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "cash");

    let drawn = ui.palette_drawn().expect("open");
    assert!(drawn.description.is_some_and(|text| !text.is_empty()));
    assert_eq!(
        drawn.status.as_deref(),
        Some("unavailable \u{2014} not yet built")
    );
}

#[gpui::test]
fn typing_an_argument_keeps_the_description(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "accounts delete");
    let before = bar(&mut ui);
    assert!(before.is_some());

    type_text(&mut ui, " Everyday");

    assert_eq!(bar(&mut ui), before);
}

#[gpui::test]
fn no_match_leaves_the_description_bar_blank(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    open_palette(&mut ui);
    type_text(&mut ui, "zzzzzz");

    assert_eq!(bar(&mut ui), None);
}
