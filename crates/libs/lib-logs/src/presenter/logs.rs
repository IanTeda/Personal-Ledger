//! Settings › Logs's Presenter (issues #499–#502): the live log capture, newest first, under
//! level radios that filter it. The captured entries come through [`TracingLog`]; the Presenter
//! keeps a mirror of them and the filter over it, and tells its Router how the rows of the list
//! changed, so the Client's virtualised list only remeasures what moved. The level radios are a
//! session-only view filter that opens on the configured `log` level and never changes what is
//! captured. Clear logs is a Dialog ([`ClearLogsPresenter`]).
//!
//! The capture fills from any thread, so the Client signals [`LogsEvent::LogChanged`] when
//! entries arrive; the page pulls them in then.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use lib_core::Clock;
use lib_list_cursor::Step;
use lib_viper::dialog::{DialogKeys, dialog_keymap};
use lib_viper::keymap::{KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Choice, Hint};

use super::clear_logs::{ClearLogsOutcome, ClearLogsPresenter};
use crate::keymap::{CLEAR_LOGS, NEXT_CHOICE, PREVIOUS_CHOICE};
use crate::log::{LogLine, LogsLevel};
use crate::msg;
use crate::protocols::{LogsRouter, TracingLog};

/// How the log box scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogScroll {
    /// A line, down (`Next`, towards older entries) or up (`Prev`).
    Line(Step),
    /// A page of the box, down or up.
    Page(Step),
    /// The oldest entry.
    Oldest,
}

/// How the visible list changed on a pull, newest first: `evicted` entries left the bottom (the
/// capture's ring overflowed) and `added` arrived at the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogChange {
    pub evicted: usize,
    pub added: usize,
}

/// What the Client does to its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogListChange {
    /// Rows left the bottom and arrived at the top.
    Spliced(LogChange),
    /// A different set of rows shows (a level or a clear), `count` of them, from the newest.
    Reset(usize),
}

/// What Logs is told and the person asks of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogsEvent {
    /// `h`/`l`: the level before or after.
    Level(Step),
    /// A click on a level radio.
    ChooseLevel(LogsLevel),
    Scroll(LogScroll),
    /// `c` or the Clear logs button: asks first, since the capture is emptied for good (#502).
    ClearLogs,
    /// The capture gained entries.
    LogChanged,
    /// Clear logs was confirmed, so the capture is empty.
    Cleared,
}

/// What the Client hands Logs as it builds it.
pub struct LogsSetup {
    pub log: Arc<dyn TracingLog>,
    /// The radio the page opens on: the configured `log` level, clamped to the four offered.
    pub level: LogsLevel,
    /// What each entry's time is read in local time through, as the entry is taken in.
    pub clock: Clock,
}

/// One entry of the list: the captured line and its `[hh:mm:ss]` local time, formatted once as
/// the Presenter took it in, so drawing a row formats nothing.
#[derive(Debug)]
pub struct LogRow {
    pub line: Arc<LogLine>,
    pub time: String,
}

/// Logs as the Client draws it.
#[derive(Debug, Clone)]
pub struct LogsViewModel {
    pub levels: Vec<Choice<LogsLevel>>,
    pub level: LogsLevel,
    pub clear_label: String,
    /// The entries the filter shows, newest first.
    pub entries: Rc<Vec<Rc<LogRow>>>,
    /// Captured entries the filter hides.
    pub hidden: usize,
    /// The log box's empty state, when it shows no entry.
    pub empty: Option<String>,
    /// The page's keys, for the status line and the `?` cheat sheet.
    pub hints: Vec<Hint>,
}

/// The entries the page knows about and the filter over them.
struct Mirror {
    log: Arc<dyn TracingLog>,
    capacity: usize,
    /// Oldest first, as in the capture.
    entries: VecDeque<Rc<LogRow>>,
    /// The next `seq` to pull from the capture.
    cursor: u64,
    level: LogsLevel,
    /// The filtered entries, newest first.
    visible: Rc<Vec<Rc<LogRow>>>,
    /// What each entry's time is read in local time through; its zone is fixed for a run.
    clock: Clock,
}

