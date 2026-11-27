//! The command palette's Presenter (#1063): the `:` window listing every Command, held by the
//! Shell's Presenter. It holds the input, the selection, matching and ranking, the group-headed
//! resting list, completion and the history with its walk. The history outlives each palette
//! session, so the Presenter lives as long as the Shell and only the session opens and closes.
//!
//! The Client hands the Presenter one [`PaletteEntry`] per Command, its effect included, rebuilt
//! when `[keybindings]` change, and the Presenter returns the one chosen on select ([`PaletteRun`]).
//! The Shell's Presenter runs it: its own effects itself, and a Client's ([`PaletteEffect::Client`])
//! through the root Router, since the registry names the Client's pages and modules, which the
//! Shell may not depend on.
//!
//! Its keys are the Dialog keymap's, though the palette is not a Dialog: select next and previous
//! move the selection, next field completes the selected name, select runs it and back closes.
//! [`HISTORY_BACK`] is the one key of its own. A Dialog command the palette has no use for (submit,
//! previous field) does nothing, and a key neither binds is no key of the palette's.
//!
//! The input is a single-line [`TextField`] (ADR-0063): the Client sends it typing, the clipboard,
//! the caret and word keys and the mouse as [`TextEdit`]s ([`PalettePresenter::edit`]), a list
//! step's letter included, before it offers the palette the key.

use std::ops::Range;

use lib_core::configuration::KeyBindingConfig;
use lib_viper::keymap::{BACK, Binding, Keymap, NEXT_FIELD, SELECT, SELECT_NEXT, SELECT_PREVIOUS};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::TextFieldView;

use crate::dialog::DialogCommand;
use crate::explorer::ExplorerMode;
use crate::keymap::ShellCommand;
use crate::navigation::Noun;

/// Walks back through the Commands run before, newest first.
pub const HISTORY_BACK: &str = "history_back";

/// A key the palette binds beside the Dialog keymap's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    HistoryBack,
}

/// The palette's own commands with their default keys.
pub const PALETTE_BINDINGS: &[Binding<PaletteCommand>] = &[Binding::hidden(
    HISTORY_BACK,
    "ctrl+r",
    PaletteCommand::HistoryBack,
)];

/// The palette's own keymap under `config`'s overrides.
pub fn palette_keymap(config: &KeyBindingConfig) -> Keymap<PaletteCommand> {
    Keymap::new(PALETTE_BINDINGS, config)
}

/// One Command the palette lists, as the Client hands it over.
#[derive(Debug, Clone)]
pub struct PaletteEntry<E> {
    /// The Command as typed: a stable English id, never translated.
    pub name: &'static str,
    /// The description Message, resolved in the Locale in effect when drawn.
    pub description: fn() -> String,
    /// The resting list's group the Command sits under, as its header reads. The Client hands the
    /// entries over grouped, in the order the resting list shows them.
    pub group: String,
    /// The key it is bound to now, `None` while unbound.
    pub key: Option<String>,
    /// Whether text typed after the name is an argument (`accounts delete Home Loan`) rather than
    /// more of the query.
    pub takes_argument: bool,
    pub effect: E,
}

/// One row of the palette's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteRow {
    /// A group's header, at rest only.
    Header(String),
    Entry(PaletteEntryRow),
}

/// A Command's row as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntryRow {
    pub name: &'static str,
    /// The part of `name` the query matched, picked out as drawn; `None` at rest.
    pub matched: Option<Range<usize>>,
    /// The key column: the live key, or an em dash while unbound.
    pub key: String,
    pub description: String,
    pub selected: bool,
}

/// The footer's keys, each as bound now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteKeys {
    /// Select previous and next, which step the selection.
    pub step_previous: String,
    pub step_next: String,
    pub complete: String,
    pub run: String,
    pub history: String,
    pub close: String,
}

/// What the palette draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteViewModel {
    /// The input, with its caret and selection.
    pub input: TextFieldView,
    pub rows: Vec<PaletteRow>,
    /// The selected entry's index in `rows`, for the Client to keep it scrolled into view.
    pub selected_row: Option<usize>,
    /// How many Commands the input matches, of `total`.
    pub match_count: usize,
    pub total: usize,
    pub keys: PaletteKeys,
}

/// Where a Client's Command acts: a Noun, or a Settings page `P`, which the Shell shows before the
/// Router acts there, as the Command's key would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination<P> {
    Noun(Noun),
    Settings(P),
}

