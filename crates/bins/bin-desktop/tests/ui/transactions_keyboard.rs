//! The Transactions page driven by keys alone: rows and selection, the search box, the filter
//! popover, the not-yet-built row actions, leaving the Import step and a Reveal from Bills. Assertions read `TransactionsSnapshot`, `NavState`
//! and the status message back from `Root`, never pixels.

use super::common;
use bin_desktop::shell::router::{SettingsAccountsSnapshot, SettingsPayeesSnapshot};
use lib_core::configuration::KeyBindingConfig;
use lib_database::Domain;

use bin_desktop::navigation::nav::{InputMode, Noun};
use common::Harness;
use gpui::TestAppContext;

/// A Harness already on the Transactions page.
fn on_transactions(app: &mut TestAppContext) -> Harness<'_> {
    let mut ui = Harness::new(app);
    ui.press("g t");
    assert_eq!(ui.noun(), Noun::Transactions);
    ui
}

fn status(ui: &mut Harness<'_>) -> Option<String> {
    ui.read(|s| s.status_message())
}

#[gpui::test]
fn g_l_shows_every_row_with_the_default_chips(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    let page = ui.transactions();
    assert!(page.visible > 100, "the seed fills the table");
    assert_eq!(page.selected, 0);
    assert_eq!(page.search, "");
    assert_eq!(page.chips.len(), 6);
    assert!(page.chips.iter().all(|chip| !chip.active));
    assert!(!page.filters_changed);
    assert!(!page.filter_open);
}

#[gpui::test]
fn j_and_k_move_the_selection_and_stop_at_the_ends(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.press("k");
    assert_eq!(ui.transactions().selected, 0, "k stops on the first row");
    ui.press("j j j");
    assert_eq!(ui.transactions().selected, 3);
    ui.press("k");
    assert_eq!(ui.transactions().selected, 2);
}

#[gpui::test]
fn shift_g_jumps_to_the_last_row_and_g_g_back_to_the_first(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let last = ui.transactions().visible - 1;

    ui.press("shift-g");
    assert_eq!(ui.transactions().selected, last);
    ui.press("j");
    assert_eq!(ui.transactions().selected, last, "j stops on the last row");

    ui.press("g g");
    assert_eq!(ui.transactions().selected, 0);
}

#[gpui::test]
fn ctrl_d_and_ctrl_u_move_by_a_half_page(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.press("ctrl-d");
    let down = ui.transactions().selected;
    assert!(down > 0, "ctrl-d moves down");

    ui.press("ctrl-u");
    assert_eq!(ui.transactions().selected, 0);
}

#[gpui::test]
fn enter_n_and_e_say_they_are_not_yet_built(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.press("enter");
    assert_eq!(
        status(&mut ui).as_deref(),
        Some("open transaction \u{2014} not yet built")
    );
    ui.press("n");
    assert_eq!(
        status(&mut ui).as_deref(),
        Some("add transaction \u{2014} not yet built")
    );
    ui.press("e");
    assert_eq!(
        status(&mut ui).as_deref(),
        Some("edit transaction \u{2014} not yet built")
    );
}

#[gpui::test]
fn slash_searches_live_and_enter_keeps_the_text(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("j j");

    ui.press("/");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Search);
    ui.press("k u r a");

    let found = ui.transactions();
    assert_eq!(found.search, "kura");
    assert!(found.visible > 0 && found.visible < all);
    assert_eq!(found.selected, 0, "typing puts the table back on row one");

    ui.press("enter");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
    assert_eq!(ui.transactions().search, "kura", "enter keeps the text");
    assert_eq!(ui.transactions().visible, found.visible);
}

fn seed_clipboard(ui: &mut Harness<'_>, text: &str) {
    ui.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
}

