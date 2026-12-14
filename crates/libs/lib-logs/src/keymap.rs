//! Settings › Logs's default keys, built on `lib_viper`'s [`Keymap`]: `h`/`l` step the level,
//! `j`/`k` and `J`/`K` scroll the log box, `G` reaches its oldest entry and `c` opens Clear logs.
//! A page's keys are offered before the Settings frame's, so its `h`/`l` win over the frame's `h`.
//!
//! The level keys keep the names the This device pages' choice keys have in `lib-settings`
//! (`settings.previous_choice`, …), and every command keeps its `settings.` name, so one
//! `[keybindings]` override still moves them all, as it did before Logs left `lib-settings`.

use lib_list_cursor::Step;
use lib_viper::dialog::dialog_keymap;
use lib_viper::keymap::{
    ARROW_DOWN, ARROW_UP, BACK, Binding, KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP,
};

use crate::msg;
use crate::presenter::{LogScroll, LogsEvent};

/// The level before, as on a This device page's focused control.
pub const PREVIOUS_CHOICE: &str = "settings.previous_choice";
/// The level after.
pub const NEXT_CHOICE: &str = "settings.next_choice";
/// The level before, on the left arrow.
pub const CHOICE_LEFT: &str = "settings.choice_left";
/// The level after, on the right arrow.
pub const CHOICE_RIGHT: &str = "settings.choice_right";

/// On Settings › Logs, a page of the log box down.
pub const PAGE_DOWN: &str = "settings.log_page_down";
/// On Settings › Logs, a page of the log box up.
pub const PAGE_UP: &str = "settings.log_page_up";
/// On Settings › Logs, the log box's oldest entry.
pub const OLDEST: &str = "settings.log_oldest";
/// On Settings › Logs, Clear logs.
pub const CLEAR_LOGS: &str = "settings.clear_logs";

/// Settings › Logs's commands, with today's keys: `h`/`l` the level, `j`/`k` a line, `J`/`K` a
/// page, `G` the oldest entry and `c` Clear logs, which the palette lists as `logs clear`.
pub const LOGS_BINDINGS: &[Binding<LogsEvent>] = &[
    Binding::hidden(PREVIOUS_CHOICE, "h", LogsEvent::Level(Step::Prev)),
    Binding::hidden(NEXT_CHOICE, "l", LogsEvent::Level(Step::Next)),
    Binding::hidden(CHOICE_LEFT, "left", LogsEvent::Level(Step::Prev)),
    Binding::hidden(CHOICE_RIGHT, "right", LogsEvent::Level(Step::Next)),
    Binding::hidden(
        MOVE_DOWN,
        "j",
        LogsEvent::Scroll(LogScroll::Line(Step::Next)),
    ),
    Binding::hidden(MOVE_UP, "k", LogsEvent::Scroll(LogScroll::Line(Step::Prev))),
    Binding::hidden(
        ARROW_DOWN,
        "down",
        LogsEvent::Scroll(LogScroll::Line(Step::Next)),
    ),
    Binding::hidden(
        ARROW_UP,
        "up",
        LogsEvent::Scroll(LogScroll::Line(Step::Prev)),
    ),
    Binding::hidden(
        PAGE_DOWN,
        "J",
        LogsEvent::Scroll(LogScroll::Page(Step::Next)),
    ),
    Binding::hidden(PAGE_UP, "K", LogsEvent::Scroll(LogScroll::Page(Step::Prev))),
    Binding::hidden(OLDEST, "G", LogsEvent::Scroll(LogScroll::Oldest)),
    Binding::listed(
        CLEAR_LOGS,
        "c",
        LogsEvent::ClearLogs,
        "logs clear",
        msg::logs_command_clear,
    ),
];

/// Settings › Logs's keymap under `config`'s overrides.
pub fn logs_keymap(config: &KeyBindingConfig) -> Keymap<LogsEvent> {
    Keymap::new(LOGS_BINDINGS, config)
}

/// The chord of the Shell's `back` under `config`, which the page's legend shows. `back` is one
/// command name the Shell's keymap and the Dialog keymap share, so it is read from the Dialog
/// keymap, as the Settings frame reads it.
pub fn back_chord(config: &KeyBindingConfig) -> String {
    dialog_keymap(config).hint_chord(BACK).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracing_defaults_are_todays_keys() {
        let keymap = logs_keymap(&KeyBindingConfig::default());

        for (chord, event) in [
            ("h", LogsEvent::Level(Step::Prev)),
            ("left", LogsEvent::Level(Step::Prev)),
            ("l", LogsEvent::Level(Step::Next)),
            ("right", LogsEvent::Level(Step::Next)),
            ("j", LogsEvent::Scroll(LogScroll::Line(Step::Next))),
            ("up", LogsEvent::Scroll(LogScroll::Line(Step::Prev))),
            ("J", LogsEvent::Scroll(LogScroll::Page(Step::Next))),
            ("K", LogsEvent::Scroll(LogScroll::Page(Step::Prev))),
            ("G", LogsEvent::Scroll(LogScroll::Oldest)),
            ("c", LogsEvent::ClearLogs),
        ] {
            assert_eq!(keymap.event(chord), Some(event), "{chord}");
        }
        assert_eq!(
            keymap
                .listed()
                .map(|listed| listed.name)
                .collect::<Vec<_>>(),
            ["logs clear"]
        );
    }
}