/// What a palette Command does, as the Shell's Presenter runs it. The Shell runs its own; a
/// Client's goes to the root Router ([`crate::ShellRouter::run_effect`]) once the Shell has shown
/// its destination. `P` is the Client's Settings page and `E` its own effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteEffect<P, E> {
    /// A Command the global keymap lists: runs as its key does.
    Shell(ShellCommand),
    /// `:open` or `:new`: the file explorer.
    OpenExplorer(ExplorerMode),
    /// `:dismiss`: removes the newest Toast.
    DismissNewestToast,
    /// `:close`: closes the Open Ledger and lands on the Dashboard with no history.
    CloseLedger,
    /// The Client's own. `needs_ledger` refuses it with no Ledger open.
    Client {
        destination: Option<Destination<P>>,
        needs_ledger: bool,
        effect: E,
    },
}

impl<P, E> PaletteEffect<P, E> {
    /// Whether the Command is refused with no Ledger open. A jump's refusal is the jump's own.
    pub fn needs_ledger(&self) -> bool {
        match self {
            Self::CloseLedger => true,
            Self::Client { needs_ledger, .. } => *needs_ledger,
            Self::Shell(_) | Self::OpenExplorer(_) | Self::DismissNewestToast => false,
        }
    }
}

/// A Command chosen on select, for the Client to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRun<E> {
    pub name: &'static str,
    pub effect: E,
    /// The text typed after a Command that takes an argument, trimmed; empty for any other.
    pub argument: String,
}

/// What a key did to the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteOutcome<E> {
    /// Nothing changed.
    Ignored,
    /// The input or the selection changed.
    Changed,
    /// The palette closed and left Command mode: back, or select with nothing matching.
    Closed,
    /// Select on a match: the palette closed, still in Command mode, for the Client to run the
    /// effect, which leaves the mode as it decides (the file explorer stays in it).
    Run(PaletteRun<E>),
}

/// One opening of the palette.
#[derive(Debug)]
struct Session {
    input: TextField,
    /// Index into the matches, clamped there.
    selected: usize,
    /// How far the history walk has gone, `None` before its first step. Any edit changing the
    /// text resets it.
    history_cursor: Option<usize>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            input: TextField::single_line(""),
            selected: 0,
            history_cursor: None,
        }
    }
}

/// The palette's Presenter.
#[derive(Debug)]
pub struct PalettePresenter<E> {
    entries: Vec<PaletteEntry<E>>,
    /// The Commands run, as typed, newest first, each once.
    history: Vec<String>,
    session: Option<Session>,
}

impl<E> Default for PalettePresenter<E> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            history: Vec::new(),
            session: None,
        }
    }
}

impl<E: Clone> PalettePresenter<E> {
    /// Lists `entries` from now on, as `[keybindings]` binds them.
    pub fn set_entries(&mut self, entries: Vec<PaletteEntry<E>>) {
        self.entries = entries;
        if let Some(session) = self.session.as_mut() {
            session.selected = 0;
        }
    }

    /// Opens a fresh session: an empty input, the first Command selected.
    pub fn open(&mut self) {
        self.session = Some(Session::default());
    }

    pub fn close(&mut self) {
        self.session = None;
    }

    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// The Commands run, as typed, newest first.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// The input typed so far, `None` while closed.
    pub fn input(&self) -> Option<&str> {
        self.session.as_ref().map(|session| session.input.text())
    }

    /// The input as its text field draws it, `None` while closed. It has no label or placeholder
    /// of its own: the Client draws the palette's `:` beside it.
    pub fn text_field(&self) -> Option<TextFieldView> {
        self.session
            .as_ref()
            .map(|session| session.input.view(String::new(), String::new(), true))
    }