#[gpui::test]
fn a_paste_into_the_search_narrows_the_list_and_enter_keeps_the_query(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    seed_clipboard(&mut ui, "kura");

    ui.press("/ ctrl-v");

    let pasted = ui.transactions();
    assert_eq!(pasted.search, "kura");
    assert_eq!(pasted.search_caret, 4);
    assert!(
        pasted.visible > 0 && pasted.visible < all,
        "the paste narrows"
    );
    ui.press("enter");
    assert_eq!(ui.transactions().search, "kura", "`enter` keeps the query");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn the_arrows_and_select_all_edit_the_search_at_the_caret(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    seed_clipboard(&mut ui, "kura");

    ui.press("/ k u r a left left");
    assert_eq!(ui.transactions().search_caret, 2);
    ui.press("z");
    assert_eq!(
        ui.transactions().search,
        "kuzra",
        "typing goes in at the caret"
    );
    ui.press("shift-left");
    assert_eq!(ui.transactions().search_selection, Some(2..3));
    ui.press("ctrl-a ctrl-v");
    assert_eq!(
        ui.transactions().search,
        "kura",
        "the paste replaced the selection"
    );
}

#[gpui::test]
fn clipboard_chords_outside_the_search_do_nothing_on_the_page(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    seed_clipboard(&mut ui, "kura");
    let before = ui.transactions();

    ui.press("ctrl-v ctrl-a");

    let after = ui.transactions();
    assert_eq!(after.search, "");
    assert_eq!(after.visible, before.visible);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn a_paste_into_the_filter_popover_draws_there_and_enter_applies_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    seed_clipboard(&mut ui, "Kura");

    ui.press("f tab tab ctrl-v");

    let open = ui.transactions();
    assert!(open.filter_open);
    assert_eq!(open.filter_focus.as_deref(), Some("Payee"));
    assert_eq!(open.filter_text.as_deref(), Some("Kura"));
    assert_eq!(open.visible, all, "the draft filters nothing yet");
    assert_eq!(open.search, "", "the paste did not reach the Search");

    ui.press("ctrl-a");
    seed_clipboard(&mut ui, "Kur");
    ui.press("ctrl-v");
    assert_eq!(ui.transactions().filter_text.as_deref(), Some("Kur"));

    ui.press("enter");
    let page = ui.transactions();
    assert!(!page.filter_open);
    assert!(page.visible > 0 && page.visible < all);
    assert!(page.payees.iter().all(|payee| payee.contains("Kura")));
}

#[gpui::test]
fn a_paste_on_a_filter_select_does_nothing(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    seed_clipboard(&mut ui, "Kura");

    ui.press("f ctrl-v");

    let page = ui.transactions();
    assert_eq!(page.filter_focus.as_deref(), Some("Account"));
    assert_eq!(page.filter_text, None);
    assert!(page.filter_open);
}

#[gpui::test]
fn backspace_widens_the_search_and_escape_clears_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("/ k u r a");
    let narrow = ui.transactions().visible;

    ui.press("backspace backspace");
    let wider = ui.transactions();
    assert_eq!(wider.search, "ku");
    assert!(wider.visible >= narrow);

    ui.press("escape");
    let cleared = ui.transactions();
    assert_eq!(cleared.search, "");
    assert_eq!(cleared.visible, all);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn f_opens_the_popover_on_account_and_escape_discards_the_draft(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.press("f");
    let open = ui.transactions();
    assert!(open.filter_open);
    assert_eq!(open.filter_focus.as_deref(), Some("Account"));
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Filter);

    ui.press("tab tab k u r a");
    ui.press("escape");

    let closed = ui.transactions();
    assert!(!closed.filter_open);
    assert!(!closed.filters_changed, "a cancelled draft changes nothing");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn tab_and_shift_tab_walk_the_popover_fields(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f");

    ui.press("tab");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Category"));
    ui.press("tab");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Payee"));
    ui.press("shift-tab");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Category"));
}

#[gpui::test]
fn typing_a_payee_and_pressing_enter_applies_the_filter(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("j j f tab tab k u r a");

    ui.press("enter");

    let page = ui.transactions();
    assert!(!page.filter_open);
    assert!(page.filters_changed);
    assert!(page.visible > 0 && page.visible < all);
    assert!(page.payees.iter().all(|payee| payee.contains("Kura")));
    assert!(page.chips[2].active, "the payee chip turns accent");
    assert_eq!(page.selected, 0, "applying puts the table back on row one");
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Normal);
}