impl Mirror {
    fn new(log: Arc<dyn TracingLog>, level: LogsLevel, clock: Clock) -> Self {
        let mut mirror = Self {
            capacity: log.capacity(),
            log,
            entries: VecDeque::new(),
            cursor: 0,
            level,
            visible: Rc::default(),
            clock,
        };
        mirror.pull();
        mirror
    }

    fn hidden(&self) -> usize {
        self.entries.len() - self.visible.len()
    }

    /// Takes in whatever the capture has gained since the last pull.
    fn pull(&mut self) -> LogChange {
        let new = self.log.since(self.cursor);
        let Some(last) = new.last() else {
            return LogChange::default();
        };
        self.cursor = last.seq + 1;
        let added = new.iter().filter(|e| self.level.admits(e.level)).count();
        let clock = &self.clock;
        self.entries.extend(new.into_iter().map(|line| {
            Rc::new(LogRow {
                time: line.timestamp(clock),
                line,
            })
        }));
        let mut evicted = 0;
        while self.entries.len() > self.capacity {
            if let Some(gone) = self.entries.pop_front()
                && self.level.admits(gone.line.level)
            {
                evicted += 1;
            }
        }
        self.rebuild_visible();
        LogChange { evicted, added }
    }

    fn set_level(&mut self, level: LogsLevel) {
        self.level = level;
        self.rebuild_visible();
    }

    /// The capture was emptied: forget every entry. The cursor stays, since the capture's `seq`s
    /// keep counting after a clear: an entry logged between the clear and this call is still
    /// read, where moving the cursor to `next_seq` would skip it.
    fn emptied(&mut self) {
        self.entries.clear();
        self.visible = Rc::default();
    }

    fn rebuild_visible(&mut self) {
        self.visible = Rc::new(
            self.entries
                .iter()
                .rev()
                .filter(|row| self.level.admits(row.line.level))
                .cloned()
                .collect(),
        );
    }
}

/// Settings › Logs's Presenter.
pub struct LogsPresenter {
    log: Arc<dyn TracingLog>,
    mirror: Mirror,
    keymap: Keymap<LogsEvent>,
    back_chord: String,
    dialog_keys: DialogKeys,
}

impl LogsPresenter {
    pub fn new(setup: LogsSetup, config: &KeyBindingConfig) -> Self {
        let (keymap, back_chord, dialog_keys) = Self::keys(config);
        Self {
            mirror: Mirror::new(setup.log.clone(), setup.level, setup.clock.clone()),
            log: setup.log,
            keymap,
            back_chord,
            dialog_keys,
        }
    }

    /// The page's keymap, the back chord its legend shows and the Clear logs Dialog's keys under
    /// `config`, as [`Self::new`] and [`PagePresenter::rebind`] build them.
    fn keys(config: &KeyBindingConfig) -> (Keymap<LogsEvent>, String, DialogKeys) {
        (
            crate::keymap::logs_keymap(config),
            crate::keymap::back_chord(config),
            DialogKeys::of(&dialog_keymap(config)),
        )
    }

    /// Reads `log` from now on, opening on `level`. The Client restarts its list at the top, at
    /// [`Self::visible_count`].
    pub fn configure(&mut self, log: Arc<dyn TracingLog>, level: LogsLevel) {
        self.mirror = Mirror::new(log.clone(), level, self.mirror.clock.clone());
        self.log = log;
    }

    pub fn level(&self) -> LogsLevel {
        self.mirror.level
    }

    /// What the Settings index's detail pane quotes of Logs, each a label and its value: the level
    /// radio and how many entries the log keeps, as the log says. The Client makes each a row of
    /// the pane, since this crate names nothing of the Settings frame.
    pub fn summary_rows(&self) -> Vec<(String, String)> {
        vec![
            (msg::logs_summary_level(), self.level().label()),
            (
                msg::logs_summary_entries(),
                self.mirror.capacity.to_string(),
            ),
        ]
    }

    /// How many entries the filter shows.
    pub fn visible_count(&self) -> usize {
        self.mirror.visible.len()
    }

    /// A level filters the log box at once, including what is already there, and starts it back at
    /// the newest entry.
    fn set_level(&mut self, level: LogsLevel, router: &mut dyn LogsRouter) {
        self.mirror.set_level(level);
        router.log_changed(LogListChange::Reset(self.mirror.visible.len()));
    }
}