    /// One edit to the input: typing, the clipboard, the caret and word keys, the mouse. Only an
    /// edit that changes the text puts the selection back on the first match and ends a history
    /// walk; a caret move or a selection leaves the selected Command where it is.
    pub fn edit(&mut self, edit: TextEdit) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        let before = session.input.text().to_owned();
        session.input.edit(edit);
        if session.input.text() != before {
            session.selected = 0;
            session.history_cursor = None;
        }
        PaletteOutcome::Changed
    }

    /// Resolves `chord` through the palette's keymap, then the Dialog keymap. A key neither binds,
    /// a list step's letter included, is not the palette's: the Client types it into the input
    /// ([`Self::edit`]).
    pub fn key(
        &mut self,
        chord: &str,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
    ) -> PaletteOutcome<E> {
        if self.session.is_none() {
            return PaletteOutcome::Ignored;
        }
        if keymap.event(chord) == Some(PaletteCommand::HistoryBack) {
            return self.history_back();
        }
        match dialog_keymap.event(chord) {
            Some(DialogCommand::Back) => {
                self.close();
                PaletteOutcome::Closed
            }
            Some(DialogCommand::Select) => self.select(),
            Some(DialogCommand::SelectNext) => self.move_selection(1),
            Some(DialogCommand::SelectPrevious) => self.move_selection(-1),
            Some(DialogCommand::NextField) => self.complete(),
            _ => PaletteOutcome::Ignored,
        }
    }

    /// What the palette draws, `None` while closed. `keymap` and `dialog_keymap` word the footer.
    pub fn view_model(
        &self,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
    ) -> Option<PaletteViewModel> {
        let session = self.session.as_ref()?;
        let input = session.input.text();
        let matches = self.matches(input);
        let selected = session.selected.min(matches.len().saturating_sub(1));
        let query = self.split(input).0.to_lowercase();
        let at_rest = input.is_empty();

        let mut rows = Vec::with_capacity(matches.len() * 2);
        let mut selected_row = None;
        let mut last_group: Option<&str> = None;
        for (index, entry) in matches.iter().enumerate() {
            if at_rest && last_group != Some(entry.group.as_str()) {
                rows.push(PaletteRow::Header(entry.group.clone()));
                last_group = Some(entry.group.as_str());
            }
            if index == selected {
                selected_row = Some(rows.len());
            }
            rows.push(PaletteRow::Entry(PaletteEntryRow {
                name: entry.name,
                matched: matched(entry.name, &query),
                key: entry.key.clone().unwrap_or_else(|| "\u{2014}".to_string()),
                description: (entry.description)(),
                selected: index == selected,
            }));
        }

        let chord = |command| dialog_keymap.hint_chord(command).to_string();
        Some(PaletteViewModel {
            input: session.input.view(String::new(), String::new(), true),
            match_count: matches.len(),
            total: self.entries.len(),
            rows,
            selected_row,
            keys: PaletteKeys {
                step_previous: chord(SELECT_PREVIOUS),
                step_next: chord(SELECT_NEXT),
                complete: chord(NEXT_FIELD),
                run: chord(SELECT),
                history: keymap.hint_chord(HISTORY_BACK).to_string(),
                close: chord(BACK),
            },
        })
    }

    /// Splits `input` into the query and its argument: when it starts with the full name of a
    /// Command that takes an argument (case-insensitively, then a space or the end), that name is
    /// the query and the rest, trimmed, the argument. The longest such name wins; any other input
    /// is all query.
    fn split<'a>(&self, input: &'a str) -> (&'a str, &'a str) {
        let best = self
            .entries
            .iter()
            .filter(|entry| entry.takes_argument)
            .map(|entry| entry.name)
            .filter(|name| {
                input
                    .get(..name.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(name))
                    && input[name.len()..]
                        .chars()
                        .next()
                        .is_none_or(|next| next == ' ')
            })
            .max_by_key(|name| name.len());
        match best {
            Some(name) => (&input[..name.len()], input[name.len()..].trim()),
            None => (input, ""),
        }
    }

    /// Every entry matching `input`'s query case-insensitively, against its name, description or
    /// group, ranked by [`rank`]; ties keep the entries' order.
    fn matches(&self, input: &str) -> Vec<&PaletteEntry<E>> {
        let needle = self.split(input).0.to_lowercase();
        let mut matches: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || entry.name.to_lowercase().contains(&needle)
                    || (entry.description)().to_lowercase().contains(&needle)
                    || entry.group.to_lowercase().contains(&needle)
            })
            .collect();
        matches.sort_by_key(|entry| rank(entry, &needle));
        matches
    }

    /// The argument typed after the input's Command, trimmed; empty while closed or for none.
    fn argument(&self) -> String {
        self.input()
            .map(|input| self.split(input).1.to_string())
            .unwrap_or_default()
    }

    fn selected(&self) -> Option<&PaletteEntry<E>> {
        let session = self.session.as_ref()?;
        self.matches(session.input.text())
            .get(session.selected)
            .copied()
    }

    /// Replaces the input, the caret at its end and nothing selected, putting the selection back
    /// on the first match and ending a history walk.
    fn replace_input(&mut self, text: String) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        session.input.set_text(text);
        session.selected = 0;
        session.history_cursor = None;
        PaletteOutcome::Changed
    }

    /// Moves the selection `by` rows, clamped to the matches.
    fn move_selection(&mut self, by: isize) -> PaletteOutcome<E> {
        let count = self
            .session
            .as_ref()
            .map_or(0, |session| self.matches(session.input.text()).len());
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        let last = count.saturating_sub(1);
        session.selected = session.selected.saturating_add_signed(by).min(last);
        PaletteOutcome::Changed
    }

    /// Fills the input with the selected Command's name, with a trailing space and any argument
    /// already typed for one taking an argument. Nothing with nothing selected.
    fn complete(&mut self) -> PaletteOutcome<E> {
        let Some((name, takes_argument)) = self
            .selected()
            .map(|entry| (entry.name, entry.takes_argument))
        else {
            return PaletteOutcome::Ignored;
        };
        let argument = self.argument();
        let mut input = name.to_string();
        if takes_argument {
            input.push(' ');
            input.push_str(&argument);
        }
        self.replace_input(input)
    }

    /// Recalls the next older Command run into the input: the newest first, clamped at the oldest.
    fn history_back(&mut self) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        if self.history.is_empty() {
            return PaletteOutcome::Ignored;
        }
        let next = session
            .history_cursor
            .map_or(0, |index| (index + 1).min(self.history.len() - 1));
        session.history_cursor = Some(next);
        session.input.set_text(self.history[next].clone());
        session.selected = 0;
        PaletteOutcome::Changed
    }

    /// Closes the palette, returning the selected Command to run and recording it in the history
    /// as typed, argument and all. With nothing matching it just closes.
    fn select(&mut self) -> PaletteOutcome<E> {
        let chosen = self
            .selected()
            .map(|entry| (entry.name, entry.effect.clone()));
        let argument = self.argument();
        self.close();
        let Some((name, effect)) = chosen else {
            return PaletteOutcome::Closed;
        };
        let typed = if argument.is_empty() {
            name.to_string()
        } else {
            format!("{name} {argument}")
        };
        self.history.retain(|entry| *entry != typed);
        self.history.insert(0, typed);
        PaletteOutcome::Run(PaletteRun {
            name,
            effect,
            argument,
        })
    }
}