#[gpui::test]
fn j_and_k_type_into_the_payee_field_rather_than_stepping(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;
    ui.press("f tab tab j k");

    let typing = ui.transactions();
    assert_eq!(typing.filter_focus.as_deref(), Some("Payee"));

    ui.press("enter");
    let page = ui.transactions();
    assert!(!page.filter_open);
    assert_eq!(
        page.visible, 0,
        "no payee contains `jk`, so the typed letters filter every row out"
    );
    assert!(all > 0);
}

#[gpui::test]
fn the_status_control_steps_with_right_and_left(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    // Account, Category, Payee, Tag, From, To, then Status.
    ui.press("f tab tab tab tab tab tab");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Status"));

    ui.press("right");
    assert_eq!(ui.transactions().draft_status.as_deref(), Some("Open"));
    ui.press("right left");
    assert_eq!(ui.transactions().draft_status.as_deref(), Some("Open"));

    ui.press("enter");
    let page = ui.transactions();
    assert!(page.chips[5].active);
    assert!(page.filters_changed);
}

#[gpui::test]
fn shift_f_resets_the_draft_but_not_the_applied_filters(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f tab tab k u r a enter");
    let applied = ui.transactions();
    assert!(applied.filters_changed);

    ui.press("f shift-f");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Account"));
    assert_eq!(ui.transactions().visible, applied.visible);

    // Enter on a select opens its list instead, so step to the Payee text field to apply.
    ui.press("tab tab enter");
    assert!(
        !ui.transactions().filters_changed,
        "applying the reset draft returns every filter to its default"
    );
}

#[gpui::test]
fn the_popovers_legend_and_reset_follow_keybindings(app: &mut TestAppContext) {
    let config = KeyBindingConfig::overriding("next_field", "ctrl+n")
        .and("transactions.reset_filters", "ctrl+x");
    let mut ui = Harness::with_keybindings(app, config);
    ui.press("g t f");

    let keys: Vec<String> = ui
        .status_as_shortcuts()
        .into_iter()
        .map(|(_, keys)| keys)
        .collect();
    assert_eq!(keys, ["ctrl+n", "enter", "esc", "ctrl+x"]);
    // The popover is modal and takes `?` as a typed key, so the cheat sheet can't be opened over
    // it; its group reads the same hints as the status line.

    ui.press("ctrl-n");
    assert_eq!(ui.transactions().filter_focus.as_deref(), Some("Category"));

    // Apply a Payee filter, then reopen it: the old reset chord does nothing and the new one does.
    ui.press("ctrl-n k u r a enter");
    assert!(ui.transactions().filters_changed);
    ui.press("f shift-f");
    ui.press("ctrl-n ctrl-n enter");
    assert!(
        ui.transactions().filters_changed,
        "the old chord no longer resets"
    );
    ui.press("f ctrl-x");
    ui.press("ctrl-n ctrl-n enter");
    assert!(
        !ui.transactions().filters_changed,
        "the overridden reset chord resets the draft"
    );
}

#[gpui::test]
fn an_unparseable_date_blocks_apply(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    // From is the fifth field; any text that is not a date.
    ui.press("f tab tab tab tab z z z");

    ui.press("enter");

    let page = ui.transactions();
    assert!(page.filter_open, "apply is a no-op while a date is invalid");
    assert!(!page.filters_changed);
}