impl Presenter for LogsPresenter {
    type Event = LogsEvent;
    type ViewModel = LogsViewModel;
    type Router<'r> = dyn LogsRouter + 'r;

    fn handle(&mut self, event: LogsEvent, router: &mut Self::Router<'_>) {
        match event {
            LogsEvent::Level(step) => {
                let level = self.mirror.level;
                if let Some(next) = lib_list_cursor::step_id(&LogsLevel::ALL, Some(level), step) {
                    self.set_level(next, router);
                }
            }
            LogsEvent::ChooseLevel(level) => self.set_level(level, router),
            LogsEvent::Scroll(scroll) => router.scroll(scroll),
            LogsEvent::ClearLogs => {
                router.open_clear_logs(ClearLogsPresenter::new(
                    self.log.clone(),
                    self.dialog_keys.clone(),
                ));
            }
            LogsEvent::LogChanged => {
                let change = self.mirror.pull();
                if change != LogChange::default() {
                    router.log_changed(LogListChange::Spliced(change));
                }
            }
            LogsEvent::Cleared => {
                self.mirror.emptied();
                router.log_changed(LogListChange::Reset(0));
            }
        }
    }

    fn view_model(&self) -> LogsViewModel {
        let mirror = &self.mirror;
        let empty = mirror.visible.is_empty().then(|| {
            if mirror.hidden() == 0 {
                msg::logs_empty()
            } else {
                msg::logs_all_hidden(
                    &mirror.level.label(),
                    i64::try_from(mirror.hidden()).unwrap_or(i64::MAX),
                )
            }
        });
        LogsViewModel {
            levels: LogsLevel::ALL
                .into_iter()
                .map(|value| Choice {
                    value,
                    label: value.label(),
                })
                .collect(),
            level: mirror.level,
            clear_label: msg::logs_clear(),
            entries: mirror.visible.clone(),
            hidden: mirror.hidden(),
            empty,
            hints: vec![
                Hint::new(
                    self.keymap.hint_chords(&[PREVIOUS_CHOICE, NEXT_CHOICE]),
                    msg::logs_hint_level(),
                ),
                Hint::new(
                    self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]),
                    msg::logs_hint_scroll(),
                ),
                Hint::new(
                    self.keymap.hint_chord(CLEAR_LOGS),
                    msg::logs_hint_clear_logs(),
                ),
                Hint::new(self.back_chord.clone(), msg::logs_hint_index()),
            ],
        }
    }
}

impl PagePresenter for LogsPresenter {
    /// What the Clear logs Dialog lands with.
    type Outcome = ClearLogsOutcome;

    /// A confirmed Clear logs empties the mirror; a cancelled one leaves it.
    fn dialog_closed(outcome: Option<ClearLogsOutcome>) -> Option<LogsEvent> {
        outcome.map(|ClearLogsOutcome::Cleared| LogsEvent::Cleared)
    }

    fn keymap(&self) -> &Keymap<LogsEvent> {
        &self.keymap
    }

    /// The keymap, the `back` chord and the keys its Clear logs Dialog hints.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        (self.keymap, self.back_chord, self.dialog_keys) = Self::keys(keys);
    }
}

#[cfg(test)]
mod tests {
    use lib_toast::{Notice, Notify};
    use lib_viper::keymap::KeyBindingConfig;

    use super::*;
    use crate::fake::InMemoryTracingLog;
    use crate::log::LogLevel;

    #[derive(Default)]
    struct Recording {
        scrolls: Vec<LogScroll>,
        changes: Vec<LogListChange>,
        dialogs: usize,
    }

    impl Notify for Recording {
        fn notify(&mut self, _notice: Notice) {}
    }

    impl LogsRouter for Recording {
        fn scroll(&mut self, scroll: LogScroll) {
            self.scrolls.push(scroll);
        }

        fn log_changed(&mut self, change: LogListChange) {
            self.changes.push(change);
        }

        fn open_clear_logs(&mut self, _dialog: ClearLogsPresenter) {
            self.dialogs += 1;
        }
    }

