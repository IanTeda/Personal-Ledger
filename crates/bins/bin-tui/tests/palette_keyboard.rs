//! Keyboard tests for the command palette (#1596): `:` opens `lib-shell`'s palette over the shared
//! keymaps, listing the whole Command set in its groups, and the TUI only draws its view model.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

mod common;

use bin_tui::event::Event;
use common::{cold_shell, press, run_command, screen, shell, type_text};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The palette's prompt row: the line holding `:` and the caret.
fn prompt(frame: &str) -> String {
    frame
        .lines()
        .find(|line| line.contains('\u{258c}'))
        .unwrap_or_default()
        .to_string()
}

#[test]
fn colon_opens_the_palette_with_every_command_under_its_group() {
    let mut shell = shell();

    press(&mut shell, ":");
    let frame = screen(&mut shell);

    assert!(frame.contains("COMMAND"), "{frame}");
    assert!(
        frame.contains("LEDGER"),
        "the first group's header:\n{frame}"
    );
    assert!(frame.contains(":open [path]"), "{frame}");
    assert!(frame.contains(":exit"), "{frame}");
    assert!(frame.contains("more below"), "{frame}");
}

#[test]
fn typing_filters_the_rows_and_drops_the_headers() {
    let mut shell = shell();

    press(&mut shell, ":");
    type_text(&mut shell, "units set");
    let frame = screen(&mut shell);

    assert!(frame.contains(":units set-base [unit]"), "{frame}");
    assert!(frame.contains(":units set-price [unit]"), "{frame}");
    assert!(!frame.contains("LEDGER"), "{frame}");
    assert!(!frame.contains(":exit"), "{frame}");
}

#[test]
fn an_unavailable_row_says_why_and_enter_on_it_does_nothing() {
    let mut shell = cold_shell(None);

    press(&mut shell, ":");
    type_text(&mut shell, "close");
    let frame = screen(&mut shell);
    assert!(frame.contains("unavailable — No Ledger open"), "{frame}");

    press(&mut shell, "Enter");
    let frame = screen(&mut shell);
    assert!(
        frame.contains("COMMAND"),
        "the palette stays open:\n{frame}"
    );
    assert!(frame.contains(":close"), "{frame}");
}

#[test]
fn a_command_the_tui_has_not_built_is_unavailable_and_shows_where_it_will_be() {
    let mut shell = shell();

    press(&mut shell, ":");
    type_text(&mut shell, "logs clear");
    let frame = screen(&mut shell);
    assert!(frame.contains("unavailable — not yet built"), "{frame}");

    press(&mut shell, "Enter");
    let frame = screen(&mut shell);
    assert!(
        frame.contains(":logs clear"),
        "the Dialog's title:\n{frame}"
    );
    assert!(frame.contains("not built yet"), "{frame}");

    press(&mut shell, "Esc");
    assert!(!screen(&mut shell).contains("not built yet"));
}

#[test]
fn tab_completes_the_selected_command() {
    let mut shell = shell();

    press(&mut shell, ":");
    type_text(&mut shell, "toasts te");
    press(&mut shell, "Tab");

    let frame = screen(&mut shell);
    assert!(
        prompt(&frame).contains(":toasts test\u{258c}"),
        "{}",
        prompt(&frame)
    );
}

#[test]
fn ctrl_r_recalls_the_commands_run_newest_first() {
    let mut shell = shell();
    run_command(&mut shell, "help");
    run_command(&mut shell, "settings about");

    press(&mut shell, ":");
    let ctrl_r = Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    shell.handle_event(ctrl_r.clone());
    assert!(prompt(&screen(&mut shell)).contains(":settings about\u{258c}"));

    shell.handle_event(ctrl_r);
    assert!(prompt(&screen(&mut shell)).contains(":help\u{258c}"));
}

#[test]
fn a_hosted_command_runs_from_the_palette() {
    let mut shell = shell();

    run_command(&mut shell, "settings general");

    let frame = screen(&mut shell);
    assert!(frame.contains("Settings › General"), "{frame}");
    assert!(!frame.contains("COMMAND"), "{frame}");
}

#[test]
fn the_scroll_bar_draws_only_while_the_list_overflows() {
    let mut shell = shell();

    press(&mut shell, ":");
    assert!(
        screen(&mut shell).contains('\u{2590}'),
        "the thumb at rest, over the whole set"
    );

    type_text(&mut shell, "toasts te");
    let frame = screen(&mut shell);
    assert!(!frame.contains('\u{2590}'), "{frame}");
    assert!(!frame.contains("more below"), "{frame}");
}