#[gpui::test]
fn an_account_select_opens_with_enter_and_escape_closes_only_the_list(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f enter");
    assert!(ui.transactions().account_list_open);

    ui.press("escape");
    let page = ui.transactions();
    assert!(!page.account_list_open);
    assert!(page.filter_open, "the first Esc closes the list only");

    ui.press("escape");
    assert!(!ui.transactions().filter_open);
}

#[gpui::test]
fn choosing_an_account_with_the_keys_filters_to_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    let all = ui.transactions().visible;

    // Open the list, step past "all accounts", commit the highlighted account, then step to the Payee text field, where enter applies.
    ui.press("f enter down enter");
    ui.press("tab tab enter");

    let page = ui.transactions();
    assert!(page.chips[0].active, "the account chip turns accent");
    assert!(page.visible < all);
}

#[gpui::test]
fn escape_after_an_apply_keeps_the_applied_filter_and_reopening_shows_it(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f tab tab k u r a enter");
    let applied = ui.transactions();
    assert!(applied.filters_changed);

    // Type a different payee into the draft, then cancel it.
    ui.press("f tab tab escape");
    ui.press("f tab tab shift-tab");
    ui.press("escape");

    let closed = ui.transactions();
    assert!(!closed.filter_open);
    assert_eq!(
        closed.visible, applied.visible,
        "cancel keeps the applied rows"
    );

    ui.press("f");
    assert_eq!(
        ui.transactions().filter_focus.as_deref(),
        Some("Account"),
        "the popover reopens on the first field"
    );
    assert!(
        ui.transactions().chips[2].active,
        "the applied payee chip stays"
    );
}

#[gpui::test]
fn i_opens_the_import_step_over_the_list(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    assert!(ui.import().is_none());

    ui.press("i");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.import().is_some());
}

#[gpui::test]
fn d_is_not_yet_built(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.press("d");

    assert_eq!(ui.dialog(), Some("NotYetBuilt"));
}

#[gpui::test]
fn leaving_transactions_abandons_the_import_step(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press(": t r a n s a c t i o n s space i m p o r t enter");
    assert!(ui.import().is_some());

    ui.press("g w");
    ui.press("g t");

    assert_eq!(ui.noun(), Noun::Transactions);
    assert_eq!(ui.import(), None);
}

#[gpui::test]
fn the_filter_popover_takes_the_router_s_keys_while_it_is_open(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("f");

    // `g` and `l` would be a jump in Normal mode; in the popover they are typed nowhere harmful.
    ui.press("g w");
    assert_eq!(ui.noun(), Noun::Transactions);
    assert!(ui.transactions().filter_open);
    assert_eq!(ui.read(|s| s.nav().mode()), InputMode::Filter);
}

#[gpui::test]
fn a_bills_paid_row_reveal_clears_the_search(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);
    ui.press("/ z z z enter");
    assert_eq!(ui.transactions().search, "zzz");

    ui.press("g w");
    ui.click("bills-view-6");

    assert_eq!(ui.noun(), Noun::Transactions);
    let page = ui.transactions();
    assert_eq!(page.search, "");
    assert!(page.visible > 0, "the revealed Transaction is visible");
}

/// Deletes the Account selected first on the Settings Accounts page, typing its name back, and
/// returns to the Transactions page.
#[expect(
    clippy::expect_used,
    reason = "test support: a sample with no Accounts should fail the test loudly"
)]
fn delete_the_first_account(ui: &mut Harness<'_>) {
    ui.press("g s j j j j j j j j j l");
    assert_eq!(ui.settings_frame().page, "Accounts");
    let name = ui
        .settings::<SettingsAccountsSnapshot>()
        .selected_account
        .expect("seeded accounts");
    ui.press("d");
    for ch in name.chars() {
        ui.press(&if ch == ' ' {
            "space".to_string()
        } else {
            ch.to_string()
        });
    }
    ui.press("enter");
    assert_eq!(ui.dialog(), None, "the Account is deleted");
    ui.press("g t");
}