/// Ranks `entry` against a lowercased, possibly empty `needle`: `0` for a name starting with it
/// (every entry at rest, so the entries' order wins), `1` for the needle anywhere in the name or
/// the group, `2` for a match in the description alone.
fn rank<E>(entry: &PaletteEntry<E>, needle: &str) -> u8 {
    let name = entry.name.to_lowercase();
    if needle.is_empty() || name.starts_with(needle) {
        0
    } else if name.contains(needle) || entry.group.to_lowercase().contains(needle) {
        1
    } else {
        2
    }
}

/// The first case-insensitive occurrence of `needle` in `name`; `None` for an empty needle.
fn matched(name: &str, needle: &str) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let start = name.to_lowercase().find(needle)?;
    Some(start..start + needle.len())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use lib_core::Clock;

    use super::*;
    use crate::fake::{RecordingRouter, Routed};
    use crate::nav::{InputMode, NavState};
    use crate::presenter::ShellPresenter;

    /// What a test Command does: its name.
    type Shell = ShellPresenter<(), &'static str, &'static str>;

    fn entry(
        name: &'static str,
        group: &str,
        description: fn() -> String,
        takes_argument: bool,
    ) -> PaletteEntry<PaletteEffect<(), &'static str>> {
        PaletteEntry {
            name,
            description,
            group: group.to_string(),
            key: None,
            takes_argument,
            effect: PaletteEffect::Client {
                destination: None,
                needs_ledger: false,
                effect: name,
            },
        }
    }

    fn plain() -> String {
        "goes somewhere".to_string()
    }

    fn preferences() -> String {
        "the ledger preferences".to_string()
    }

    /// A registry in the Client's shape: grouped under headers, a noun before its verbs.
    fn entries() -> Vec<PaletteEntry<PaletteEffect<(), &'static str>>> {
        let mut dashboard = entry("dashboard", "Dashboard", plain, false);
        dashboard.key = Some("g d".to_string());
        vec![
            dashboard,
            entry("accounts", "Accounts", plain, false),
            entry("accounts new", "Accounts", plain, true),
            entry("accounts edit", "Accounts", plain, true),
            entry("accounts delete", "Accounts", plain, true),
            entry("budgets", "Budgets", plain, false),
            entry("budgets new", "Budgets", plain, false),
            entry("open", "Ledger", plain, false),
            entry("close", "Ledger", plain, false),
            entry("reports", "Reports", plain, false),
            entry("settings", "Settings", preferences, false),
            entry("transactions reports", "Transactions", plain, false),
        ]
    }

    fn shell() -> Shell {
        shell_under(&KeyBindingConfig::default())
    }

    fn shell_under(config: &KeyBindingConfig) -> Shell {
        let date = NaiveDate::from_ymd_opt(2026, 9, 19).expect("a real date");
        let mut shell = ShellPresenter::new(Clock::fixed(date), NavState::new());
        shell.set_keymap(config);
        shell.set_palette_entries(entries());
        shell
    }

    /// Presses each space-separated chord as a Client routes it: a caret key is the input's
    /// edit, any other is offered to the palette, and one it doesn't take that types a character
    /// types it. Returns what the last did to the palette, read back from what the Shell ran: a
    /// Command it ran through the Router, or else whether the palette changed and is still open.
    fn press(shell: &mut Shell, chords: &str) -> PaletteOutcome<&'static str> {
        let mut outcome = PaletteOutcome::Ignored;
        for chord in chords.split(' ') {
            let typed = match chord {
                "space" => Some(' '),
                _ if chord.chars().count() == 1 => chord.chars().next(),
                _ => None,
            };
            let caret = match chord {
                "backspace" => Some(TextEdit::Backspace),
                "left" => Some(TextEdit::Left { extend: false }),
                "right" => Some(TextEdit::Right { extend: false }),
                _ => None,
            };
            let mut router = RecordingRouter::default();
            let changed = match caret {
                Some(edit) => shell.text_edit(edit, &mut router),
                None => {
                    shell.palette_key(chord, &mut router)
                        || typed
                            .is_some_and(|ch| shell.text_edit(TextEdit::Insert(ch), &mut router))
                }
            };
            outcome = match router.routed.pop() {
                Some(Routed::RanEffect(run)) => PaletteOutcome::Run(run),
                _ if !changed => PaletteOutcome::Ignored,
                _ if !shell.palette_open() => PaletteOutcome::Closed,
                _ => PaletteOutcome::Changed,
            };
        }
        outcome
    }

    /// Types `text` a character at a time.
    fn type_text(shell: &mut Shell, text: &str) {
        for ch in text.chars() {
            shell.text_edit(TextEdit::Insert(ch), &mut RecordingRouter::default());
        }
    }

    fn opened() -> Shell {
        let mut shell = shell();
        shell.open_palette();
        shell
    }

    fn typed(text: &str) -> Shell {
        let mut shell = opened();
        type_text(&mut shell, text);
        shell
    }

    fn model(shell: &Shell) -> PaletteViewModel {
        shell.palette().expect("the palette is open")
    }

    fn input(shell: &Shell) -> String {
        model(shell).input.text
    }

    fn names(shell: &Shell) -> Vec<&'static str> {
        model(shell)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry.name),
                PaletteRow::Header(_) => None,
            })
            .collect()
    }

    fn selected(shell: &Shell) -> Option<&'static str> {
        model(shell).rows.into_iter().find_map(|row| match row {
            PaletteRow::Entry(entry) if entry.selected => Some(entry.name),
            _ => None,
        })
    }

    fn headers(shell: &Shell) -> Vec<String> {
        model(shell)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Header(group) => Some(group),
                PaletteRow::Entry(_) => None,
            })
            .collect()
    }

    /// Runs `text` from a freshly opened palette.
    fn run(shell: &mut Shell, text: &str) -> PaletteOutcome<&'static str> {
        shell.open_palette();
        type_text(shell, text);
        press(shell, "enter")
    }

    #[test]
    fn opening_enters_command_mode_on_an_empty_input_listing_every_command() {
        let shell = opened();

        assert_eq!(shell.nav().mode(), InputMode::Command);
        assert_eq!(input(&shell), "");
        assert_eq!(names(&shell).len(), entries().len());
        assert_eq!(model(&shell).match_count, entries().len());
        assert_eq!(model(&shell).total, entries().len());
        assert_eq!(selected(&shell), Some("dashboard"));
    }

    #[test]
    fn a_closed_palette_draws_nothing_and_takes_no_key() {
        let mut shell = shell();

        assert_eq!(shell.palette(), None);
        assert_eq!(press(&mut shell, "a"), PaletteOutcome::Ignored);
    }

    #[test]
    fn typing_appends_to_the_input_and_backspace_deletes() {
        let mut shell = typed("bud");
        assert_eq!(input(&shell), "bud");

        assert_eq!(press(&mut shell, "backspace"), PaletteOutcome::Changed);
        assert_eq!(input(&shell), "bu");

        press(&mut shell, "backspace backspace backspace");
        assert_eq!(input(&shell), "", "backspace on nothing does nothing");
    }

    #[test]
    fn a_list_step_letter_is_typed() {
        let shell = typed("jk");

        assert_eq!(input(&shell), "jk");
    }

    #[test]
    fn a_key_typing_nothing_and_a_dialog_command_the_palette_has_no_use_for_do_nothing() {
        let mut shell = typed("a");

        for chord in ["ctrl+x", "ctrl+enter", "shift+tab"] {
            assert_eq!(press(&mut shell, chord), PaletteOutcome::Ignored, "{chord}");
        }
        assert_eq!(input(&shell), "a");
        assert!(shell.palette_open());
    }

    #[test]
    fn the_resting_list_heads_each_group_once_and_a_filtered_list_has_no_headers() {
        let shell = opened();
        assert_eq!(
            headers(&shell),
            [
                "Dashboard",
                "Accounts",
                "Budgets",
                "Ledger",
                "Reports",
                "Settings",
                "Transactions"
            ]
        );

        assert!(headers(&typed("acc")).is_empty());
    }

    #[test]
    fn typing_filters_to_the_commands_matching_by_name_description_or_group() {
        let shell = typed("budg");
        assert_eq!(names(&shell), ["budgets", "budgets new"]);
        assert_eq!(model(&shell).match_count, 2);

        let by_group = typed("ledger");
        assert!(names(&by_group).contains(&"open"), "the Ledger group");
        assert!(
            names(&by_group).contains(&"settings"),
            "its description says ledger"
        );

        assert!(names(&typed("zzzq")).is_empty());
        assert_eq!(selected(&typed("zzzq")), None);
    }

    #[test]
    fn a_name_prefix_outranks_a_name_or_group_match_which_outranks_a_description_match() {
        assert_eq!(
            names(&typed("reports")),
            ["reports", "transactions reports"]
        );

        let ledger = names(&typed("ledger"));
        let open = ledger.iter().position(|name| *name == "open");
        let settings = ledger.iter().position(|name| *name == "settings");
        assert!(open < settings, "{ledger:?}");
    }

    #[test]
    fn the_matched_part_of_each_name_is_picked_out() {
        let shell = typed("ports");
        let PaletteRow::Entry(row) = &model(&shell).rows[0] else {
            panic!("a filtered list has no headers");
        };

        assert_eq!(row.name, "reports");
        assert_eq!(row.matched, Some(2..7));
    }

    #[test]
    fn each_row_shows_its_key_or_a_dash_while_unbound() {
        let shell = opened();
        let keys: Vec<_> = model(&shell)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry.key),
                PaletteRow::Header(_) => None,
            })
            .take(2)
            .collect();

        assert_eq!(keys, ["g d", "\u{2014}"]);
    }

    #[test]
    fn select_next_and_previous_move_the_selection_clamped_at_the_ends() {
        let mut shell = typed("acc");
        assert_eq!(selected(&shell), Some("accounts"));

        press(&mut shell, "down");
        assert_eq!(selected(&shell), Some("accounts new"));
        press(&mut shell, "up up");
        assert_eq!(selected(&shell), Some("accounts"), "clamps at the first");

        press(&mut shell, "down down down down down");
        assert_eq!(
            selected(&shell),
            Some("accounts delete"),
            "clamps at the last"
        );
        press(&mut shell, "ctrl+p");
        assert_eq!(selected(&shell), Some("accounts edit"), "ctrl+p steps too");
    }

    #[test]
    fn the_selected_row_counts_the_headers_above_it() {
        let mut shell = opened();
        assert_eq!(
            model(&shell).selected_row,
            Some(1),
            "below the Dashboard header"
        );

        press(&mut shell, "down");
        assert_eq!(
            model(&shell).selected_row,
            Some(3),
            "below the Accounts header"
        );
    }

    #[test]
    fn typing_puts_the_selection_back_on_the_first_match() {
        let mut shell = typed("acc");
        press(&mut shell, "down down");

        type_text(&mut shell, "o");

        assert_eq!(selected(&shell), Some("accounts"));
    }

    fn edit(shell: &mut Shell, edit: TextEdit) {
        shell.text_edit(edit, &mut RecordingRouter::default());
    }

    #[test]
    fn a_pasted_command_runs_on_enter_as_a_typed_one_does() {
        let mut shell = opened();

        edit(&mut shell, TextEdit::Paste("  budgets\n".to_string()));
        assert_eq!(input(&shell), "budgets", "cleaned as any single-line paste");
        assert_eq!(selected(&shell), Some("budgets"));

        assert_eq!(
            press(&mut shell, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "budgets",
                effect: "budgets",
                argument: String::new(),
            })
        );
    }

    #[test]
    fn a_paste_puts_the_selection_on_the_first_match_and_ends_a_history_walk() {
        let mut shell = shell();
        run(&mut shell, "reports");
        run(&mut shell, "budgets");
        shell.open_palette();
        press(&mut shell, "ctrl+r ctrl+r");
        assert_eq!(input(&shell), "reports");

        edit(&mut shell, TextEdit::SelectAll);
        edit(&mut shell, TextEdit::Paste("acc".to_string()));
        press(&mut shell, "down down");
        edit(&mut shell, TextEdit::Paste("o".to_string()));
        assert_eq!(input(&shell), "acco");
        assert_eq!(selected(&shell), Some("accounts"));

        edit(&mut shell, TextEdit::SelectAll);
        edit(&mut shell, TextEdit::Paste("x".to_string()));
        press(&mut shell, "ctrl+r");
        assert_eq!(input(&shell), "budgets", "the walk starts again");
    }

    #[test]
    fn a_paste_replaces_the_selected_text() {
        let mut shell = typed("budgets");
        edit(&mut shell, TextEdit::WordLeft { extend: true });

        edit(&mut shell, TextEdit::Paste("reports".to_string()));

        assert_eq!(input(&shell), "reports");
        let field = model(&shell).input;
        assert_eq!(field.caret, "reports".len());
        assert_eq!(field.selection(), None);
    }

    #[test]
    fn left_and_right_move_the_caret_without_moving_the_selected_command() {
        let mut shell = typed("acc");
        press(&mut shell, "down");
        assert_eq!(selected(&shell), Some("accounts new"));

        press(&mut shell, "left left");
        assert_eq!(model(&shell).input.caret, 1);
        assert_eq!(selected(&shell), Some("accounts new"));
        edit(&mut shell, TextEdit::SelectAll);
        assert_eq!(selected(&shell), Some("accounts new"), "a selection too");
        press(&mut shell, "right");
        assert_eq!(selected(&shell), Some("accounts new"));

        press(&mut shell, "left z");
        assert_eq!(input(&shell), "aczc", "typing goes in at the caret");
        assert_eq!(selected(&shell), None, "and refilters");
    }

    #[test]
    fn tab_and_history_back_leave_the_caret_at_the_end_with_nothing_selected() {
        let mut shell = typed("bud");
        press(&mut shell, "left left");

        press(&mut shell, "tab");
        let field = model(&shell).input;
        assert_eq!(field.text, "budgets");
        assert_eq!(field.caret, "budgets".len());
        assert_eq!(field.selection(), None);

        run(&mut shell, "reports");
        shell.open_palette();
        type_text(&mut shell, "xy");
        edit(&mut shell, TextEdit::SelectAll);
        press(&mut shell, "ctrl+r");
        let field = model(&shell).input;
        assert_eq!(field.text, "reports");
        assert_eq!(field.caret, "reports".len());
        assert_eq!(field.selection(), None);
    }

    #[test]
    fn next_field_completes_the_selected_name() {
        let mut shell = typed("bud");
        press(&mut shell, "down");

        assert_eq!(press(&mut shell, "tab"), PaletteOutcome::Changed);

        assert_eq!(input(&shell), "budgets new");
    }

    #[test]
    fn completing_a_command_taking_an_argument_leaves_room_for_it_and_keeps_one_typed() {
        let mut shell = typed("accounts del");
        press(&mut shell, "tab");
        assert_eq!(input(&shell), "accounts delete ");

        let mut shell = typed("accounts delete Home");
        press(&mut shell, "tab");
        assert_eq!(input(&shell), "accounts delete Home");
    }

    #[test]
    fn completing_with_nothing_matching_does_nothing() {
        let mut shell = typed("zzzq");

        assert_eq!(press(&mut shell, "tab"), PaletteOutcome::Ignored);
        assert_eq!(input(&shell), "zzzq");
    }

    #[test]
    fn a_typed_argument_keeps_its_command_selected_and_runs_with_it_trimmed() {
        let mut shell = typed("Accounts Delete  Home Loan ");
        assert_eq!(names(&shell), ["accounts delete"]);

        assert_eq!(
            press(&mut shell, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "accounts delete",
                effect: "accounts delete",
                argument: "Home Loan".to_string(),
            })
        );
    }

    #[test]
    fn a_command_taking_no_argument_takes_what_follows_as_query() {
        assert_eq!(names(&typed("accounts")).len(), 4);
        assert!(names(&typed("open something")).is_empty());
    }

    #[test]
    fn select_closes_the_palette_and_runs_a_client_effect_out_of_command_mode() {
        let mut shell = typed("budg");

        assert_eq!(
            press(&mut shell, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "budgets",
                effect: "budgets",
                argument: String::new(),
            })
        );
        assert!(!shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn select_with_nothing_matching_closes_and_leaves_command_mode() {
        let mut shell = typed("zzzq");

        assert_eq!(press(&mut shell, "enter"), PaletteOutcome::Closed);

        assert!(!shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert!(shell.palette_history().is_empty());
    }

    #[test]
    fn back_closes_and_leaves_command_mode() {
        let mut shell = typed("bud");

        assert_eq!(press(&mut shell, "esc"), PaletteOutcome::Closed);

        assert_eq!(shell.palette(), None);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn the_history_keeps_each_command_once_as_typed_newest_first() {
        let mut shell = shell();
        run(&mut shell, "budgets");
        run(&mut shell, "accounts delete Home Loan");
        run(&mut shell, "budgets");

        assert_eq!(
            shell.palette_history(),
            ["budgets", "accounts delete Home Loan"]
        );
    }

    #[test]
    fn history_back_walks_older_and_clamps_at_the_oldest() {
        let mut shell = shell();
        run(&mut shell, "reports");
        run(&mut shell, "budgets");
        shell.open_palette();

        press(&mut shell, "ctrl+r");
        assert_eq!(input(&shell), "budgets");
        press(&mut shell, "ctrl+r");
        assert_eq!(input(&shell), "reports");
        press(&mut shell, "ctrl+r");
        assert_eq!(input(&shell), "reports", "clamps at the oldest");
    }

    #[test]
    fn history_back_with_no_history_does_nothing() {
        let mut shell = typed("x");

        assert_eq!(press(&mut shell, "ctrl+r"), PaletteOutcome::Ignored);
        assert_eq!(input(&shell), "x");
    }

    #[test]
    fn an_edit_after_a_recall_starts_the_walk_again() {
        let mut shell = shell();
        run(&mut shell, "reports");
        run(&mut shell, "budgets");
        shell.open_palette();
        press(&mut shell, "ctrl+r ctrl+r");

        press(&mut shell, "backspace ctrl+r");

        assert_eq!(input(&shell), "budgets");
    }

    #[test]
    fn the_history_outlives_each_session_and_a_new_one_opens_empty() {
        let mut shell = shell();
        run(&mut shell, "budgets");
        shell.navigate(crate::presenter::NavInput::ExitMode);

        shell.open_palette();

        assert_eq!(input(&shell), "");
        assert_eq!(shell.palette_history(), ["budgets"]);
    }

    #[test]
    fn the_palette_follows_the_dialog_keys_rebound_under_keybindings() {
        let config = KeyBindingConfig::overriding(BACK, "ctrl+h")
            .and(SELECT, "ctrl+y")
            .and(NEXT_FIELD, "ctrl+t")
            .and(SELECT_NEXT, "ctrl+j");
        let mut shell = shell_under(&config);
        shell.open_palette();
        type_text(&mut shell, "acc");

        press(&mut shell, "ctrl+j");
        assert_eq!(selected(&shell), Some("accounts new"));
        press(&mut shell, "down");
        assert_eq!(
            selected(&shell),
            Some("accounts new"),
            "down no longer steps"
        );
        press(&mut shell, "ctrl+t");
        assert_eq!(input(&shell), "accounts new ");
        assert_eq!(press(&mut shell, "esc"), PaletteOutcome::Ignored);
        assert!(matches!(
            press(&mut shell, "ctrl+y"),
            PaletteOutcome::Run(_)
        ));

        shell.open_palette();
        assert_eq!(press(&mut shell, "ctrl+h"), PaletteOutcome::Closed);
    }

    #[test]
    fn history_back_follows_keybindings_and_frees_ctrl_r() {
        let mut shell = shell_under(&KeyBindingConfig::overriding(HISTORY_BACK, "ctrl+b"));
        run(&mut shell, "budgets");
        shell.open_palette();

        assert_eq!(press(&mut shell, "ctrl+r"), PaletteOutcome::Ignored);
        press(&mut shell, "ctrl+b");
        assert_eq!(input(&shell), "budgets");
    }

    #[test]
    fn the_footer_names_each_key_as_bound_now() {
        let defaults = model(&opened()).keys;
        assert_eq!(
            defaults,
            PaletteKeys {
                step_previous: "up".to_string(),
                step_next: "down".to_string(),
                complete: "tab".to_string(),
                run: "enter".to_string(),
                history: "ctrl+r".to_string(),
                close: "esc".to_string(),
            }
        );

        let mut shell = shell_under(&KeyBindingConfig::overriding(HISTORY_BACK, "ctrl+b"));
        shell.open_palette();
        assert_eq!(model(&shell).keys.history, "ctrl+b");
    }

    #[test]
    fn new_entries_relist_an_open_palette() {
        let mut shell = typed("dash");
        let mut rebound = entries();
        rebound[0].key = Some("g h".to_string());

        shell.set_palette_entries(rebound);

        let PaletteRow::Entry(row) = &model(&shell).rows[0] else {
            panic!("a filtered list has no headers");
        };
        assert_eq!(row.key, "g h");
    }
}