    fn presenter(log: &Arc<InMemoryTracingLog>, level: LogsLevel) -> LogsPresenter {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        LogsPresenter::new(
            LogsSetup {
                log: log.clone(),
                level,
                clock: Clock::fixed(lib_core::Date::ymd(2026, 9, 28)),
            },
            &KeyBindingConfig::default(),
        )
    }

    #[test]
    fn tracing_summarises_its_level_and_the_entries_kept() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        let log = Arc::new(InMemoryTracingLog::new(8));

        let rows = presenter(&log, LogsLevel::Info).summary_rows();

        let pairs: Vec<_> = rows
            .iter()
            .map(|(label, value)| (label.as_str(), value.as_str()))
            .collect();
        assert_eq!(pairs, [("Log level", "info"), ("Entries kept", "8")]);
    }

    fn messages(presenter: &LogsPresenter) -> Vec<String> {
        presenter
            .view_model()
            .entries
            .iter()
            .map(|row| row.line.message.clone())
            .collect()
    }

    /// A capture holding the one line it is given.
    struct OneLine(Arc<LogLine>);

    impl TracingLog for OneLine {
        fn capacity(&self) -> usize {
            8
        }

        fn since(&self, from: u64) -> Vec<Arc<LogLine>> {
            (self.0.seq >= from)
                .then(|| self.0.clone())
                .into_iter()
                .collect()
        }

        fn next_seq(&self) -> u64 {
            self.0.seq + 1
        }

        fn clear(&self) {}
    }

    #[test]
    fn each_entry_carries_its_local_time_read_through_the_clock() {
        let line = Arc::new(LogLine {
            seq: 0,
            time: lib_core::Timestamp::at(
                lib_core::Date::ymd(2026, 9, 28),
                lib_core::TimeOfDay::hms(15, 4, 5),
            ),
            level: LogLevel::Info,
            target: "bin_desktop::shell".to_string(),
            message: "first".to_string(),
            fields: Vec::new(),
        });
        let now = line.time;
        let presenter = LogsPresenter::new(
            LogsSetup {
                log: Arc::new(OneLine(line)),
                level: LogsLevel::Info,
                // 15:04:05 UTC is 01:04:05 the next morning ten hours east.
                clock: Clock::east_of_utc(move || now, 10),
            },
            &KeyBindingConfig::default(),
        );

        assert_eq!(presenter.view_model().entries[0].time, "[01:04:05]");
    }

    #[test]
    fn it_opens_on_the_level_with_what_is_captured_newest_first() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        log.push(LogLevel::Info, "bin_desktop::shell", "first");
        log.push(LogLevel::Debug, "bin_desktop::shell", "noise");
        log.push(LogLevel::Warn, "bin_desktop::shell", "second");

        let presenter = presenter(&log, LogsLevel::Info);

        assert_eq!(presenter.level(), LogsLevel::Info);
        assert_eq!(messages(&presenter), ["second", "first"]);
        assert_eq!(presenter.view_model().hidden, 1);
    }

    #[test]
    fn a_level_filters_at_once_and_resets_the_list() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        log.push(LogLevel::Debug, "bin_desktop::shell", "noise");
        log.push(LogLevel::Error, "bin_desktop::shell", "failed");
        let mut presenter = presenter(&log, LogsLevel::Warn);
        let mut router = Recording::default();
        assert_eq!(messages(&presenter), ["failed"]);

        presenter.handle(LogsEvent::ChooseLevel(LogsLevel::Debug), &mut router);

        assert_eq!(messages(&presenter), ["failed", "noise"]);
        assert_eq!(router.changes, [LogListChange::Reset(2)]);
        assert_eq!(log.since(0).len(), 2, "the capture is untouched");
    }

    #[test]
    fn the_level_keys_step_and_stop_at_either_end() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();

        for step in [Step::Next, Step::Next, Step::Next] {
            presenter.handle(LogsEvent::Level(step), &mut router);
        }
        assert_eq!(presenter.level(), LogsLevel::Debug);

        for _ in 0..5 {
            presenter.handle(LogsEvent::Level(Step::Prev), &mut router);
        }
        assert_eq!(presenter.level(), LogsLevel::Error);
    }

    #[test]
    fn log_changed_reports_only_visible_additions() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let mut presenter = presenter(&log, LogsLevel::Warn);
        let mut router = Recording::default();
        log.push(LogLevel::Warn, "bin_desktop::shell", "a");
        log.push(LogLevel::Debug, "bin_desktop::shell", "b");

        presenter.handle(LogsEvent::LogChanged, &mut router);
        presenter.handle(LogsEvent::LogChanged, &mut router);

        assert_eq!(
            router.changes,
            [LogListChange::Spliced(LogChange {
                evicted: 0,
                added: 1
            })]
        );
        assert_eq!(messages(&presenter), ["a"]);
    }

    #[test]
    fn log_changed_drops_the_oldest_past_capacity() {
        let log = Arc::new(InMemoryTracingLog::new(2));
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();
        log.push(LogLevel::Info, "bin_desktop::shell", "a");
        presenter.handle(LogsEvent::LogChanged, &mut router);
        log.push(LogLevel::Info, "bin_desktop::shell", "b");
        log.push(LogLevel::Info, "bin_desktop::shell", "c");
        presenter.handle(LogsEvent::LogChanged, &mut router);

        assert_eq!(
            router.changes.last(),
            Some(&LogListChange::Spliced(LogChange {
                evicted: 1,
                added: 2
            }))
        );
        assert_eq!(messages(&presenter), ["c", "b"]);
    }

    #[test]
    fn cleared_empties_the_mirror_and_later_entries_still_arrive() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        log.push(LogLevel::Info, "bin_desktop::shell", "old");
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();

        log.clear();
        presenter.handle(LogsEvent::Cleared, &mut router);
        assert!(messages(&presenter).is_empty());
        assert_eq!(presenter.view_model().hidden, 0);
        assert_eq!(router.changes, [LogListChange::Reset(0)]);

        log.push(LogLevel::Info, "bin_desktop::shell", "new");
        presenter.handle(LogsEvent::LogChanged, &mut router);
        assert_eq!(messages(&presenter), ["new"]);
    }

    #[test]
    fn an_entry_logged_between_the_clear_and_cleared_still_arrives() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        log.push(LogLevel::Info, "bin_desktop::shell", "old");
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();

        log.clear();
        log.push(LogLevel::Info, "lib_database::writer", "between");
        presenter.handle(LogsEvent::Cleared, &mut router);
        presenter.handle(LogsEvent::LogChanged, &mut router);

        assert_eq!(messages(&presenter), ["between"]);
    }

    #[test]
    fn clear_logs_asks_the_router_for_its_dialog() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();

        presenter.handle(LogsEvent::ClearLogs, &mut router);

        assert_eq!(router.dialogs, 1);
        assert_eq!(log.since(0).len(), 0);
    }

    #[test]
    fn scrolling_goes_to_the_router() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let mut presenter = presenter(&log, LogsLevel::Info);
        let mut router = Recording::default();

        presenter.handle(LogsEvent::Scroll(LogScroll::Oldest), &mut router);

        assert_eq!(router.scrolls, [LogScroll::Oldest]);
    }

    #[test]
    fn the_empty_states_say_why() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let mut presenter = presenter(&log, LogsLevel::Error);
        assert_eq!(
            presenter.view_model().empty.as_deref(),
            Some("No log entries yet.")
        );

        log.push(LogLevel::Debug, "bin_desktop::shell", "noise");
        presenter.handle(LogsEvent::LogChanged, &mut Recording::default());
        assert_eq!(
            presenter.view_model().empty.as_deref(),
            Some("No entries at error or above. Choose a lower level to see 1 hidden entry.")
        );
    }

    #[test]
    fn the_legend_follows_the_keymap() {
        let log = Arc::new(InMemoryTracingLog::new(8));
        let hints = presenter(&log, LogsLevel::Info).view_model().hints;
        let shown: Vec<(&str, &str)> = hints
            .iter()
            .map(|hint| (hint.chord.as_str(), hint.action.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("h/l", "level"),
                ("j/k", "scroll"),
                ("c", "clear logs"),
                ("esc", "index"),
            ]
        );
    }
}