#[gpui::test]
fn a_failed_transactions_write_puts_the_transactions_back_with_an_error_toast(
    app: &mut TestAppContext,
) {
    let mut ui = Harness::arrange(app, |fakes| fakes.fails.writes = vec![Domain::Transactions]);
    ui.press("g t");
    let stored = ui.transactions().visible;
    delete_the_first_account(&mut ui);
    assert!(
        ui.transactions().visible < stored,
        "memory runs ahead of the file until the failure is heard"
    );

    ui.settle_writes();

    assert_eq!(ui.transactions().visible, stored);
    assert!(ui.toasts().visible.into_iter().any(|toast| {
        toast.kind == "Error"
            && toast.text
                == "Couldn't save the change to transactions, so they are back as last saved"
    }));
}

/// Presses `keys` and asserts the input committed exactly once.
fn press_committing_once(ui: &mut Harness<'_>, keys: &str) {
    let before = ui.commits();
    ui.press(keys);
    assert_eq!(ui.commits(), before + 1, "{keys:?} is one input");
}

#[gpui::test]
fn each_transactions_key_is_one_input_that_commits_once(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    for key in [
        "j",
        "shift-g",
        "ctrl-u",
        "n",
        "/",
        "k",
        "backspace",
        "enter",
    ] {
        press_committing_once(&mut ui, key);
    }
    // The popover: open, a field, typing, a select's list, apply.
    for key in ["f", "enter", "escape", "tab", "tab", "k", "enter"] {
        press_committing_once(&mut ui, key);
    }
    assert!(
        ui.transactions().filters_changed,
        "the keys reached the Presenter"
    );
}

#[gpui::test]
fn question_mark_lists_the_keys_the_status_line_shows(app: &mut TestAppContext) {
    let mut ui = on_transactions(app);

    ui.assert_cheat_sheet_matches_status("Transactions keys");
}

#[gpui::test]
fn a_keybindings_override_moves_the_filter_key(app: &mut TestAppContext) {
    let mut ui = Harness::with_keybindings(
        app,
        KeyBindingConfig::overriding("transactions.filter", "F"),
    );
    ui.press("g t");

    ui.press("f");
    assert!(!ui.transactions().filter_open, "f is no longer bound");
    ui.press("shift-f");
    assert!(ui.transactions().filter_open);
}

#[gpui::test]
fn a_payee_renamed_on_the_payees_page_shows_on_the_list(app: &mut TestAppContext) {
    let mut ui = Harness::new(app);
    ui.press("g t");
    let listed = ui.transactions().payees;
    ui.press("g s j j j j j j j j j j j j l");
    assert_eq!(ui.settings_frame().page, "Payees");
    // The first Payee on the page that the list shows.
    let is_listed = |name: &str| {
        listed
            .iter()
            .any(|payee| payee.split(" +").next() == Some(name))
    };
    let mut name = ui
        .settings::<SettingsPayeesSnapshot>()
        .selected_payee
        .expect("seeded payees");
    for _ in 0..100 {
        if is_listed(&name) {
            break;
        }
        ui.press("j");
        name = ui
            .settings::<SettingsPayeesSnapshot>()
            .selected_payee
            .expect("seeded payees");
    }
    ui.press("g t");
    let shown = |ui: &mut Harness<'_>, name: &str| {
        ui.transactions()
            .payees
            .iter()
            .filter(|payee| payee.split(" +").next() == Some(name))
            .count()
    };
    let before = shown(&mut ui, &name);
    assert!(before > 0, "{name} has Transactions this year");

    ui.press("g s");
    assert_eq!(ui.settings_frame().page, "Payees");
    ui.press("l e x enter");
    let renamed = format!("{name}x");
    assert_eq!(
        ui.settings::<SettingsPayeesSnapshot>()
            .selected_payee
            .as_deref(),
        Some(renamed.as_str())
    );
    ui.press("g t");

    assert_eq!(shown(&mut ui, &renamed), before);
    assert_eq!(shown(&mut ui, &name), 0);
}
