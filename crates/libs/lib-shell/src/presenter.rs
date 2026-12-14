//! The Shell's Presenter. It holds what the frame shows: the status line, the Toast stack and its
//! history (`lib-toast`'s model), and where the person is ([`NavState`]: the View showing, focus
//! and the input mode). It holds the Clock and the last calendar month it saw, telling its Router
//! once the Clock reads a new one, and resolves each key the Client offers it through the global
//! keymap, holding a `g` prefix until the next key or the Client's timer ends it.
//!
//! It keeps no timer: the Client's timers deliver [`ShellInput::DayTick`] and
//! [`ShellInput::PrefixExpired`], and the Toast timer's time to [`ShellPresenter::tick_toasts`].
//! It reads now and today from the Clock it was built with, to stamp each Notice it raises (a UTC
//! `Timestamp`, shown in local time when drawn) and to work out the calendar month.
//! A status message answers one key: every key clears it as it arrives ([`ShellPresenter::keypress`]),
//! before the key is handled, so one the key sets survives; clicks and ticks leave it.

use std::rc::Rc;
use std::time::{Duration, Instant};

use lib_core::configuration::KeyBindingConfig;
use lib_core::{Clock, Date, Period};
use lib_list_cursor::{HALF_PAGE, Step};
use lib_locale::msg;
use lib_toast::{Display, Notice, Toast, ToastKind, Toasts};
use lib_viper::keymap::{Keymap, PageBinding};
use lib_viper::text_field::TextEdit;
use lib_viper::view::{Hint, TextFieldView};

use std::path::{Path, PathBuf};

use crate::client_command::ClientCommand;
use crate::dialog::{DialogCommand, dialog_keymap};
use crate::explorer::{
    ExplorerFilter, ExplorerFilters, ExplorerMode, ExplorerOutcome, ExplorerPresenter,
    ExplorerViewModel, LedgerFolders,
};
use crate::help::HelpPresenter;
use crate::history::{Entry, History, HistoryViewModel, Step as HistoryStep};
use crate::keymap::{HELP, OPEN_COMMAND_POPUP, ShellCommand, TOGGLE_RAIL, global_keymap};
use crate::nav::{ContextSelection, FocusZone, InputMode, NavState};
use crate::navigation::{ActiveView, Movement, Noun};
use crate::not_yet_built::NotYetBuiltPresenter;
use crate::palette::{
    Availability, Destination, Listing, PaletteCommand, PaletteEffect, PaletteOutcome,
    PalettePresenter, PaletteRun, PaletteViewModel, Verdict, palette_keymap,
};
use crate::protocols::{
    Arrival, PaletteRecords, RailCounts, ShellDialog, ShellRailCounts, ShellRouter,
};
use crate::rail::{RailMode, RailOverride};
use crate::toast_history::ToastHistoryPresenter;
use crate::trail::{Place, Trail};
use crate::window_size::WindowSize;

/// What the Client delivers to the Shell, each through its one `send`. `F` is the Client's write
/// failure ([`ShellRouter::Failure`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellInput<F> {
    /// The Client's day poll fired: read the Clock for a new month.
    DayTick,
    /// A View not yet a module raised a Toast or set the status line. It reaches the Router, which
    /// queues it with every module's Notices for the Client to show ([`ShellPresenter::show`]).
    Notice(Notice),
    /// A committed write failed.
    WriteFailed(F),
    /// The Client's timer ran out on a prefix (the `g` of `g d`) with no second key: drop it.
    PrefixExpired,
}

/// What the Shell made of a key the Client offered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellKey {
    /// The Shell took the key: it ran a command, or finished or dropped a prefix.
    Taken,
    /// The key began a sequence. The Client starts the timer that ends the wait with
    /// [`ShellInput::PrefixExpired`].
    Prefixed,
    /// Not the Shell's to take first. The focused module or View may take `chord`, a whole sequence
    /// (`g g`) when the key finished one; once both decline, `fallback` is the Shell's command for
    /// it, if it has one.
    Passed {
        chord: String,
        fallback: Option<ShellCommand>,
    },
}

/// A Dialog opening or closing over the View. Neither asks the Router anything, so the Client
/// delivers them through [`ShellPresenter::dialog`] wherever a Dialog opens, with no Router to hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogInput {
    /// A Dialog opened: until it closes it takes every key, in `Dialog` mode.
    Opened,
    /// The open Dialog closed, leaving its mode.
    Closed,
}

/// A change to where the person is: the View, focus or mode. The Client delivers them through
/// [`ShellPresenter::navigate`] from inside the input that made them, with its Router, which a
/// step reads the place in Settings from and every arrival on a View goes through
/// ([`ShellRouter::arrive`]). `S` is the Client's place in Settings, which its Settings frame owns
/// and the history holds snapshots of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavInput<S> {
    /// Shows `Noun`, a step in the Back history.
    Show(Noun),
    /// Shows `Noun` for a record another View handed off, which the View then opens: always an
    /// arrival ([`Arrival::Opening`]), whether or not the noun was showing.
    Reveal(Noun),
    /// Shows Settings at `S`, a place another View named (a palette Command on a Settings page, a
    /// Reveal of a record a Settings page owns). From another noun it is a step to Settings and an
    /// arrival ([`Arrival::Landed`]), as [`Self::Reveal`] is; with Settings already showing it is
    /// a [`Self::Show`] of Settings: no step and no arrival, the page opening as a move.
    Land(S),
    Back,
    Forward,
    /// The Settings frame moved the person within Settings, leaving `left`: a history step while
    /// Settings shows.
    SettingsMoved {
        left: S,
    },
    /// Moves the primary rail's browsed row, leaving the Noun until [`NavInput::CommitHighlight`].
    MoveHighlight(Step),
    /// Shows the primary rail's browsed row.
    CommitHighlight,
    Context(ContextSelection),
    /// Cycles focus forward; the context rail is a stop only while a Ledger is open.
    FocusNext {
        ledger_open: bool,
    },
    /// Cycles focus backward, with the same stop.
    FocusPrevious {
        ledger_open: bool,
    },
    Focus(FocusZone),
    EnterMode(InputMode),
    /// Enters a mode for something the active View opened itself, so the View owns its keys.
    EnterViewMode(InputMode),
    /// Leaves the mode, restoring the focus from before it.
    ExitMode,
}

/// A change to the Toast stack from a click, a command or a Preference. None asks the Router
/// anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastInput {
    DismissAll,
    DismissNewest,
    /// Dismisses the `index`th Toast on show, top first.
    DismissVisible(usize),
    /// The pointer is over the stack, or has left it: the timers pause while it is there.
    Hover(bool),
    /// The Toasts Preference changed.
    Display(Display),
}

/// What the frame draws from the Shell, as owned values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellViewModel {
    pub mode: InputMode,
    pub focus: FocusZone,
    /// The message answering the last key, which replaces the hints until the next.
    pub status: Option<String>,
    /// The Shell's hints in the order they drop from the end: the palette, Help and the sidebar
    /// toggle, each under its key now. A command `[keybindings]` unbinds has none. Each keeps
    /// its command, so the Client can tell what a click on it does.
    pub hints: Vec<(ShellCommand, Hint)>,
    /// The rail's badge counts as of the last input, `None` with no Ledger open.
    pub rail_counts: Option<RailCounts>,
}

/// A Shell hint's Message: what its key does.
type Label = fn() -> String;

/// The commands the Shell's hints name, with their labels, in the order they drop from the end.
const HINTS: [(&str, ShellCommand, Label); 3] = [
    (OPEN_COMMAND_POPUP, ShellCommand::Command, msg::hint_command),
    (HELP, ShellCommand::Help, msg::hint_help),
    (
        TOGGLE_RAIL,
        ShellCommand::ToggleRail,
        msg::hint_toggle_sidebar,
    ),
];

/// The Shell's Presenter. `P` is the Client's Settings page, which a palette Command names, `E`
/// what one of the Client's own palette Commands does, which its Router acts on, `H` what reverses
/// a History entry ([`ShellRouter::Reversal`]), and `S` the Client's place in Settings, which the
/// Back history holds snapshots of: the page itself unless the Client has places that aren't
/// pages, such as the Desktop's Settings index (#1948, #1950). The Client's Settings frame owns it,
/// and the Shell reads it through [`ShellRouter::settings_place`] as it takes a snapshot (#1954).
pub struct ShellPresenter<P, E = (), H = (), S = P> {
    clock: Clock,
    /// The calendar month the Shell last saw the Clock read.
    month: Period,
    dialog_open: bool,
    keymap: Keymap<ShellCommand>,
    /// The keys every module Dialog shares, under `[keybindings]`, which the Client's Dialogs read
    /// through [`ShellPresenter::dialog_keymap`].
    dialog_keymap: Keymap<DialogCommand>,
    /// The palette's own key beside the Dialog keymap's, under `[keybindings]`.
    palette_keymap: Keymap<PaletteCommand>,
    /// The command palette, whose history outlives every opening of it.
    palette: PalettePresenter<PaletteEffect<P, E>>,
    /// The Client's name for a Noun, a Message the Shell doesn't own, which the Help Dialog lists
    /// the jumps under.
    noun_label: fn(Noun) -> String,
    /// The file explorer behind `:open` and `:new`, whose filters and start outlive each opening.
    explorer: ExplorerPresenter,
    /// The rail `b` last set, with the Window Size it was set at (ADR-0042).
    rail_override: Option<RailOverride>,
    /// The first key of a sequence typed so far, until the next key or [`ShellInput::PrefixExpired`].
    prefix: Option<String>,
    nav: NavState,
    /// The top bar's Back/Forward history, apart from `nav` so the place in Settings is read only
    /// as Settings is left or stepped from (#1961).
    trail: Trail<S>,
    status: Option<String>,
    /// Stamped at the Clock's now, in UTC, each was raised at; the history reads them in local
    /// time as it draws.
    toasts: Toasts,
    toasts_hovered: bool,
    /// The last [`ShellPresenter::tick_toasts`]' time, which the next advances from. `None` while the
    /// stack is empty, so the first tick after a raise only starts the count.
    last_tick: Option<Instant>,
    /// The rail's badge counts with the day they were read on; `None` with no Ledger open.
    rail_counts: Option<(Date, RailCounts)>,
    /// What `undo` and `redo` step through.
    history: History<H>,
}

impl<P: Copy + Eq + Default, E: Clone + PartialEq, H, S: Copy> ShellPresenter<P, E, H, S> {
    /// The Shell on the month `clock` reads now, which the Client generated the Schedule for as
    /// it started, and at `nav`, where the launch restored the person to. `availability` is the
    /// Client's not-yet-built answer, the Ledger rule and its placeholders, which the palette
    /// holds for every entry and every key ([`PalettePresenter::verdict`]).
    pub fn new(
        clock: Clock,
        nav: NavState,
        availability: Availability<PaletteEffect<P, E>>,
    ) -> Self {
        let month = Period::of(clock.today());
        Self {
            clock,
            month,
            dialog_open: false,
            keymap: global_keymap(&KeyBindingConfig::default()),
            dialog_keymap: dialog_keymap(&KeyBindingConfig::default()),
            palette_keymap: palette_keymap(&KeyBindingConfig::default()),
            palette: PalettePresenter::new(availability),
            noun_label: |noun| format!("{noun:?}"),
            explorer: ExplorerPresenter::default(),
            rail_override: None,
            prefix: None,
            nav,
            trail: Trail::default(),
            status: None,
            toasts: Toasts::default(),
            toasts_hovered: false,
            last_tick: None,
            rail_counts: None,
            history: History::default(),
        }
    }

    /// The Clock the Shell reads the day from, which a Ledger opened later is built on too.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Puts the global keymap, the Dialog keymap and the palette's key under `config`'s overrides.
    /// The palette's entries carry their keys too, so the Client rebuilds them with it
    /// ([`Self::set_palette_listings`]).
    pub fn set_keymap(&mut self, config: &KeyBindingConfig) {
        self.keymap = global_keymap(config);
        self.dialog_keymap = dialog_keymap(config);
        self.palette_keymap = palette_keymap(config);
    }

    /// The Commands the palette lists, one per listed binding, under the `[keybindings]` in effect
    /// and with a Ledger open or not.
    pub fn set_palette_listings(
        &mut self,
        listings: &[Listing<PaletteEffect<P, E>>],
        ledger_open: bool,
    ) {
        self.palette.set_listings(listings, ledger_open);
    }

    /// The open Ledger's records, which the palette's record Arguments name, or `None` with no
    /// Ledger open. The Client sets it as a Ledger opens or closes.
    pub fn set_palette_records(&mut self, records: Option<Rc<dyn PaletteRecords>>) {
        self.palette.set_records(records);
    }

    /// How many rows the Client's palette can show, the rest scrolled out of view.
    pub fn set_palette_capacity(&mut self, rows: usize) {
        self.palette.set_capacity(rows);
    }

    /// The Client's name for each Noun, which the Help Dialog lists the jumps under.
    pub fn set_noun_label(&mut self, noun_label: fn(Noun) -> String) {
        self.noun_label = noun_label;
    }

    /// `:`: opens the palette in Command mode, on an empty input.
    pub fn open_palette(&mut self) {
        self.enter_mode(InputMode::Command, false);
        self.palette.open();
    }

    /// Drops the palette without leaving Command mode, for the Client leaving it some other way.
    pub fn close_palette(&mut self) {
        self.palette.close();
    }

    pub fn palette_open(&self) -> bool {
        self.palette.is_open()
    }

    /// What the palette draws, `None` while it is closed.
    pub fn palette(&self) -> Option<PaletteViewModel> {
        self.palette
            .view_model(&self.palette_keymap, &self.dialog_keymap)
    }

    /// [`Self::palette`] with every row the input lists built, in view or not, `window` the ones in
    /// view: for a test that reads past the window.
    #[doc(hidden)]
    pub fn palette_every_row(&self) -> Option<PaletteViewModel> {
        self.palette
            .view_model_every_row(&self.palette_keymap, &self.dialog_keymap)
    }

    /// The Commands run from the palette, as typed, newest first.
    pub fn palette_history(&self) -> &[String] {
        self.palette.history()
    }

    /// A key while the palette is open, `chord` as `[keybindings]` writes it. Closing it leaves
    /// Command mode; a Command chosen is run ([`Self::run_palette`]). Whether it changed anything:
    /// a key it doesn't take is the Client's to type into the input ([`Self::text_edit`]).
    pub fn palette_key<
        R: ShellRouter<Effect = E, Reversal = H, SettingsPlace = S, SettingsPage = P> + ?Sized,
    >(
        &mut self,
        chord: &str,
        router: &mut R,
    ) -> bool {
        let outcome = self
            .palette
            .key(chord, &self.palette_keymap, &self.dialog_keymap);
        self.palette_outcome(outcome, router)
    }

    /// The open palette's selected Command run as enter runs it, without a chord: a double-click
    /// on a row, so a Select the keymap leaves unbound still runs it. A Command refused is refused
    /// with enter's reason and the palette left open. Whether the palette changed: a closed
    /// palette answers `false`.
    pub fn palette_submit<
        R: ShellRouter<Effect = E, Reversal = H, SettingsPlace = S, SettingsPage = P> + ?Sized,
    >(
        &mut self,
        router: &mut R,
    ) -> bool {
        let outcome = self.palette.submit();
        self.palette_outcome(outcome, router)
    }

    /// What the palette's outcome does to the Shell: the mode left on a close, the Command run on
    /// a run. Whether anything changed.
    fn palette_outcome<
        R: ShellRouter<Effect = E, Reversal = H, SettingsPlace = S, SettingsPage = P> + ?Sized,
    >(
        &mut self,
        outcome: PaletteOutcome<PaletteEffect<P, E>>,
        router: &mut R,
    ) -> bool {
        match outcome {
            PaletteOutcome::Ignored => false,
            PaletteOutcome::Changed => true,
            PaletteOutcome::Closed => {
                self.exit_mode();
                true
            }
            PaletteOutcome::Run(run) => {
                self.run_palette(run, router);
                true
            }
        }
    }

    /// A click on the open palette's visible row `row`, group headers counted from the first in
    /// view: selects that Command as stepping onto it would, and a double-click (`click_count`
    /// `2` or more) then runs it as [`Self::palette_submit`] does, so it runs exactly what enter
    /// runs and an Unavailable row is refused with the same reason. A header, or a row out of
    /// view, does nothing. Whether the palette changed.
    pub fn palette_click<
        R: ShellRouter<Effect = E, Reversal = H, SettingsPlace = S, SettingsPage = P> + ?Sized,
    >(
        &mut self,
        row: usize,
        click_count: usize,
        router: &mut R,
    ) -> bool {
        let selected = !matches!(self.palette.select_row(row), PaletteOutcome::Ignored);
        if !selected || click_count < 2 {
            return selected;
        }
        self.palette_submit(router)
    }

    /// The pointer entering the open palette's visible row `row`, or leaving the rows with
    /// `None`: the description bar shows the hovered row's description. Hover never moves the
    /// selection. Whether the palette changed.
    pub fn palette_hover(&mut self, row: Option<usize>) -> bool {
        self.palette.hover(row)
    }

    /// The wheel over the open palette, `rows` rows towards the end of the list (negative back
    /// towards the top): a notch is one row, a trackpad's delta its share of a row. It steps the
    /// selection once per whole row, carrying the rest to the next turn the same way within this
    /// opening, and clears the hover once it steps. Whether the palette changed.
    pub fn palette_scroll(&mut self, rows: f32) -> bool {
        !matches!(self.palette.scroll(rows), PaletteOutcome::Ignored)
    }

    /// The Shell's focused text field: the open palette's input, else the `:new` explorer's File
    /// name, `None` with neither open. The Client sends it the clipboard, the caret keys and
    /// typing as [`Self::text_edit`]s before it offers the palette or explorer the key.
    pub fn text_field(&self) -> Option<TextFieldView> {
        self.palette
            .text_field()
            .or_else(|| self.explorer.file_name_field())
    }

    /// One edit to the Shell's focused text field ([`Self::text_field`]): the palette's input, or
    /// `:new`'s File name, checked against the folder browsed through the Router's folders.
    /// Whether a field took it.
    pub fn text_edit<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        edit: TextEdit,
        router: &mut R,
    ) -> bool {
        if self.palette.is_open() {
            return !matches!(self.palette.edit(edit), PaletteOutcome::Ignored);
        }
        self.explorer.edit_name(edit, router.folders()) != ExplorerOutcome::Ignored
    }

    /// Runs a palette Command, chosen in the palette or clicked elsewhere (the no Ledger open
    /// content's `:open`), in Command mode. It reads only the answer the run carries, through
    /// [`Self::gate`]: one the palette lists not yet built shows where it will be, sending nothing
    /// (one needing a Ledger with none open never gets here, since select on it does nothing).
    /// The file explorer stays in Command mode while it is open; every
    /// other Command leaves it first, then runs: the Shell's own here, and a Client's through the
    /// Router once its destination shows, as its key would.
    pub fn run_palette<
        R: ShellRouter<Effect = E, Reversal = H, SettingsPlace = S, SettingsPage = P> + ?Sized,
    >(
        &mut self,
        run: PaletteRun<PaletteEffect<P, E>>,
        router: &mut R,
    ) {
        if self.gate(&run.verdict, router) {
            return;
        }
        if let PaletteEffect::Shell(command @ (ShellCommand::Open | ShellCommand::New)) = run.effect
        {
            self.explorer.open(explorer_mode(command), router.folders());
            return;
        }
        self.exit_mode();
        match run.effect {
            // A noun's Command arrives only when it lands on another noun, as the rail's `enter`
            // does, or on Settings, which it re-enters.
            PaletteEffect::Shell(ShellCommand::Jump(noun)) => self.jump(noun, false, router),
            PaletteEffect::Shell(command) => {
                self.command(command, router);
            }
            PaletteEffect::Client {
                destination,
                effect,
                ..
            } => {
                match destination {
                    Some(Destination::Noun(noun)) => {
                        self.navigate(NavInput::Show(noun), router);
                    }
                    // The page is the Client's to open: `navigate` lands on its place from another
                    // View and, inside Settings, the frame announces the move.
                    Some(Destination::Settings(page)) => {
                        self.navigate(NavInput::Land(router.settings_place_of(page)), router);
                    }
                    None => {}
                }
                router.run_effect(PaletteRun {
                    name: run.name,
                    effect,
                    arguments: run.arguments,
                    verdict: run.verdict,
                });
            }
        }
    }

    /// The one gate every way a Command runs passes first (Enter on its palette row, a global
    /// key, a module's key), given its `verdict` (the run's, [`PalettePresenter::verdict`] or
    /// [`Self::module_key_verdict`]): whether it handled the Command, which then runs no further.
    /// A placeholder leaves Command mode and shows that screen; one not yet built leaves it and
    /// opens the "not yet built" Dialog over the View showing. One refused for want of a Ledger is
    /// refused. One that runs is not handled.
    pub fn gate<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        verdict: &Verdict,
        router: &mut R,
    ) -> bool {
        match verdict {
            Verdict::Run => false,
            Verdict::Placeholder(noun) => {
                self.leave_command_mode();
                self.jump(*noun, false, router);
                true
            }
            Verdict::NotYetBuilt { title } => {
                self.leave_command_mode();
                self.open_not_yet_built(title, router);
                true
            }
            Verdict::Refuse => {
                router.refused_without_ledger();
                true
            }
        }
    }

    /// Leaves Command mode, and only that: a key can arrive in a mode a View entered, which it
    /// keeps.
    fn leave_command_mode(&mut self) {
        if self.nav.mode() == InputMode::Command {
            self.exit_mode();
        }
    }

    /// Opens the "not yet built" Dialog over the View showing, titled `title`: the Command's name
    /// as the palette lists it, or the key's description for a key with no Command. What running a
    /// Command the Client hasn't built does when it belongs to no screen not yet built, from the
    /// palette, a global key or a module's key (ADR-0065's 2026-12-02 amendment).
    pub fn open_not_yet_built<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        title: &str,
        router: &mut R,
    ) {
        self.host(
            ShellDialog::NotYetBuilt(NotYetBuiltPresenter::open(title)),
            router,
        );
    }

    /// The primary rail's click on `noun`: refused with no Ledger open when the noun needs one, as
    /// [`Self::gate`] refuses a Command, else a jump onto it. Settings' item while Settings shows
    /// re-enters it, which goes home to the Settings index; another noun's item while it shows
    /// does nothing.
    pub fn rail_click<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        noun: Noun,
        router: &mut R,
    ) {
        if !refused_without_ledger(noun, router) {
            self.jump(noun, false, router);
        }
    }

    /// A `g` jump onto `noun`. Every way here has passed [`Self::gate`] first, which refuses a
    /// noun needing a Ledger with none open, so a not yet built screen's placeholder shows whatever
    /// the Ledger. Onto another noun it arrives as any show does. Onto the noun already showing, a
    /// jump key re-enters the View, and the palette and the rail only Settings, which goes home to
    /// its index.
    fn jump<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        noun: Noun,
        always_reenter: bool,
        router: &mut R,
    ) {
        if !self.navigate(NavInput::Show(noun), router)
            && (always_reenter || noun == Noun::Settings)
        {
            router.arrive(Arrival::Reentered(noun));
        }
    }

    /// `:open` or `:new`: opens the file explorer in `mode`, in Command mode, which it stays in
    /// while open, reading its start through `folders`.
    pub fn open_explorer(&mut self, mode: ExplorerMode, folders: &dyn LedgerFolders) {
        self.enter_mode(InputMode::Command, false);
        self.explorer.open(mode, folders);
    }

    /// Drops the explorer without leaving Command mode, for the Client leaving it some other way.
    pub fn close_explorer(&mut self) {
        self.explorer.close();
    }

    pub fn explorer_open(&self) -> bool {
        self.explorer.is_open()
    }

    /// What the explorer draws, `None` while it is closed.
    pub fn explorer(&self) -> Option<ExplorerViewModel> {
        self.explorer
            .view_model(&self.dialog_keymap, self.clock.now())
    }

    /// A key while the explorer is open, as [`Self::palette_key`] takes one. Closing it leaves
    /// Command mode; a file it chooses is opened or created through the Router
    /// ([`Self::explorer_chosen`]).
    pub fn explorer_key<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        chord: &str,
        router: &mut R,
    ) -> ExplorerOutcome {
        let outcome = self
            .explorer
            .key(chord, &self.dialog_keymap, router.folders());
        self.explorer_outcome(outcome, router)
    }

    /// A click on one of the explorer's rows, `click_count` `2` for a double-click.
    pub fn explorer_click<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        path: &Path,
        click_count: usize,
        router: &mut R,
    ) -> ExplorerOutcome {
        let outcome = self
            .explorer
            .click_entry(path, click_count, router.folders());
        self.explorer_outcome(outcome, router)
    }

    /// A click on one of the explorer's breadcrumbs, browsing `folder`.
    pub fn explorer_browse<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        folder: PathBuf,
        router: &mut R,
    ) -> ExplorerOutcome {
        let outcome = self.explorer.navigate_to(folder, router.folders());
        self.explorer_outcome(outcome, router)
    }

    /// Follows what an input did to the explorer: closing it leaves Command mode, and a file it
    /// chose is opened or created through the Router.
    fn explorer_outcome<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        outcome: ExplorerOutcome,
        router: &mut R,
    ) -> ExplorerOutcome {
        match &outcome {
            ExplorerOutcome::Closed => self.exit_mode(),
            ExplorerOutcome::Chosen(choice) => {
                let opened = match choice.mode {
                    ExplorerMode::Open => router.open_ledger(&choice.path),
                    ExplorerMode::New => router.create_ledger(&choice.path),
                    // A folder pick is never a file choice.
                    ExplorerMode::PickFolder => false,
                };
                self.explorer_chosen(opened, router);
            }
            // Picking closes the picker onto the View it opened over, as it was, whether the
            // write went or not: the Router says how it went.
            ExplorerOutcome::FolderPicked(folder) => {
                if router.set_data_folder(folder) {
                    self.explorer.set_start_folder(Some(folder.clone()));
                }
                self.explorer.close();
                self.exit_mode();
            }
            ExplorerOutcome::Ignored | ExplorerOutcome::Changed => {}
        }
        outcome
    }

    /// A click on one of the explorer's footer checkboxes.
    pub fn explorer_toggle_filter(&mut self, filter: ExplorerFilter) -> ExplorerOutcome {
        self.explorer.toggle_filter(filter)
    }

    /// The explorer's Open or Create button.
    pub fn explorer_confirm<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        router: &mut R,
    ) -> ExplorerOutcome {
        let outcome = self.explorer.confirm();
        self.explorer_outcome(outcome, router)
    }

    /// How the file the explorer chose went: one that opened closes it, leaves Command mode and
    /// lands on the new Ledger's Dashboard; one that failed leaves it open for another pick. A
    /// Client that finishes a `:new` after the explorer returned (the Desktop's Create ledger
    /// Dialog) reports it here.
    pub fn explorer_chosen<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        opened: bool,
        router: &mut R,
    ) {
        self.explorer.chosen(opened);
        if opened {
            self.exit_mode();
            self.navigate(NavInput::Show(Noun::Dashboard), router);
        }
    }

    /// The explorer's footer checkboxes, which the Client keeps across a restart.
    pub fn explorer_filters(&self) -> ExplorerFilters {
        self.explorer.filters()
    }

    pub fn set_explorer_filters(&mut self, filters: ExplorerFilters) {
        self.explorer.set_filters(filters);
    }

    /// Where the explorer starts: `data_folder` while it can be read, else `fallback`.
    pub fn set_explorer_start(&mut self, data_folder: Option<PathBuf>, fallback: Option<PathBuf>) {
        self.explorer.set_start_folder(data_folder);
        self.explorer.set_fallback_folder(fallback);
    }

    /// The keys every module Dialog shares.
    pub fn dialog_keymap(&self) -> &Keymap<DialogCommand> {
        &self.dialog_keymap
    }

    /// The primary rail drawn at `window_size`: the `b` override while the window is still at the
    /// Window Size it was set at, otherwise that size's default. `start_hidden` is Settings ›
    /// Display's "start with the rail hidden".
    pub fn rail_mode(&self, window_size: WindowSize, start_hidden: bool) -> RailMode {
        crate::rail::rail_mode(window_size, start_hidden, self.rail_override)
    }

    /// `b`: flips the rail drawn at `window_size`, which holds until the window is drawn at another.
    pub fn toggle_rail(&mut self, window_size: WindowSize, start_hidden: bool) {
        self.rail_override = Some(crate::rail::toggled(
            window_size,
            start_hidden,
            self.rail_override,
        ));
    }

    /// The Client drew the window at `window_size`. An override set at another size is dropped for
    /// good, so coming back to that size draws its default (ADR-0042).
    pub fn window_drawn_at(&mut self, window_size: WindowSize) {
        if self
            .rail_override
            .is_some_and(|rail_override| rail_override.set_at != window_size)
        {
            self.rail_override = None;
        }
    }

    pub fn keymap(&self) -> &Keymap<ShellCommand> {
        &self.keymap
    }

    pub fn nav(&self) -> &NavState {
        &self.nav
    }

    /// Records one input's change onto the History, the newest for `undo`: the Client closes each
    /// input that recorded a change into one entry (#1244).
    pub fn record(&mut self, entry: Entry<H>) {
        self.history.push(entry, self.clock.now());
    }

    /// The Open Ledger closed, or another opened in its place: every entry on History keeps only
    /// what `drop_ledger` leaves of it once it removes the Ledger's part, saying whether anything
    /// is left. An entry left with nothing goes; a mixed one keeps its Configuration part (#1247).
    pub fn ledger_closed(&mut self, drop_ledger: impl FnMut(&mut H) -> bool) {
        self.history.retain(drop_ledger);
    }

    /// Whether anything is on the History to undo, which the header's Undo button reads while its
    /// dropdown is closed, so the rows are only built when it is open.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// What the header's Undo dropdown draws, its times relative to the Clock now.
    pub fn history(&self) -> HistoryViewModel {
        self.history.view_model(self.clock.now())
    }

    /// Undoes the newest `count` entries as one input: `u` steps one, a click on the dropdown's
    /// Undo row steps down to and including it. Undo never navigates, since the View the change
    /// came from repaints itself. A step that fails stops it, and the status line says why.
    pub fn undo_through<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        count: usize,
        router: &mut R,
    ) {
        self.step_through(HistoryStep::Undo, count, router);
    }

    /// Redoes the next `count` entries as one input, as [`Self::undo_through`] undoes them.
    pub fn redo_through<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        count: usize,
        router: &mut R,
    ) {
        self.step_through(HistoryStep::Redo, count, router);
    }

    /// Steps `count` entries one way as one input, then says what it came to on the status line:
    /// how many stepped, and why the next didn't if one failed.
    fn step_through<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        step: HistoryStep,
        count: usize,
        router: &mut R,
    ) {
        let mut failure = None;
        let mut apply = |reversal: &H| match router.step(reversal, step) {
            Ok(()) => true,
            Err(error) => {
                failure = Some(error);
                false
            }
        };
        let steps = match step {
            HistoryStep::Undo => self.history.undo_through(count, &mut apply),
            HistoryStep::Redo => self.history.redo_through(count, &mut apply),
        };
        let stepped = count_of(&steps.done);
        let status = match (failure, steps.done.last()) {
            (Some(error), None) => failure_message(&error),
            (Some(error), Some(_)) => match step {
                HistoryStep::Undo => {
                    msg::status_undid_then_failed(stepped, &failure_message(&error))
                }
                HistoryStep::Redo => {
                    msg::status_redid_then_failed(stepped, &failure_message(&error))
                }
            },
            (None, None) => match step {
                HistoryStep::Undo => msg::status_nothing_to_undo(),
                HistoryStep::Redo => msg::status_nothing_to_redo(),
            },
            (None, Some(label)) => match step {
                HistoryStep::Undo => msg::status_undid(stepped, label),
                HistoryStep::Redo => msg::status_redid(stepped, label),
            },
        };
        router.notify(Notice::Status(status));
    }

    /// Drops the Back and Forward history ([`Trail::forget`]), as `:close` does.
    pub fn forget_history(&mut self) {
        self.trail.forget();
    }

    /// Whether the top bar's Back has a place to return to.
    pub fn can_go_back(&self) -> bool {
        self.trail.can_go_back()
    }

    /// Whether the top bar's Forward has a place to return to.
    pub fn can_go_forward(&self) -> bool {
        self.trail.can_go_forward()
    }

    /// Where the person is now, as the Trail holds it: for Settings, the place in it the Client's
    /// Settings frame reads, the only time the Shell asks it (#1961).
    fn here<R: ShellRouter<SettingsPlace = S> + ?Sized>(&self, router: &R) -> Place<S> {
        if self.nav.noun() == Noun::Settings {
            Place::Settings(router.settings_place())
        } else {
            Place::Noun(self.nav.noun())
        }
    }

    /// Shows `noun`, recording the place left for Back when it is another noun's.
    fn step_to<R: ShellRouter<SettingsPlace = S> + ?Sized>(&mut self, noun: Noun, router: &R) {
        if noun != self.nav.noun() {
            let here = self.here(router);
            self.trail.record(here);
        }
        self.nav.set_noun(noun);
    }

    pub fn toasts(&self) -> &Toasts {
        &self.toasts
    }

    pub fn view_model(&self) -> ShellViewModel {
        ShellViewModel {
            mode: self.nav.mode(),
            focus: self.nav.focus(),
            status: self.status.clone(),
            hints: HINTS
                .iter()
                .filter_map(|&(name, command, label)| {
                    let chord = self.keymap.chord(name).filter(|chord| !chord.is_empty())?;
                    Some((
                        command,
                        Hint {
                            chord: chord.to_string(),
                            action: label(),
                        },
                    ))
                })
                .collect(),
            rail_counts: self.rail_counts.map(|(_, counts)| counts),
        }
    }

    /// Reads the rail's badge counts afresh from `ledger` on the day the Clock reads, or drops
    /// them with no Ledger open. The Client calls it once each input's writes are committed, so
    /// a paid Bill, a changed Budget, a filed Document or a month turn shows at once, and as a
    /// Ledger opens or closes. The counts are read again only when the Client says the Ledger
    /// `changed`, the day has moved since they were read or none are held, so an input that wrote
    /// nothing, such as a cursor move, costs no read.
    pub fn refresh_rail_counts(&mut self, ledger: Option<&dyn ShellRailCounts>, changed: bool) {
        let Some(ledger) = ledger else {
            self.rail_counts = None;
            return;
        };
        let today = self.clock.today();
        let fresh = self.rail_counts.is_some_and(|(day, _)| day == today);
        if changed || !fresh {
            self.rail_counts = Some((today, ledger.rail_counts(today)));
        }
    }

    /// A key arrived, before anything handles it: clears the status message, so the message a key
    /// sets answers that key alone. Returns whether one was showing, which asks for a redraw.
    pub fn keypress(&mut self) -> bool {
        self.status.take().is_some()
    }

    /// Clears the status message at a View's request: a View not yet a module that changed what it
    /// shows from under the message (Budgets' tab). Goes with the last such View.
    pub fn clear_status(&mut self) {
        self.status = None;
    }

    /// Shows a Notice the Client drained after an input, stamped at the Clock's now for the Toast
    /// history: a Toast on the stack, or a message on the status line.
    pub fn show(&mut self, notice: Notice) {
        match notice {
            Notice::Toast(kind, text) => {
                self.restart_idle_count();
                self.toasts.raise(kind, text, self.clock.now());
            }
            // Only a key takes the status down (ADR-0048), so even an empty message is shown.
            Notice::Status(text) => self.status = Some(text),
            // A History entry's label, which the Client pairs with what the input recorded.
            Notice::Changed(_) => {}
        }
    }

    /// The Toasts test, from Settings › General or `:toasts test` (DESKTOP-184): one Toast of each
    /// Kind a second apart, `text` being the Client's test Message for each, stamped at the Clock's
    /// now for the history. The Toast timer raises all but the first.
    pub fn test_toasts(&mut self, text: impl Fn(ToastKind) -> String) {
        self.restart_idle_count();
        self.toasts.raise_test(text, self.clock.now());
    }

    /// Whether a Toast is up, echoed or waiting to be raised, for the Client's timer to tick.
    pub fn toasts_ticking(&self) -> bool {
        self.toasts.is_ticking()
    }

    /// Before a raise: with nothing ticking, the time since the last tick is idle, not a Toast's
    /// age, so the next tick only starts the count.
    fn restart_idle_count(&mut self) {
        if !self.toasts.is_ticking() {
            self.last_tick = None;
        }
    }

    pub fn toast(&mut self, input: ToastInput) {
        match input {
            ToastInput::DismissAll => self.toasts.dismiss_all(),
            ToastInput::DismissNewest => {
                self.toasts.dismiss_newest();
            }
            ToastInput::DismissVisible(index) => {
                self.toasts.dismiss_visible(index);
            }
            ToastInput::Hover(hovered) => self.toasts_hovered = hovered,
            ToastInput::Display(display) => self.toasts.set_display(display),
        }
    }

    /// Moves the person to another View, zone or mode, recording the place left on the Trail and
    /// reading the place in Settings through `router` only for a step that leaves it or steps from
    /// it: the one door every arrival on a View goes through, each input arriving at most once
    /// ([`ShellRouter::arrive`]). A show or browse-commit arrives only on another noun; a Back or
    /// Forward arrives on every step it takes, and with nowhere to go does nothing; a Reveal and a
    /// Land always arrive. Whether the noun showing changed.
    pub fn navigate<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        input: NavInput<S>,
        router: &mut R,
    ) -> bool {
        let before = self.nav.noun();
        match input {
            NavInput::Show(noun) => self.step_to(noun, router),
            NavInput::Reveal(noun) => {
                self.step_to(noun, router);
                router.arrive(Arrival::Opening(noun));
                return self.nav.noun() != before;
            }
            NavInput::Land(place) => {
                // Settings already showing is a Show of it: no step, no arrival.
                if before != Noun::Settings {
                    self.step_to(Noun::Settings, router);
                    router.arrive(Arrival::Landed(place));
                }
                return self.nav.noun() != before;
            }
            NavInput::Back | NavInput::Forward => {
                // With no step to take, nothing is read and nothing changes: the place in
                // Settings is read only when there is a step to record it for (#1975).
                let steps = match input {
                    NavInput::Back => self.trail.can_go_back(),
                    _ => self.trail.can_go_forward(),
                };
                if !steps {
                    return false;
                }
                let here = self.here(router);
                let landed = match input {
                    NavInput::Back => self.trail.back(here),
                    _ => self.trail.forward(here),
                };
                if let Some(place) = landed {
                    self.nav.set_noun(place.noun());
                    router.arrive(Arrival::from(place));
                }
                return self.nav.noun() != before;
            }
            // A move announced once Settings no longer shows was recorded as it was left.
            NavInput::SettingsMoved { left } => {
                if self.nav.noun() == Noun::Settings {
                    self.trail.settings_moved(left);
                }
            }
            NavInput::CommitHighlight => self.step_to(self.nav.primary_highlight(), router),
            NavInput::Context(context) => self.nav.set_context(context),
            NavInput::FocusNext { ledger_open } => self.nav.cycle_focus_forward(ledger_open),
            NavInput::FocusPrevious { ledger_open } => self.nav.cycle_focus_backward(ledger_open),
            NavInput::Focus(zone) => self.nav.set_focus(zone),
            NavInput::EnterMode(mode) => self.enter_mode(mode, false),
            NavInput::EnterViewMode(mode) => self.enter_mode(mode, true),
            NavInput::ExitMode => self.exit_mode(),
            NavInput::MoveHighlight(step) => {
                let nav = &mut self.nav;
                match step {
                    Step::Next => nav.move_primary_highlight_next(),
                    Step::Prev => nav.move_primary_highlight_prev(),
                    Step::First => nav.move_primary_highlight_first(),
                    Step::Last => nav.move_primary_highlight_last(),
                    // The rail has no viewport to page, so half a list's page of rows stands in.
                    Step::HalfPageDown => {
                        (0..HALF_PAGE).for_each(|_| nav.move_primary_highlight_next())
                    }
                    Step::HalfPageUp => {
                        (0..HALF_PAGE).for_each(|_| nav.move_primary_highlight_prev())
                    }
                }
            }
        }
        let noun = self.nav.noun();
        if noun != before {
            router.arrive(Arrival::Entered(noun));
        }
        noun != before
    }

    /// Enters `mode`, the active View's own when `view_owns`. The next key belongs to the mode, so
    /// a waiting prefix can't finish on it; a Dialog opening drops it the same way.
    fn enter_mode(&mut self, mode: InputMode, view_owns: bool) {
        self.prefix = None;
        if view_owns {
            self.nav.enter_view_mode(mode);
        } else {
            self.nav.enter_mode(mode);
        }
    }

    /// Leaves the mode, restoring the focus from before it. The next key belongs to the mode left,
    /// so a waiting prefix can't finish on it.
    fn exit_mode(&mut self) {
        self.prefix = None;
        self.nav.exit_mode();
    }

    /// Resolves `chord`, a key as `[keybindings]` writes it, through the global keymap. A key
    /// after a prefix finishes the sequence: a kept command runs, one the Shell falls back on is
    /// passed on whole, and an unbound one is no jump. `back` after a prefix only drops it.
    pub fn key<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        chord: &str,
        router: &mut R,
    ) -> ShellKey {
        if let Some(prefix) = self.prefix.take() {
            if self.keymap.event(chord) == Some(ShellCommand::Back) {
                return ShellKey::Taken;
            }
            let sequence = format!("{prefix} {chord}");
            if self.keymap.event(&sequence).is_none() {
                router.not_a_jump(sequence);
                return ShellKey::Taken;
            }
            return self.resolve(sequence, router);
        }
        if self.keymap.is_prefix(chord) {
            self.prefix = Some(chord.to_string());
            return ShellKey::Prefixed;
        }
        self.resolve(chord.to_string(), router)
    }

    /// Runs a kept command, or passes the key on with the command the Shell falls back on.
    fn resolve<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        chord: String,
        router: &mut R,
    ) -> ShellKey {
        match self.keymap.event(&chord) {
            Some(command) if !command.falls_back() => {
                let verdict = self.palette.verdict(&PaletteEffect::Shell(command), None);
                if !self.gate(&verdict, router) {
                    self.command(command, router);
                }
                ShellKey::Taken
            }
            fallback => ShellKey::Passed { chord, fallback },
        }
    }

    /// Runs a global command, from its key, the key route's fallback once the focused View has
    /// declined the key, or a click on its status-line hint. The commands that change only the
    /// Shell's own state run here; the rest reach the View or the frame through the Router's typed
    /// methods. Whether what the window draws may have changed.
    pub fn command<R: ShellRouter<Reversal = H, SettingsPlace = S> + ?Sized>(
        &mut self,
        command: ShellCommand,
        router: &mut R,
    ) -> bool {
        let noun = self.nav.noun();
        match command {
            ShellCommand::Help => {
                let group = router.help_group(noun);
                let help =
                    HelpPresenter::open(&self.keymap, &self.dialog_keymap, self.noun_label, group);
                self.host(ShellDialog::Help(help), router);
            }
            ShellCommand::Command => self.open_palette(),
            ShellCommand::Open | ShellCommand::New => {
                self.palette.close();
                self.open_explorer(explorer_mode(command), router.folders());
            }
            ShellCommand::Close => {
                router.close_ledger();
                self.navigate(NavInput::Show(Noun::Dashboard), router);
                // Every place in the history was on the closed Ledger, so Back and Forward must
                // not reach one with none open.
                self.trail.forget();
            }
            ShellCommand::Exit => router.quit(),
            ShellCommand::ToggleRail => {
                let (window_size, start_hidden) = router.toggle_rail();
                self.toggle_rail(window_size, start_hidden);
            }
            ShellCommand::FocusPrevious => {
                let ledger_open = router.ledger_open();
                self.navigate(NavInput::FocusPrevious { ledger_open }, router);
            }
            ShellCommand::FocusNext => {
                let ledger_open = router.ledger_open();
                self.navigate(NavInput::FocusNext { ledger_open }, router);
            }
            // Only the View knows what of its own is open, and it holds `esc` only while it has
            // the keys or entered the mode itself.
            ShellCommand::Back => {
                let view_has_keys =
                    self.nav.focus() == FocusZone::View && self.nav.mode() == InputMode::Normal;
                return (self.nav.view_owns_mode() || view_has_keys) && router.view_back(noun);
            }
            ShellCommand::ToastHistory => {
                let history = ToastHistoryPresenter::open(self.toasts.history(), &self.clock);
                self.host(ShellDialog::ToastHistory(history), router);
            }
            ShellCommand::ToastsToggle => router.set_toasts(!self.toasts.display().toasts_on),
            ShellCommand::ToastsTest => self.test_toasts(lib_toast::test_text),
            ShellCommand::Undo => self.undo_through(1, router),
            ShellCommand::Redo => self.redo_through(1, router),
            ShellCommand::Jump(noun) => self.jump(noun, true, router),
            ShellCommand::ChangeDataFolder => {
                self.palette.close();
                self.open_explorer(ExplorerMode::PickFolder, router.folders());
            }
            ShellCommand::Insert => self.enter_mode(InputMode::Insert, false),
            ShellCommand::Move(_) | ShellCommand::Select => {
                if let Some(movement) = Movement::of(command) {
                    self.movement(movement, router);
                }
            }
        }
        true
    }

    /// Hosts one of the Shell's own Dialogs, over a closed palette, in `Dialog` mode.
    fn host<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        dialog: ShellDialog,
        router: &mut R,
    ) {
        self.palette.close();
        router.host_dialog(dialog);
        self.dialog(DialogInput::Opened);
    }

    /// A movement through the focused zone: the rails' rows are the Shell's, the View's are its
    /// own. Landing on another noun resets its scroll.
    fn movement<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        movement: Movement,
        router: &mut R,
    ) {
        let before = self.nav.noun();
        match self.nav.focus() {
            FocusZone::PrimaryRail => {
                // Moving the highlight browses every row; committing it to a noun that needs a
                // Ledger is refused with none open.
                if movement == Movement::Enter
                    && refused_without_ledger(self.nav.primary_highlight(), router)
                {
                    return;
                }
                let input = match movement.step() {
                    Some(step) => NavInput::MoveHighlight(step),
                    None => NavInput::CommitHighlight,
                };
                self.navigate(input, router);
            }
            FocusZone::ContextRail => {
                let count = router.context_rail_count(before);
                // A noun with nothing in its context rail has nowhere to move.
                if count == 0 {
                    return;
                }
                let current = self.nav.context().unwrap_or(0);
                // `enter` selects the row and leaves focus where it is: the movement already set
                // it, and there is no per-row detail to open yet.
                let next = movement.step().map_or(current, |step| {
                    lib_list_cursor::step_by(current, count, step, (count / 2).max(1))
                });
                self.navigate(NavInput::Context(Some(next)), router);
            }
            FocusZone::View => router.move_selection(before, movement),
        }
    }

    /// Whether a Dialog is open, so the Client hands it every key.
    pub fn dialog_open(&self) -> bool {
        self.dialog_open
    }

    /// A Dialog opening enters `Dialog` mode and drops a waiting prefix, since the Dialog takes the
    /// next key; one closing leaves the mode.
    pub fn dialog(&mut self, input: DialogInput) {
        self.prefix = None;
        match input {
            DialogInput::Opened if !self.dialog_open => {
                self.dialog_open = true;
                self.nav.enter_mode(InputMode::Dialog);
            }
            DialogInput::Closed if self.dialog_open => {
                self.dialog_open = false;
                self.nav.exit_mode();
            }
            DialogInput::Opened | DialogInput::Closed => {}
        }
    }

    /// Whether a modal surface is up (the palette or file explorer, a Dialog, a filter), which
    /// pauses the Toast timers.
    fn modal_open(&self) -> bool {
        matches!(
            self.nav.mode(),
            InputMode::Command | InputMode::Dialog | InputMode::Filter
        )
    }

    /// The Client's Toast timer fired at `now`, on its monotonic clock: advances the Toasts by the
    /// time since the last tick, paused while the pointer is over them or a modal is up. Returns
    /// whether what the stack draws changed, the only time the Client need redraw. Not an input:
    /// a tick writes nothing, so it needs no `send`. The Client ticks only while a Toast is up
    /// ([`Self::toasts_ticking`]).
    pub fn tick_toasts(&mut self, now: Instant) -> bool {
        let elapsed = self
            .last_tick
            .replace(now)
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        if self.toasts.visible().is_empty() {
            // A dismissed stack never reports the pointer leaving it.
            self.toasts_hovered = false;
        }
        if !self.toasts.is_ticking() {
            self.last_tick = None;
            return false;
        }
        // What the stack and the echo draw, less the timers: a raise that evicts keeps the count.
        let drawn = |toasts: &Toasts| {
            let shown = |toast: &Toast| (toast.kind(), toast.text().to_owned(), toast.count());
            (
                toasts.visible().iter().map(shown).collect::<Vec<_>>(),
                toasts.more_count(),
                toasts.echo().map(shown),
            )
        };
        let before = drawn(&self.toasts);
        if self.toasts_hovered || self.modal_open() {
            self.toasts.pause();
        } else {
            self.toasts.resume();
        }
        self.toasts.advance(elapsed);
        drawn(&self.toasts) != before
    }

    pub fn handle<R: ShellRouter<SettingsPlace = S> + ?Sized>(
        &mut self,
        input: ShellInput<R::Failure>,
        router: &mut R,
    ) {
        match input {
            ShellInput::DayTick => {
                let today = self.clock.today();
                if Period::of(today) != self.month {
                    self.month = Period::of(today);
                    router.month_turned(today);
                }
            }
            ShellInput::Notice(notice) => router.notify(notice),
            ShellInput::WriteFailed(failure) => router.write_failed(failure),
            ShellInput::PrefixExpired => self.prefix = None,
        }
    }
}

/// How many entries a multi-step Undo or Redo stepped, as the Message's plural count; never more
/// than the History's [`crate::history::DEPTH`].
fn count_of(done: &[String]) -> i64 {
    i64::try_from(done.len()).unwrap_or(i64::MAX)
}

/// The status line's words for why an Undo or Redo step didn't apply.
fn failure_message(error: &crate::Error) -> String {
    use crate::Error;
    match error {
        Error::LedgerNotSaved { reloaded: true } => msg::status_step_not_saved(),
        Error::LedgerNotSaved { reloaded: false } => msg::status_step_not_saved_unsaved(),
        Error::ConfigurationShadowed { key, source } => {
            msg::settings_device_shadowed(key.name(), source)
        }
        Error::ConfigurationNoFile { key } => msg::settings_device_no_file(key.name()),
        Error::ConfigurationNotWritten { key } => msg::settings_device_write_failed(key.name()),
        Error::FolderUnreadable(_) => {
            debug_assert!(
                false,
                "an Undo or Redo step never fails on a folder: {error:?}"
            );
            tracing::error!(error = ?error, "an Undo or Redo step failed on a folder");
            msg::status_step_not_saved_unsaved()
        }
    }
}

impl<P: Copy + Eq + Default, H, S> ShellPresenter<P, ClientCommand<P>, H, S> {
    /// What a module key on `page`, bound by `binding`, does now: the palette's
    /// [`PalettePresenter::module_key_verdict`], which the Client passes to [`Self::gate`]. On
    /// [`Verdict::Run`] it hands the key to its View.
    pub fn module_key_verdict(&self, page: ActiveView<P>, binding: &PageBinding) -> Verdict {
        self.palette.module_key_verdict(page, binding)
    }
}

/// Refuses showing `noun` through `router` while no Ledger is open, unless it stands without one
/// ([`Noun::needs_ledger`]). Whether it refused.
fn refused_without_ledger<R: ShellRouter + ?Sized>(noun: Noun, router: &mut R) -> bool {
    let refused = noun.needs_ledger() && !router.ledger_open();
    if refused {
        router.refused_without_ledger();
    }
    refused
}

/// The file explorer's mode for `:open` or `:new`.
fn explorer_mode(command: ShellCommand) -> ExplorerMode {
    if command == ShellCommand::New {
        ExplorerMode::New
    } else {
        ExplorerMode::Open
    }
}

#[cfg(test)]
mod tests {
    use lib_list_cursor::Step;

    use lib_toast::ToastKind;
    use lib_viper::presenter::Presenter as _;

    use super::*;
    use crate::fake::{FakeRailCounts, RecordingRouter, Routed};
    use crate::keymap::GLOBAL_BINDINGS;

    /// A Client with no Settings pages to step between.
    type Shell = ShellPresenter<(), &'static str, &'static str>;

    fn presenter(clock: Clock) -> Shell {
        ShellPresenter::new(clock, NavState::new(), shell_rule())
    }

    /// The Client's answers every test Shell is built with but two: nothing it hasn't built, the
    /// Shell's own Commands need a Ledger as [`ShellCommand::needs_ledger`] says, and it draws a
    /// placeholder for every screen [`ActiveView::derive`] calls one.
    fn shell_rule() -> Availability<PaletteEffect<(), &'static str>> {
        Availability {
            not_yet_built: |_| false,
            needs_ledger: |effect| matches!(effect, PaletteEffect::Shell(command) if command.needs_ledger()),
            placeholder: |noun| {
                matches!(
                    ActiveView::<()>::derive(noun, (), false),
                    ActiveView::Placeholder(_)
                )
            },
        }
    }

    /// The global keymap's listings, as both Clients hand the palette them.
    fn global_listings_as_effects() -> Vec<Listing<PaletteEffect<(), &'static str>>> {
        crate::global_listings(&KeyBindingConfig::default())
            .into_iter()
            .map(|listing| listing.map_effect(PaletteEffect::Shell))
            .collect()
    }

    #[test]
    fn the_rail_defaults_by_window_size_and_start_hidden() {
        let shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));

        assert_eq!(
            shell.rail_mode(WindowSize::Medium, false),
            RailMode::Collapsed
        );
        assert_eq!(
            shell.rail_mode(WindowSize::Large, false),
            RailMode::Expanded
        );
        assert_eq!(
            shell.rail_mode(WindowSize::XLarge, false),
            RailMode::Expanded
        );
        assert_eq!(
            shell.rail_mode(WindowSize::Medium, true),
            RailMode::Collapsed
        );
        assert_eq!(
            shell.rail_mode(WindowSize::Large, true),
            RailMode::Collapsed
        );
        assert_eq!(
            shell.rail_mode(WindowSize::XLarge, true),
            RailMode::Collapsed
        );
    }

    #[test]
    fn toggling_the_rail_flips_what_is_drawn_at_that_window_size() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));

        shell.toggle_rail(WindowSize::Medium, false);

        assert_eq!(
            shell.rail_mode(WindowSize::Medium, false),
            RailMode::Expanded
        );
    }

    #[test]
    fn toggling_the_rail_twice_comes_back_to_the_default() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));

        shell.toggle_rail(WindowSize::Large, false);
        shell.toggle_rail(WindowSize::Large, false);

        assert_eq!(
            shell.rail_mode(WindowSize::Large, false),
            RailMode::Expanded
        );
    }

    #[test]
    fn a_rail_override_does_not_apply_at_another_window_size() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        shell.toggle_rail(WindowSize::Medium, false);

        assert_eq!(
            shell.rail_mode(WindowSize::Large, false),
            RailMode::Expanded
        );
    }

    #[test]
    fn drawing_the_window_at_another_size_drops_the_rail_override_for_good() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        shell.toggle_rail(WindowSize::Medium, false);

        shell.window_drawn_at(WindowSize::Large);
        shell.window_drawn_at(WindowSize::Medium);

        assert_eq!(
            shell.rail_mode(WindowSize::Medium, false),
            RailMode::Collapsed
        );
    }

    #[test]
    fn drawing_the_window_at_the_same_size_keeps_the_rail_override() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        shell.toggle_rail(WindowSize::Medium, false);

        shell.window_drawn_at(WindowSize::Medium);

        assert_eq!(
            shell.rail_mode(WindowSize::Medium, false),
            RailMode::Expanded
        );
    }

    /// The Shell with `:open` or `:new`'s explorer open on an empty `/ledgers`, and a Router
    /// reading those folders.
    fn exploring(mode: ExplorerMode) -> (Shell, RecordingRouter) {
        let router = RecordingRouter {
            folders: crate::fake::FakeLedgerFolders::default().folder(PathBuf::from("/ledgers")),
            ..RecordingRouter::default()
        };
        let mut shell = shell();
        shell.set_explorer_start(Some(PathBuf::from("/ledgers")), None);
        shell.open_explorer(mode, &router.folders);
        (shell, router)
    }

    #[test]
    fn the_explorer_stays_in_command_mode_while_open_and_back_leaves_it() {
        let (mut shell, mut router) = exploring(ExplorerMode::Open);
        assert_eq!(shell.nav().mode(), InputMode::Command);
        assert_eq!(
            shell.explorer().map(|explorer| explorer.mode),
            Some(ExplorerMode::Open)
        );

        assert_eq!(
            shell.explorer_key("esc", &mut router),
            ExplorerOutcome::Closed
        );

        assert!(!shell.explorer_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    /// `:new`'s explorer with `teda` typed, chosen with `enter` on a Router whose files `open`.
    fn create_teda(opens: bool) -> (Shell, RecordingRouter) {
        let (mut shell, mut router) = exploring(ExplorerMode::New);
        shell.navigate(
            NavInput::Show(Noun::Settings),
            &mut RecordingRouter::default(),
        );
        for edit in lib_viper::typed("teda") {
            shell.text_edit(edit, &mut router);
        }
        router.opens = opens;
        router.routed.clear();
        assert!(matches!(
            shell.explorer_key("enter", &mut router),
            ExplorerOutcome::Chosen(_)
        ));
        (shell, router)
    }

    #[test]
    fn a_created_file_that_opened_closes_the_explorer_on_the_dashboard() {
        let (shell, router) = create_teda(true);

        assert_eq!(
            router.routed,
            [
                Routed::CreatedLedger(PathBuf::from("/ledgers/teda.pldb")),
                Routed::Arrived(Arrival::Entered(Noun::Dashboard)),
            ]
        );
        assert!(!shell.explorer_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
    }

    #[test]
    fn a_file_that_failed_to_open_keeps_the_explorer_for_another_pick() {
        let (shell, router) = create_teda(false);

        assert_eq!(
            router.routed,
            [Routed::CreatedLedger(PathBuf::from("/ledgers/teda.pldb"))]
        );
        assert!(shell.explorer_open());
        assert_eq!(shell.nav().mode(), InputMode::Command);
        assert_eq!(shell.nav().noun(), Noun::Settings);
    }

    /// `:data` run from the palette on Bills, with or without a Ledger open, on a Router reading
    /// `/ledgers` and `/ledgers/finance`.
    fn picking_from_bills(ledger_open: bool) -> (Shell, RecordingRouter) {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::ChangeDataFolder));
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        shell.set_explorer_start(Some(PathBuf::from("/ledgers")), None);
        let mut router = RecordingRouter {
            ledger_open,
            folders: crate::fake::FakeLedgerFolders::default()
                .folder(PathBuf::from("/ledgers"))
                .folder(PathBuf::from("/ledgers/finance")),
            ..RecordingRouter::default()
        };
        run_on(&mut shell, &mut router);
        (shell, router)
    }

    #[test]
    fn data_opens_the_folder_picker_in_the_data_folder_with_or_without_a_ledger() {
        for ledger_open in [true, false] {
            let (shell, router) = picking_from_bills(ledger_open);

            let explorer = shell.explorer().expect("the picker is open");
            assert_eq!(explorer.mode, ExplorerMode::PickFolder);
            assert_eq!(explorer.folder, PathBuf::from("/ledgers"));
            assert_eq!(shell.nav().mode(), InputMode::Command);
            assert_eq!(shell.nav().noun(), Noun::Bills);
            assert!(router.routed.is_empty(), "{:?}", router.routed);
        }
    }

    #[test]
    fn use_sets_the_data_folder_and_returns_to_the_view_it_came_from() {
        let (mut shell, mut router) = picking_from_bills(true);
        shell.explorer_key("l", &mut router);

        assert_eq!(
            shell.explorer_key("ctrl+enter", &mut router),
            ExplorerOutcome::FolderPicked(PathBuf::from("/ledgers/finance"))
        );

        assert_eq!(
            router.routed,
            [Routed::SetDataFolder(PathBuf::from("/ledgers/finance"))]
        );
        assert!(!shell.explorer_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert_eq!(shell.nav().noun(), Noun::Bills);

        shell.open_explorer(ExplorerMode::Open, &router.folders);
        assert_eq!(
            shell.explorer().map(|explorer| explorer.folder),
            Some(PathBuf::from("/ledgers/finance")),
            ":open starts in the new Data folder"
        );
    }

    #[test]
    fn a_data_folder_not_in_effect_leaves_where_the_explorer_starts() {
        let (mut shell, mut router) = picking_from_bills(true);
        router.data_folder_applies = false;
        shell.explorer_key("l", &mut router);
        shell.explorer_key("ctrl+enter", &mut router);

        shell.open_explorer(ExplorerMode::Open, &router.folders);

        assert_eq!(
            shell.explorer().map(|explorer| explorer.folder),
            Some(PathBuf::from("/ledgers"))
        );
    }

    #[test]
    fn cancelling_the_folder_picker_changes_nothing_and_returns_to_the_view() {
        let (mut shell, mut router) = picking_from_bills(false);
        shell.explorer_key("l", &mut router);

        assert_eq!(
            shell.explorer_key("esc", &mut router),
            ExplorerOutcome::Closed
        );

        assert!(router.routed.is_empty());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert_eq!(shell.nav().noun(), Noun::Bills);
    }

    #[test]
    fn the_explorers_filters_outlive_each_opening() {
        let (mut shell, mut router) = exploring(ExplorerMode::Open);
        shell.explorer_toggle_filter(ExplorerFilter::PldbOnly);
        shell.explorer_key("esc", &mut router);

        shell.open_explorer(ExplorerMode::Open, &router.folders);

        assert!(!shell.explorer_filters().pldb_only);
    }

    #[test]
    fn the_dialog_keymap_follows_the_keybindings_the_shell_is_given() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        assert_eq!(
            shell.dialog_keymap().event("enter"),
            Some(DialogCommand::Select)
        );

        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(lib_viper::keymap::SELECT.to_string(), "ctrl+y".to_string());
        shell.set_keymap(&config);

        assert_eq!(
            shell.dialog_keymap().event("ctrl+y"),
            Some(DialogCommand::Select)
        );
        assert_eq!(shell.dialog_keymap().event("enter"), None);
    }

    #[test]
    fn a_day_tick_in_the_same_month_calls_nothing() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 9, 19));
        let mut shell = presenter(clock);
        let mut router = RecordingRouter::default();

        day.set(Date::ymd(2026, 9, 30));
        shell.handle(ShellInput::DayTick, &mut router);

        assert!(router.routed.is_empty());
    }

    #[test]
    fn a_day_tick_in_a_new_month_turns_it_once_with_the_new_day() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 9, 30));
        let mut shell = presenter(clock);
        let mut router = RecordingRouter::default();

        day.set(Date::ymd(2026, 10, 1));
        shell.handle(ShellInput::DayTick, &mut router);
        shell.handle(ShellInput::DayTick, &mut router);

        assert_eq!(
            router.routed,
            vec![Routed::MonthTurned(Date::ymd(2026, 10, 1))]
        );
    }

    #[test]
    fn a_notice_and_a_write_failure_go_to_the_router() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        let mut router = RecordingRouter::default();
        let saved = Notice::Toast(ToastKind::Success, "Saved".to_string());

        shell.handle(ShellInput::Notice(saved.clone()), &mut router);
        shell.handle(
            ShellInput::WriteFailed("disk full".to_string()),
            &mut router,
        );

        assert_eq!(
            router.routed,
            vec![
                Routed::Notice(saved),
                Routed::WriteFailed("disk full".to_string())
            ]
        );
    }

    #[test]
    fn a_dialog_is_open_from_its_opening_to_its_closing() {
        let mut shell = presenter(Clock::fixed(Date::ymd(2026, 9, 19)));
        assert!(!shell.dialog_open());

        shell.dialog(DialogInput::Opened);
        assert!(shell.dialog_open());

        shell.dialog(DialogInput::Closed);
        assert!(!shell.dialog_open());
    }

    #[test]
    fn a_day_tick_in_the_same_month_of_another_year_turns_it() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 9, 30));
        let mut shell = presenter(clock);
        let mut router = RecordingRouter::default();

        day.set(Date::ymd(2027, 9, 1));
        shell.handle(ShellInput::DayTick, &mut router);

        assert_eq!(
            router.routed,
            vec![Routed::MonthTurned(Date::ymd(2027, 9, 1))]
        );
    }

    fn shell() -> Shell {
        presenter(Clock::fixed(Date::ymd(2026, 9, 19)))
    }

    /// Offers `chords` in turn, returning the last answer and what the Router was asked.
    fn press(shell: &mut Shell, chords: &[&str]) -> (ShellKey, Vec<Routed>) {
        let mut router = RecordingRouter::default();
        let mut answer = ShellKey::Taken;
        for chord in chords {
            answer = shell.key(chord, &mut router);
        }
        (answer, router.routed)
    }

    fn passed(chord: &str, fallback: Option<ShellCommand>) -> ShellKey {
        ShellKey::Passed {
            chord: chord.to_string(),
            fallback,
        }
    }

    #[test]
    fn each_kept_command_is_taken_on_its_default_chord() {
        for binding in GLOBAL_BINDINGS {
            if binding.event.falls_back() || binding.chord.is_empty() {
                continue;
            }
            let chords: Vec<&str> = binding.chord.split(' ').collect();
            let (answer, _) = press(&mut shell(), &chords);
            assert_eq!(answer, ShellKey::Taken, "{}", binding.command);
        }
    }

    #[test]
    fn help_hosts_the_help_dialog_with_the_views_keys_in_dialog_mode() {
        let mut shell = shell();
        shell.set_noun_label(|noun| format!("the {noun:?}"));
        let group = crate::help::HelpGroup {
            heading: "Bills".to_string(),
            keys: vec![("pay".to_string(), "p".to_string())],
        };
        let mut router = RecordingRouter {
            help_group: Some(group.clone()),
            ..RecordingRouter::default()
        };

        shell.key("?", &mut router);

        let [
            Routed::HelpGroup(Noun::Dashboard),
            Routed::Hosted(ShellDialog::Help(help)),
        ] = router.routed.as_slice()
        else {
            panic!("asked for the group, then hosted Help: {:?}", router.routed);
        };
        assert_eq!(help.view_model().group, Some(group));
        assert!(
            help.view_model()
                .jumps
                .iter()
                .any(|(action, _)| action == "the Dashboard")
        );
        assert!(shell.dialog_open());
        assert_eq!(shell.nav().mode(), InputMode::Dialog);
    }

    #[test]
    fn the_toast_history_hosts_the_toasts_raised_so_far() {
        let mut shell = shell();
        shell.show(toast(ToastKind::Info, "Synced"));
        let mut router = RecordingRouter::default();

        shell.command(ShellCommand::ToastHistory, &mut router);

        let [Routed::Hosted(ShellDialog::ToastHistory(history))] = router.routed.as_slice() else {
            panic!("hosted the Toast history: {:?}", router.routed);
        };
        assert_eq!(history.view_model().rows.len(), 1);
        assert_eq!(shell.nav().mode(), InputMode::Dialog);
    }

    #[test]
    fn undo_and_redo_with_an_empty_history_say_so_on_the_status_line_and_change_nothing() {
        let mut shell = shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());

        let (undo, undo_routed) = press(&mut shell, &["u"]);
        let (redo, redo_routed) = press(&mut shell, &["ctrl+r"]);

        assert_eq!(undo, ShellKey::Taken);
        assert_eq!(redo, ShellKey::Taken);
        assert_eq!(undo_routed, [Routed::Notice(status("Nothing to undo"))]);
        assert_eq!(redo_routed, [Routed::Notice(status("Nothing to redo"))]);
        assert_eq!(shell.nav().noun(), Noun::Bills, "no navigation");
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn undo_reverses_the_newest_entry_and_redo_replays_it_without_navigating() {
        let mut shell = shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        shell.record(Entry {
            label: "Set Locale".to_string(),
            reversal: "locale",
        });

        let (_, undone) = press(&mut shell, &["u"]);
        let (_, redone) = press(&mut shell, &["ctrl+r"]);

        assert_eq!(
            undone,
            [
                Routed::Reversed("locale"),
                Routed::Notice(status("Undid Set Locale"))
            ]
        );
        assert_eq!(
            redone,
            [
                Routed::Replayed("locale"),
                Routed::Notice(status("Redid Set Locale"))
            ]
        );
        assert_eq!(shell.nav().noun(), Noun::Bills);
    }

    #[test]
    fn a_failed_undo_keeps_the_entry_to_undo_again() {
        let mut shell = shell();
        shell.record(Entry {
            label: "Set Locale".to_string(),
            reversal: "locale",
        });
        let mut router = RecordingRouter {
            refuses: Some("locale"),
            ..RecordingRouter::default()
        };

        shell.command(ShellCommand::Undo, &mut router);
        router.refuses = None;
        shell.command(ShellCommand::Undo, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Reversed("locale"),
                Routed::Notice(status(&failure_message(&<RecordingRouter>::refusal()))),
                Routed::Reversed("locale"),
                Routed::Notice(status("Undid Set Locale"))
            ]
        );
        assert!(shell.history.can_redo());
    }

    #[test]
    fn a_closed_ledger_leaves_history_with_only_what_is_not_the_ledgers() {
        let mut shell = recorded(&["Add unit NZD", "Toasts: Off", "Delete unit BTC"]);
        press(&mut shell, &["u"]);

        shell.ledger_closed(|reversal| !reversal.contains("unit"));

        assert_eq!(
            shell.history.undo_labels().collect::<Vec<_>>(),
            ["Toasts: Off"]
        );
        assert!(
            !shell.history.can_redo(),
            "the undone Ledger change went too"
        );
    }

    /// A Shell with `labels` recorded in turn, each reversed by its own label.
    fn recorded(labels: &[&'static str]) -> Shell {
        let mut shell = shell();
        for label in labels {
            shell.record(Entry {
                label: (*label).to_string(),
                reversal: label,
            });
        }
        shell
    }

    #[test]
    fn the_history_view_model_lists_recorded_changes_newest_first_stamped_by_the_clock() {
        let mut shell = recorded(&["Toasts: Off", "Start view: Last", "Locale: en-AU"]);

        let view = shell.history();
        let undo: Vec<(&str, &str, usize)> = view
            .undo
            .iter()
            .map(|row| (row.label.as_str(), row.when.as_str(), row.steps))
            .collect();
        assert_eq!(
            undo,
            [
                ("Locale: en-AU", "just now", 1),
                ("Start view: Last", "just now", 2),
                ("Toasts: Off", "just now", 3),
            ]
        );
        assert!(view.can_undo);
        assert!(view.redo.is_empty());

        press(&mut shell, &["u"]);

        let view = shell.history();
        assert_eq!(view.redo.len(), 1);
        assert_eq!(view.redo[0].label, "Locale: en-AU");
        assert_eq!(view.undo.len(), 2);
    }

    #[test]
    fn can_undo_is_false_with_an_empty_history_and_true_once_a_change_is_recorded() {
        let mut shell = shell();
        assert!(!shell.can_undo());

        shell.record(Entry {
            label: "Locale: en-AU".to_string(),
            reversal: "Locale: en-AU",
        });

        assert!(shell.can_undo());
    }

    #[test]
    fn undo_through_steps_back_several_entries_in_one_input_and_says_so() {
        let mut shell = recorded(&["Toasts: Off", "Start view: Last", "Locale: en-AU"]);
        let mut router = RecordingRouter::default();

        shell.undo_through(3, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Reversed("Locale: en-AU"),
                Routed::Reversed("Start view: Last"),
                Routed::Reversed("Toasts: Off"),
                Routed::Notice(status("Undid 3 changes, back to before Toasts: Off")),
            ]
        );
        assert!(!shell.history().can_undo);

        let mut router = RecordingRouter::default();
        shell.redo_through(3, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Replayed("Toasts: Off"),
                Routed::Replayed("Start view: Last"),
                Routed::Replayed("Locale: en-AU"),
                Routed::Notice(status("Redid 3 changes, through Locale: en-AU")),
            ]
        );
        assert_eq!(shell.history().undo.len(), 3);
    }

    #[test]
    fn an_undo_that_fails_partway_says_how_many_stepped_then_why() {
        let mut shell = recorded(&["a", "b", "c", "d"]);
        let mut router = RecordingRouter {
            refuses: Some("b"),
            ..RecordingRouter::default()
        };

        shell.undo_through(4, &mut router);

        let why = failure_message(&<RecordingRouter>::refusal());
        assert_eq!(
            router.routed.last(),
            Some(&Routed::Notice(status(&msg::status_undid_then_failed(
                2, &why
            ))))
        );
        assert_eq!(shell.history.redo_labels().collect::<Vec<_>>(), ["c", "d"]);
        assert_eq!(shell.history.undo_labels().collect::<Vec<_>>(), ["b", "a"]);
    }

    #[test]
    fn a_redo_that_fails_partway_says_how_many_stepped_then_why() {
        let mut shell = recorded(&["a", "b", "c", "d"]);
        shell.undo_through(4, &mut RecordingRouter::default());
        let mut router = RecordingRouter {
            refuses: Some("c"),
            ..RecordingRouter::default()
        };

        shell.redo_through(4, &mut router);

        let why = failure_message(&<RecordingRouter>::refusal());
        assert_eq!(
            router.routed.last(),
            Some(&Routed::Notice(status(&msg::status_redid_then_failed(
                2, &why
            ))))
        );
        assert_eq!(shell.history.undo_labels().collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(shell.history.redo_labels().collect::<Vec<_>>(), ["c", "d"]);
    }

    #[test]
    fn a_failure_on_the_first_step_shows_its_message_alone() {
        let mut shell = recorded(&["Toasts: Off", "Start view: Last"]);
        let mut router = RecordingRouter {
            refuses: Some("Start view: Last"),
            ..RecordingRouter::default()
        };

        shell.undo_through(2, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Reversed("Start view: Last"),
                Routed::Notice(status(&failure_message(&<RecordingRouter>::refusal()))),
            ]
        );
        assert_eq!(shell.history().undo.len(), 2);
    }

    #[test]
    fn the_palette_key_opens_the_palette_in_command_mode_on_the_shell_alone() {
        let mut shell = shell();

        assert_eq!(press(&mut shell, &[":"]), (ShellKey::Taken, vec![]));
        assert!(shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Command);
    }

    #[test]
    fn slash_is_no_key_of_the_shells() {
        let (answer, routed) = press(&mut shell(), &["/"]);
        assert_eq!(
            answer,
            ShellKey::Passed {
                chord: "/".to_string(),
                fallback: None
            }
        );
        assert!(routed.is_empty());
    }

    #[test]
    fn the_rail_toggle_flips_the_rail_where_the_frame_draws_it() {
        let mut shell = shell();
        let mut router = RecordingRouter {
            drawn_at: (WindowSize::Medium, false),
            ..RecordingRouter::default()
        };

        shell.key("b", &mut router);

        assert_eq!(router.routed, [Routed::ToggledRail]);
        assert_eq!(
            shell.rail_mode(WindowSize::Medium, false),
            RailMode::Expanded
        );
    }

    #[test]
    fn shift_tab_cycles_focus_on_the_shell_alone_with_the_context_rail_only_with_a_ledger() {
        let mut shell = shell();
        assert_eq!(press(&mut shell, &["shift+tab"]), (ShellKey::Taken, vec![]));
        assert_eq!(shell.nav().focus(), FocusZone::ContextRail);

        let mut shell = self::shell();
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };
        shell.key("shift+tab", &mut router);
        assert_eq!(shell.nav().focus(), FocusZone::PrimaryRail);
    }

    #[test]
    fn esc_asks_the_view_only_while_it_has_the_keys_or_owns_the_mode() {
        let mut shell = shell();
        assert_eq!(
            press(&mut shell, &["esc"]).1,
            [Routed::ViewBack(Noun::Dashboard)]
        );

        shell.navigate(
            NavInput::Focus(FocusZone::PrimaryRail),
            &mut RecordingRouter::default(),
        );
        assert_eq!(press(&mut shell, &["esc"]).1, []);

        let mut router = RecordingRouter::default();
        shell.navigate(
            NavInput::EnterViewMode(InputMode::Filter),
            &mut RecordingRouter::default(),
        );
        assert!(shell.command(ShellCommand::Back, &mut router));
        assert_eq!(router.routed, [Routed::ViewBack(Noun::Dashboard)]);

        router.takes_back = false;
        assert!(
            !shell.command(ShellCommand::Back, &mut router),
            "nothing to redraw"
        );
    }

    #[test]
    fn a_jump_shows_its_noun_and_resets_its_scroll() {
        let mut shell = shell();

        assert_eq!(
            press(&mut shell, &["g", "w"]),
            (
                ShellKey::Taken,
                vec![Routed::Arrived(Arrival::Entered(Noun::Bills))]
            )
        );
        assert_eq!(shell.nav().noun(), Noun::Bills);
        assert_eq!(
            press(&mut shell, &["g", "w"]).1,
            [Routed::Arrived(Arrival::Reentered(Noun::Bills)),],
            "a jump key re-enters the noun showing"
        );
    }

    #[test]
    fn a_jump_needing_a_ledger_is_refused_with_none_open() {
        let mut shell = shell();
        shell.set_palette_listings(&global_listings_as_effects(), false);
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        shell.key("g", &mut router);
        shell.key("w", &mut router);
        assert_eq!(router.routed, [Routed::RefusedWithoutLedger]);
        assert_eq!(shell.nav().noun(), Noun::Dashboard);

        router.routed.clear();
        shell.key("g", &mut router);
        shell.key("s", &mut router);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::Settings))]
        );
    }

    #[test]
    fn insert_and_focus_next_change_the_shells_own_state() {
        let mut shell = shell();
        let mut router = RecordingRouter::default();

        shell.command(ShellCommand::Insert, &mut router);
        assert_eq!(shell.nav().mode(), InputMode::Insert);
        shell.navigate(NavInput::ExitMode, &mut RecordingRouter::default());
        shell.command(ShellCommand::FocusNext, &mut router);
        assert_eq!(shell.nav().focus(), FocusZone::PrimaryRail);

        assert!(router.routed.is_empty());
    }

    #[test]
    fn a_movement_in_the_view_is_the_views() {
        let mut shell = shell();
        let mut router = RecordingRouter::default();

        shell.command(ShellCommand::Move(Step::Next), &mut router);
        shell.command(ShellCommand::Select, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Moved(Noun::Dashboard, Movement::Next),
                Routed::Moved(Noun::Dashboard, Movement::Enter),
            ]
        );
    }

    #[test]
    fn a_movement_on_the_primary_rail_browses_and_enter_shows_the_row() {
        let mut shell = shell();
        shell.navigate(
            NavInput::Focus(FocusZone::PrimaryRail),
            &mut RecordingRouter::default(),
        );
        let mut router = RecordingRouter::default();

        shell.command(ShellCommand::Move(Step::Next), &mut router);
        assert_eq!(shell.nav().noun(), Noun::Dashboard, "browsing only");
        assert!(router.routed.is_empty());

        shell.command(ShellCommand::Select, &mut router);
        assert_eq!(shell.nav().noun(), Noun::Transactions);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::Transactions))]
        );
    }

    #[test]
    fn enter_on_a_rail_row_needing_a_ledger_is_refused_with_none_open() {
        let mut shell = shell();
        shell.navigate(
            NavInput::Focus(FocusZone::PrimaryRail),
            &mut RecordingRouter::default(),
        );
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        shell.command(ShellCommand::Move(Step::Next), &mut router);
        shell.command(ShellCommand::Select, &mut router);

        assert_eq!(router.routed, [Routed::RefusedWithoutLedger]);
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
    }

    #[test]
    fn a_movement_on_the_context_rail_steps_through_its_rows() {
        let mut shell = shell();
        shell.navigate(
            NavInput::Focus(FocusZone::ContextRail),
            &mut RecordingRouter::default(),
        );
        let mut router = RecordingRouter {
            context_rows: 3,
            ..RecordingRouter::default()
        };

        shell.command(ShellCommand::Move(Step::Last), &mut router);
        assert_eq!(shell.nav().context(), Some(2));
        shell.command(ShellCommand::Move(Step::Next), &mut router);
        assert_eq!(shell.nav().context(), Some(2), "clamped");

        router.context_rows = 0;
        shell.command(ShellCommand::Move(Step::First), &mut router);
        assert_eq!(shell.nav().context(), Some(2), "nothing to move through");
        assert!(router.routed.is_empty());
    }

    /// The listing of a Command `name` under `group`, bound to `chord` (empty while unbound),
    /// running `effect`.
    fn listing(
        name: &'static str,
        group: crate::CommandGroup,
        chord: &str,
        effect: PaletteEffect<(), &'static str>,
    ) -> Listing<PaletteEffect<(), &'static str>> {
        Listing {
            group,
            binding: PageBinding {
                command: name,
                chord: chord.to_string(),
                palette: lib_viper::keymap::Palette::Listed {
                    name,
                    description: String::new,
                    arguments: &[],
                    aliases: &[],
                },
                not_yet_built: false,
            },
            effect,
        }
    }

    /// `listing` marked not yet built.
    fn marked(
        mut listing: Listing<PaletteEffect<(), &'static str>>,
    ) -> Listing<PaletteEffect<(), &'static str>> {
        listing.binding.not_yet_built = true;
        listing
    }

    /// A Shell built with a rule that refuses `close` with no Ledger open.
    fn shell_refusing_close() -> Shell {
        ShellPresenter::new(
            Clock::fixed(Date::ymd(2026, 9, 19)),
            NavState::new(),
            Availability {
                not_yet_built: |_| false,
                needs_ledger: |effect| matches!(effect, PaletteEffect::Shell(ShellCommand::Close)),
                placeholder: |_| false,
            },
        )
    }

    /// The Shell with the palette open on `effect`, a Command called `run`.
    fn palette_on(effect: PaletteEffect<(), &'static str>) -> Shell {
        let mut shell = shell();
        shell.set_palette_listings(
            &[listing("run", crate::CommandGroup::Navigation, "", effect)],
            true,
        );
        shell.command(ShellCommand::Command, &mut RecordingRouter::default());
        shell
    }

    /// Runs the palette's one Command with `enter`.
    fn run_on(shell: &mut Shell, router: &mut RecordingRouter) {
        assert!(shell.palette_key("enter", router));
        assert!(!shell.palette_open());
    }

    #[test]
    fn back_closes_the_palette_and_leaves_command_mode() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Help));
        assert_eq!(shell.nav().mode(), InputMode::Command);
        let mut router = RecordingRouter::default();

        assert!(shell.palette_key("esc", &mut router));

        assert_eq!(shell.palette(), None);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert!(router.routed.is_empty());
    }

    #[test]
    fn select_with_nothing_matching_closes_the_palette_and_leaves_command_mode() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Help));
        let mut router = RecordingRouter::default();
        for edit in lib_viper::typed("zzzq") {
            assert!(shell.text_edit(edit, &mut router));
        }

        assert!(shell.palette_key("enter", &mut router));

        assert!(!shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert!(router.routed.is_empty(), "nothing runs");
        assert!(shell.palette_history().is_empty());
    }

    #[test]
    fn the_palette_reads_the_keymaps_the_shell_holds() {
        let mut shell = shell();
        shell.set_keymap(
            &KeyBindingConfig::overriding(lib_viper::keymap::BACK, "ctrl+h")
                .and(crate::palette::HISTORY_BACK, "ctrl+b"),
        );
        shell.open_palette();
        let mut router = RecordingRouter::default();

        let keys = shell.palette().expect("the palette is open").keys;
        assert_eq!(keys.close, "ctrl+h");
        assert_eq!(keys.history, "ctrl+b");
        assert!(
            !shell.palette_key("esc", &mut router),
            "esc is no longer back"
        );
        assert!(shell.palette_open());
        assert!(shell.palette_key("ctrl+h", &mut router));
        assert!(!shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn a_client_command_shows_its_settings_page_then_runs_through_the_router() {
        let mut shell = palette_on(PaletteEffect::Client {
            destination: Some(Destination::Settings(())),
            effect: "units set-base",
        });
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::Arrived(Arrival::Landed(())),
                Routed::RanEffect(PaletteRun {
                    name: "run",
                    effect: "units set-base",
                    arguments: Vec::new(),
                    verdict: Verdict::Run,
                }),
            ]
        );
        assert_eq!(shell.nav().noun(), Noun::Settings);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn a_submit_runs_the_selected_command_as_enter_does() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Help));
        let mut router = RecordingRouter::default();

        assert!(shell.palette_submit(&mut router));

        assert!(!shell.palette_open());
        assert_ne!(shell.nav().mode(), InputMode::Command, "the Command ran");
        assert_eq!(shell.palette_history(), ["run"]);
    }

    #[test]
    fn a_submit_on_an_unavailable_command_is_refused_as_enter_is() {
        let mut shell = shell_refusing_close();
        shell.set_palette_listings(
            &[listing(
                "close",
                crate::CommandGroup::Ledger,
                "",
                PaletteEffect::Shell(ShellCommand::Close),
            )],
            false,
        );
        shell.command(ShellCommand::Command, &mut RecordingRouter::default());
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        assert!(!shell.palette_submit(&mut router));

        assert!(router.routed.is_empty());
        assert!(shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Command);
    }

    #[test]
    fn a_submit_on_a_closed_palette_changes_nothing() {
        let mut shell = shell();
        let mut router = RecordingRouter::default();

        assert!(!shell.palette_submit(&mut router));

        assert!(router.routed.is_empty());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn enter_on_an_unavailable_command_runs_nothing_and_leaves_the_palette_open() {
        let mut shell = shell_refusing_close();
        shell.set_palette_listings(
            &[listing(
                "close",
                crate::CommandGroup::Ledger,
                "",
                PaletteEffect::Shell(ShellCommand::Close),
            )],
            false,
        );
        shell.command(ShellCommand::Command, &mut RecordingRouter::default());
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        assert!(!shell.palette_key("enter", &mut router));

        assert!(router.routed.is_empty());
        assert!(shell.palette_open());
        assert_eq!(shell.nav().mode(), InputMode::Command);
    }

    /// The Shell with the palette open on one Command called `run`, `effect`, listed not yet
    /// built.
    fn palette_not_yet_built(effect: PaletteEffect<(), &'static str>) -> Shell {
        let mut shell = shell();
        shell.set_palette_listings(
            &[marked(listing(
                "run",
                crate::CommandGroup::Navigation,
                "",
                effect,
            ))],
            true,
        );
        shell.command(ShellCommand::Command, &mut RecordingRouter::default());
        shell
    }

    #[test]
    fn enter_on_a_jump_not_yet_built_shows_its_placeholder_noun() {
        let mut shell =
            palette_not_yet_built(PaletteEffect::Shell(ShellCommand::Jump(Noun::Accounts)));
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(shell.nav().noun(), Noun::Accounts);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::Accounts))]
        );
    }

    #[test]
    fn enter_on_a_client_command_not_yet_built_on_a_placeholder_shows_it_and_runs_nothing() {
        let mut shell = palette_not_yet_built(PaletteEffect::Client {
            destination: Some(Destination::Noun(Noun::Tags)),
            effect: "tags merge",
        });
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(shell.nav().noun(), Noun::Tags);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::Tags))]
        );
    }

    #[test]
    fn enter_on_a_command_not_yet_built_in_a_built_view_opens_the_dialog_over_it() {
        let mut shell = palette_not_yet_built(PaletteEffect::Client {
            destination: Some(Destination::Settings(())),
            effect: "accounts deactivate",
        });
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(
            router.routed,
            [Routed::Hosted(ShellDialog::NotYetBuilt(
                NotYetBuiltPresenter::open("run")
            ))]
        );
        assert_eq!(shell.nav().noun(), Noun::Bills, "over the View you're on");
        assert!(shell.dialog_open());
        assert_eq!(shell.nav().mode(), InputMode::Dialog);
    }

    #[test]
    fn enter_on_a_built_command_sharing_its_name_with_one_not_yet_built_runs_it() {
        let mut shell = shell();
        let edit = |effect| listing("edit", crate::CommandGroup::Navigation, "", effect);
        shell.set_palette_listings(
            &[
                marked(edit(PaletteEffect::Client {
                    destination: Some(Destination::Settings(())),
                    effect: "sync-server edit",
                })),
                edit(PaletteEffect::Client {
                    destination: Some(Destination::Noun(Noun::Bills)),
                    effect: "bills edit",
                }),
            ],
            true,
        );
        let mut router = RecordingRouter::default();
        shell.command(ShellCommand::Command, &mut router);
        assert!(shell.palette_key("down", &mut router));

        run_on(&mut shell, &mut router);

        assert!(
            router.routed.iter().any(
                |routed| matches!(routed, Routed::RanEffect(run) if run.effect == "bills edit")
            ),
            "the second `edit` runs: {:?}",
            router.routed
        );
        assert!(!shell.dialog_open(), "no not yet built Dialog");
        assert_eq!(shell.nav().noun(), Noun::Bills);
    }

    #[test]
    fn a_kept_key_the_palette_lists_not_yet_built_opens_the_dialog_titled_with_its_command() {
        let mut shell = shell();
        shell.set_palette_listings(
            &[marked(listing(
                "toasts",
                crate::CommandGroup::Toasts,
                "",
                PaletteEffect::Shell(ShellCommand::Help),
            ))],
            true,
        );

        let (answer, routed) = press(&mut shell, &["?"]);

        assert_eq!(answer, ShellKey::Taken);
        assert_eq!(
            routed,
            [Routed::Hosted(ShellDialog::NotYetBuilt(
                NotYetBuiltPresenter::open("toasts")
            ))]
        );
        assert!(shell.dialog_open());
    }

    #[test]
    fn a_jump_key_the_palette_lists_not_yet_built_shows_its_placeholder() {
        let mut shell = shell();
        shell.set_palette_listings(
            &[marked(listing(
                "accounts",
                crate::CommandGroup::Accounts,
                "g a",
                PaletteEffect::Shell(ShellCommand::Jump(Noun::Accounts)),
            ))],
            true,
        );

        let (answer, routed) = press(&mut shell, &["g", "a"]);

        assert_eq!(answer, ShellKey::Taken);
        assert_eq!(shell.nav().noun(), Noun::Accounts);
        assert_eq!(routed, [Routed::Arrived(Arrival::Entered(Noun::Accounts))]);
        assert!(!shell.dialog_open());
    }

    #[test]
    fn a_close_key_with_no_ledger_open_is_refused_and_closes_nothing() {
        let mut shell = shell_refusing_close();
        shell.set_palette_listings(
            &[listing(
                "close",
                crate::CommandGroup::Ledger,
                "ctrl+w",
                PaletteEffect::Shell(ShellCommand::Close),
            )],
            false,
        );
        let mut config = KeyBindingConfig::default();
        config.bindings.insert(
            crate::keymap::CLOSE_LEDGER.to_string(),
            "ctrl+w".to_string(),
        );
        shell.set_keymap(&config);
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        let answer = shell.key("ctrl+w", &mut router);

        assert_eq!(answer, ShellKey::Taken);
        assert_eq!(router.routed, [Routed::RefusedWithoutLedger]);
    }

    #[test]
    fn the_gate_shows_the_placeholder_a_command_not_yet_built_belongs_to_leaving_command_mode() {
        let mut shell = shell();
        shell.open_palette();
        let mut router = RecordingRouter::default();

        let handled = shell.gate(&Verdict::Placeholder(Noun::Tags), &mut router);

        assert!(handled);
        assert_eq!(shell.nav().noun(), Noun::Tags);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::Tags))]
        );
    }

    #[test]
    fn the_gates_placeholder_jump_ignores_the_ledger() {
        let mut shell = shell();
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        let handled = shell.gate(&Verdict::Placeholder(Noun::BalanceChecks), &mut router);

        assert!(handled);
        assert_eq!(shell.nav().noun(), Noun::BalanceChecks);
        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Entered(Noun::BalanceChecks))],
            "the placeholder shows, with no refusal"
        );
    }

    #[test]
    fn the_gate_opens_the_dialog_for_a_command_not_yet_built_in_a_built_view() {
        let mut shell = shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        let mut router = RecordingRouter::default();

        let handled = shell.gate(
            &Verdict::NotYetBuilt {
                title: "bills deactivate".to_string(),
            },
            &mut router,
        );

        assert!(handled);
        assert_eq!(
            router.routed,
            [Routed::Hosted(ShellDialog::NotYetBuilt(
                NotYetBuiltPresenter::open("bills deactivate")
            ))]
        );
        assert_eq!(shell.nav().noun(), Noun::Bills, "over the View you're on");
        assert_eq!(shell.nav().mode(), InputMode::Dialog);
    }

    #[test]
    fn the_gate_refuses_a_command_needing_a_ledger_with_none_open() {
        let mut shell = shell();
        let mut router = RecordingRouter {
            ledger_open: false,
            ..RecordingRouter::default()
        };

        let handled = shell.gate(&Verdict::Refuse, &mut router);

        assert!(handled);
        assert_eq!(router.routed, [Routed::RefusedWithoutLedger]);
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
    }

    #[test]
    fn the_gate_lets_a_command_that_can_run_through_untouched() {
        let mut shell = shell();
        shell.open_palette();
        let mut router = RecordingRouter::default();

        let handled = shell.gate(&Verdict::Run, &mut router);

        assert!(!handled);
        assert!(router.routed.is_empty());
        assert_eq!(shell.nav().mode(), InputMode::Command, "the run leaves it");
    }

    #[test]
    fn a_module_key_reads_the_rule_the_shell_was_built_with_for_an_unlisted_binding() {
        let mut shell: ShellPresenter<(), ClientCommand<()>, &'static str> = ShellPresenter::new(
            Clock::fixed(Date::ymd(2026, 12, 3)),
            NavState::new(),
            Availability {
                not_yet_built: |_| false,
                needs_ledger: |effect| {
                    matches!(
                        effect,
                        PaletteEffect::Client {
                            effect: ClientCommand::Module { command: "new", .. },
                            ..
                        }
                    )
                },
                placeholder: |_| false,
            },
        );
        shell.set_palette_listings(&[], false);
        let binding = PageBinding {
            command: "new",
            chord: "n".to_string(),
            palette: lib_viper::keymap::Palette::Hidden,
            not_yet_built: false,
        };

        assert_eq!(
            shell.module_key_verdict(ActiveView::Bills, &binding),
            Verdict::Refuse
        );
        shell.set_palette_listings(&[], true);
        assert_eq!(
            shell.module_key_verdict(ActiveView::Bills, &binding),
            Verdict::Run
        );
    }

    #[test]
    fn close_lands_on_the_dashboard_with_no_history() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Close));
        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(
            router.routed,
            [
                Routed::ClosedLedger,
                Routed::Arrived(Arrival::Entered(Noun::Dashboard))
            ]
        );
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
        assert!(!shell.can_go_back());
    }

    #[test]
    fn open_from_the_palette_opens_the_explorer_still_in_command_mode() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Open));
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert!(shell.explorer_open());
        assert_eq!(shell.nav().mode(), InputMode::Command);
        assert!(router.routed.is_empty());
    }

    #[test]
    fn a_palette_jump_resets_the_scroll_only_onto_another_noun() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Jump(Noun::Dashboard)));
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert!(router.routed.is_empty());
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn a_palette_jump_onto_settings_showing_re_enters_it() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::Jump(Noun::Settings)));
        shell.navigate(
            NavInput::Show(Noun::Settings),
            &mut RecordingRouter::default(),
        );
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Reentered(Noun::Settings)),],
            "`:settings` on a Settings page lands on the index"
        );
    }

    #[test]
    fn a_palette_shell_command_runs_as_its_key_does() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::ToggleRail));
        let mut router = RecordingRouter::default();

        run_on(&mut shell, &mut router);

        assert_eq!(router.routed, [Routed::ToggledRail]);
        assert_eq!(shell.nav().mode(), InputMode::Normal);
    }

    #[test]
    fn new_from_the_palette_opens_the_explorer_to_create_still_in_command_mode() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::New));

        run_on(&mut shell, &mut RecordingRouter::default());

        assert_eq!(
            shell.explorer().map(|explorer| explorer.mode),
            Some(ExplorerMode::New)
        );
        assert_eq!(shell.nav().mode(), InputMode::Command);
    }

    #[test]
    fn ctrl_w_quits() {
        assert_eq!(
            press(&mut shell(), &["ctrl+w"]),
            (ShellKey::Taken, vec![Routed::Quit])
        );
    }

    #[test]
    fn toasts_toggle_flips_the_toasts_preference() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::ToastsToggle));
        let mut router = RecordingRouter::default();
        run_on(&mut shell, &mut router);
        assert_eq!(router.routed, [Routed::SetToasts(false)]);

        shell.toast(ToastInput::Display(Display { toasts_on: false }));
        let mut router = RecordingRouter::default();
        shell.command(ShellCommand::ToastsToggle, &mut router);
        assert_eq!(router.routed, [Routed::SetToasts(true)]);
    }

    #[test]
    fn toasts_test_raises_the_first_test_toast() {
        let mut shell = palette_on(PaletteEffect::Shell(ShellCommand::ToastsTest));

        run_on(&mut shell, &mut RecordingRouter::default());

        assert!(shell.toasts_ticking(), "the test is under way");
    }

    #[test]
    fn each_fallback_command_is_passed_on_with_its_whole_chord() {
        for binding in GLOBAL_BINDINGS.iter().filter(|b| b.event.falls_back()) {
            let chords: Vec<&str> = binding.chord.split(' ').collect();
            let (answer, routed) = press(&mut shell(), &chords);
            assert_eq!(
                answer,
                passed(binding.chord, Some(binding.event)),
                "{}",
                binding.command
            );
            assert!(routed.is_empty(), "{}", binding.command);
        }
    }

    #[test]
    fn a_key_the_shell_does_not_bind_is_passed_on_with_no_fallback() {
        assert_eq!(press(&mut shell(), &["n"]), (passed("n", None), vec![]));
    }

    #[test]
    fn an_override_moves_a_command_and_frees_its_default() {
        let mut shell = shell();
        let mut config = KeyBindingConfig::default();
        config
            .bindings
            .insert(TOGGLE_RAIL.to_string(), "ctrl+b".to_string());
        shell.set_keymap(&config);

        assert_eq!(press(&mut shell, &["ctrl+b"]).1, vec![Routed::ToggledRail]);
        assert_eq!(press(&mut shell, &["b"]), (passed("b", None), vec![]));
    }

    #[test]
    fn g_waits_for_the_next_key_and_completes_a_jump() {
        let mut shell = shell();

        assert_eq!(press(&mut shell, &["g"]), (ShellKey::Prefixed, vec![]));
        assert_eq!(
            press(&mut shell, &["s"]),
            (
                ShellKey::Taken,
                vec![Routed::Arrived(Arrival::Entered(Noun::Settings))]
            )
        );
        assert_eq!(
            press(&mut shell, &["s"]),
            (passed("s", None), vec![]),
            "the jump used the prefix up"
        );
    }

    #[test]
    fn g_then_an_unbound_key_is_not_a_jump_and_consumes_the_key() {
        let mut shell = shell();

        assert_eq!(
            press(&mut shell, &["g", "x"]),
            (ShellKey::Taken, vec![Routed::NotAJump("g x".to_string())])
        );
        assert_eq!(press(&mut shell, &["x"]), (passed("x", None), vec![]));
    }

    #[test]
    fn back_after_g_only_drops_the_prefix() {
        let mut shell = shell();

        assert_eq!(press(&mut shell, &["g", "esc"]), (ShellKey::Taken, vec![]));
        assert_eq!(press(&mut shell, &["l"]), (passed("l", None), vec![]));
    }

    #[test]
    fn a_mode_change_drops_a_waiting_g() {
        let mut shell = shell();

        press(&mut shell, &["g"]);
        shell.navigate(
            NavInput::EnterMode(InputMode::Search),
            &mut RecordingRouter::default(),
        );
        shell.navigate(NavInput::ExitMode, &mut RecordingRouter::default());

        assert_eq!(
            press(&mut shell, &["d"]),
            (passed("d", None), vec![]),
            "`d` after leaving Search is no jump"
        );
    }

    #[test]
    fn prefix_expired_cancels_a_waiting_g() {
        let mut shell = shell();
        let mut router = RecordingRouter::default();

        press(&mut shell, &["g"]);
        shell.handle(ShellInput::PrefixExpired, &mut router);

        assert!(router.routed.is_empty());
        assert_eq!(
            press(&mut shell, &["l"]),
            (passed("l", None), vec![]),
            "`l` after a lapsed `g` is no jump"
        );
    }

    #[test]
    fn a_dialog_opening_drops_a_waiting_g() {
        let mut shell = shell();

        press(&mut shell, &["g"]);
        shell.dialog(DialogInput::Opened);
        shell.dialog(DialogInput::Closed);

        assert_eq!(press(&mut shell, &["l"]), (passed("l", None), vec![]));
    }

    #[test]
    fn g_g_is_passed_on_whole_for_the_list_to_move_first() {
        assert_eq!(
            press(&mut shell(), &["g", "g"]),
            (passed("g g", Some(ShellCommand::Move(Step::First))), vec![])
        );
    }

    fn texts(shell: &Shell) -> Vec<String> {
        shell
            .toasts()
            .visible()
            .iter()
            .map(|toast| toast.text().to_string())
            .collect()
    }

    fn toast(kind: ToastKind, text: &str) -> Notice {
        Notice::Toast(kind, text.to_string())
    }

    fn status(text: &str) -> Notice {
        Notice::Status(text.to_string())
    }

    #[test]
    fn a_toast_notice_goes_on_the_stack_and_a_status_notice_on_the_status_line() {
        let mut shell = shell();

        shell.show(toast(ToastKind::Success, "Saved"));
        shell.show(status("g x is not a jump"));

        assert_eq!(texts(&shell), ["Saved"]);
        assert_eq!(
            shell
                .toasts()
                .history()
                .iter()
                .next()
                .map(|e| e.last_raised()),
            lib_core::Timestamp::from_unix_seconds(1_789_819_200),
            "stamped at the Clock's now, midday UTC on its day"
        );
        assert_eq!(
            shell.view_model().status.as_deref(),
            Some("g x is not a jump")
        );
    }

    #[test]
    fn an_empty_status_notice_is_shown_like_any_other_and_only_a_key_clears_it() {
        let mut shell = shell();
        shell.show(status("Exported"));

        shell.show(status(""));

        assert_eq!(
            shell.view_model().status.as_deref(),
            Some(""),
            "no module takes the status down (ADR-0048)"
        );
        assert!(shell.keypress(), "a key clears it as it clears any");
        assert_eq!(shell.view_model().status, None);
    }

    #[test]
    fn a_key_clears_the_status_before_it_is_handled_so_one_it_sets_survives() {
        let mut shell = shell();
        shell.show(status("Exported"));

        assert!(shell.keypress(), "a showing message asks for a redraw");
        assert_eq!(shell.view_model().status, None);

        shell.show(status("Undo is not built yet"));
        assert_eq!(
            shell.view_model().status.as_deref(),
            Some("Undo is not built yet")
        );
        assert!(shell.keypress());
        assert!(!shell.keypress(), "nothing left to clear");
    }

    #[test]
    fn a_tick_or_a_dialog_button_leaves_the_status() {
        let mut shell = shell();
        let mut router = RecordingRouter::default();
        shell.show(status("Exported"));
        shell.show(toast(ToastKind::Info, "Synced"));
        shell.dialog(DialogInput::Opened);

        shell.handle(ShellInput::DayTick, &mut router);
        shell.tick_toasts(Instant::now());
        shell.toast(ToastInput::DismissVisible(0));
        shell.dialog(DialogInput::Closed);

        assert_eq!(shell.view_model().status.as_deref(), Some("Exported"));
    }

    #[test]
    fn a_toast_lives_out_its_lifetime_over_toast_ticks() {
        let mut shell = shell();
        let start = Instant::now();
        let tick = |shell: &mut Shell, seconds: u64| {
            shell.tick_toasts(start + Duration::from_secs(seconds));
        };
        shell.show(toast(ToastKind::Success, "Saved"));
        shell.show(toast(ToastKind::Error, "Save failed"));
        assert!(shell.toasts_ticking());

        tick(&mut shell, 10);
        tick(&mut shell, 13);
        assert_eq!(
            texts(&shell),
            ["Saved", "Save failed"],
            "the first tick only starts the count"
        );

        tick(&mut shell, 15);
        assert_eq!(texts(&shell), ["Save failed"], "an Error stays");
    }

    #[test]
    fn the_toasts_pause_while_hovered_or_while_a_modal_is_up() {
        let mut shell = shell();
        let start = Instant::now();
        shell.show(toast(ToastKind::Info, "Synced"));
        shell.tick_toasts(start);

        shell.toast(ToastInput::Hover(true));
        shell.tick_toasts(start + Duration::from_secs(10));
        assert_eq!(texts(&shell), ["Synced"], "hovered");

        shell.toast(ToastInput::Hover(false));
        shell.navigate(
            NavInput::EnterMode(InputMode::Command),
            &mut RecordingRouter::default(),
        );
        shell.tick_toasts(start + Duration::from_secs(20));
        assert_eq!(texts(&shell), ["Synced"], "the palette is up");

        shell.navigate(NavInput::ExitMode, &mut RecordingRouter::default());
        shell.tick_toasts(start + Duration::from_secs(30));
        assert!(texts(&shell).is_empty());
        assert!(!shell.toasts_ticking());
    }

    #[test]
    fn a_toast_tick_reports_only_a_change_to_the_drawn_stack() {
        let mut shell = shell();
        let start = Instant::now();
        assert!(!shell.tick_toasts(start), "nothing up");

        shell.show(toast(ToastKind::Error, "Save failed"));
        assert!(
            !shell.tick_toasts(start),
            "the first tick only starts the count"
        );
        assert!(
            !shell.tick_toasts(start + Duration::from_secs(60)),
            "a sticky Error never changes"
        );

        shell.show(toast(ToastKind::Success, "Saved"));
        assert!(!shell.tick_toasts(start + Duration::from_secs(61)));
        assert!(
            shell.tick_toasts(start + Duration::from_secs(70)),
            "the Success expiring changes the stack"
        );
        assert_eq!(texts(&shell), ["Save failed"]);
    }

    #[test]
    fn the_toasts_test_raises_one_a_second_and_each_redraws() {
        let mut shell = shell();
        let start = Instant::now();
        shell.toast(ToastInput::Display(Display { toasts_on: false }));
        shell.test_toasts(|kind| format!("{kind:?}"));
        let echo = |shell: &Shell| shell.toasts().echo().map(|t| t.text().to_owned());
        assert_eq!(echo(&shell).as_deref(), Some("Success"));
        assert!(
            shell.toasts_ticking(),
            "the queue ticks with nothing on the stack"
        );

        assert!(
            !shell.tick_toasts(start),
            "the first tick only starts the count"
        );
        for (second, echoed) in [(1, "Info"), (2, "Warning")] {
            assert!(
                shell.tick_toasts(start + Duration::from_secs(second)),
                "the echo turning to {echoed} redraws"
            );
            assert_eq!(echo(&shell).as_deref(), Some(echoed));
        }
        assert!(shell.tick_toasts(start + Duration::from_secs(3)));
        assert_eq!(texts(&shell), ["Error"]);
    }

    #[test]
    fn a_toast_raised_onto_an_empty_stack_starts_a_fresh_count() {
        let mut shell = shell();
        let start = Instant::now();
        shell.show(toast(ToastKind::Info, "one"));
        shell.tick_toasts(start);
        shell.toast(ToastInput::DismissAll);

        shell.show(toast(ToastKind::Info, "two"));
        shell.tick_toasts(start + Duration::from_secs(60));

        assert_eq!(texts(&shell), ["two"], "the idle minute isn't its age");
    }

    #[test]
    fn tab_cycles_focus_and_a_mode_returns_focus_where_it_found_it() {
        let mut shell = shell();
        assert_eq!(shell.view_model().focus, FocusZone::View);

        shell.navigate(
            NavInput::FocusNext { ledger_open: true },
            &mut RecordingRouter::default(),
        );
        assert_eq!(shell.view_model().focus, FocusZone::PrimaryRail);

        shell.navigate(
            NavInput::EnterMode(InputMode::Search),
            &mut RecordingRouter::default(),
        );
        shell.navigate(
            NavInput::Focus(FocusZone::View),
            &mut RecordingRouter::default(),
        );
        assert_eq!(shell.view_model().mode, InputMode::Search);

        shell.navigate(NavInput::ExitMode, &mut RecordingRouter::default());
        assert_eq!(shell.view_model().mode, InputMode::Normal);
        assert_eq!(shell.view_model().focus, FocusZone::PrimaryRail);
    }

    #[test]
    fn a_dialog_is_dialog_mode_from_its_opening_to_its_closing() {
        let mut shell = shell();

        shell.dialog(DialogInput::Opened);
        assert_eq!(shell.view_model().mode, InputMode::Dialog);

        shell.dialog(DialogInput::Closed);
        assert_eq!(shell.view_model().mode, InputMode::Normal);

        shell.navigate(
            NavInput::EnterMode(InputMode::Insert),
            &mut RecordingRouter::default(),
        );
        shell.dialog(DialogInput::Closed);
        assert_eq!(
            shell.view_model().mode,
            InputMode::Insert,
            "no Dialog was open to close"
        );
    }

    #[test]
    fn showing_a_noun_moves_focus_to_the_view_and_back_returns() {
        let mut shell = shell();
        shell.navigate(
            NavInput::FocusNext { ledger_open: true },
            &mut RecordingRouter::default(),
        );

        shell.navigate(NavInput::Show(Noun::Bills), &mut RecordingRouter::default());
        assert_eq!(shell.nav().noun(), Noun::Bills);
        assert_eq!(shell.view_model().focus, FocusZone::View);

        shell.navigate(NavInput::Back, &mut RecordingRouter::default());
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
        assert!(!shell.can_go_back(), "nowhere further back");
    }

    /// A Client's place in Settings with a place that isn't a page: its index, with a cursor.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    enum Spot {
        #[default]
        Home,
        Index(u8),
        Page(u8),
    }

    /// A Shell whose Back history holds [`Spot`]s.
    type PlacedShell = ShellPresenter<(), &'static str, &'static str, Spot>;

    /// The Settings frame, as the Router answers for it, at `place`.
    fn frame_at(place: Spot) -> RecordingRouter<Spot> {
        RecordingRouter {
            settings_place: place,
            ..RecordingRouter::default()
        }
    }

    fn placed_shell() -> PlacedShell {
        ShellPresenter::new(
            Clock::fixed(Date::ymd(2026, 9, 19)),
            NavState::new(),
            shell_rule(),
        )
    }

    /// Delivers `input` with the Settings frame at `place`, returning what the Router was asked.
    fn arrivals(shell: &mut PlacedShell, input: NavInput<Spot>, place: Spot) -> Vec<Routed<Spot>> {
        let mut router = frame_at(place);
        shell.navigate(input, &mut router);
        router.routed
    }

    fn returned(place: Spot) -> Vec<Routed<Spot>> {
        vec![Routed::Arrived(Arrival::Returned(place))]
    }

    fn entered(noun: Noun) -> Vec<Routed<Spot>> {
        vec![Routed::Arrived(Arrival::Entered(noun))]
    }

    #[test]
    fn leaving_settings_records_the_frames_place_as_it_is_then_and_back_returns_it() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));

        // The cursor moved on the index, which announces nothing.
        assert_eq!(
            arrivals(&mut shell, NavInput::Show(Noun::Bills), Spot::Index(3)),
            entered(Noun::Bills)
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Home),
            returned(Spot::Index(3)),
            "Back lands on the index with the cursor where it was left"
        );
        assert_eq!(shell.nav().noun(), Noun::Settings);
        assert_eq!(
            arrivals(&mut shell, NavInput::Forward, Spot::Page(1)),
            entered(Noun::Bills),
            "Forward lands on Bills, no place in Settings"
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Home),
            returned(Spot::Page(1)),
            "Forward recorded the frame's place as it left Settings"
        );
    }

    #[test]
    fn a_move_in_settings_adds_the_place_left() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));

        assert_eq!(
            arrivals(
                &mut shell,
                NavInput::SettingsMoved {
                    left: Spot::Index(2),
                },
                Spot::Page(2),
            ),
            [],
            "a move inside Settings is the frame's, no arrival"
        );

        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Page(2)),
            returned(Spot::Index(2)),
            "Back inside Settings arrives on the place left"
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Forward, Spot::Index(2)),
            returned(Spot::Page(2)),
            "and Forward on the place Back left"
        );
    }

    #[test]
    fn a_move_announced_once_settings_no_longer_shows_adds_nothing() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut frame_at(Spot::Home));

        shell.navigate(
            NavInput::SettingsMoved {
                left: Spot::Index(2),
            },
            &mut frame_at(Spot::Page(2)),
        );

        shell.navigate(NavInput::Back, &mut frame_at(Spot::Home));
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
        assert!(!shell.can_go_back());
    }

    #[test]
    fn back_and_forward_with_nowhere_to_go_arrive_nowhere() {
        let mut shell = placed_shell();

        assert_eq!(arrivals(&mut shell, NavInput::Back, Spot::Home), []);
        assert_eq!(arrivals(&mut shell, NavInput::Forward, Spot::Home), []);
    }

    #[test]
    fn back_onto_bills_arrives_entered_and_forward_onto_settings_returns_its_place() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut frame_at(Spot::Home));
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));

        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Page(5)),
            entered(Noun::Bills)
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Forward, Spot::Home),
            returned(Spot::Page(5)),
            "Forward from another View onto Settings returns the place it left"
        );
    }

    /// A Shell whose palette lists one Command opening a Settings page, open on `noun`.
    fn settings_command_on(noun: Noun) -> PlacedShell {
        let mut shell = placed_shell();
        shell.set_palette_listings(
            &[listing(
                "run",
                crate::CommandGroup::Navigation,
                "",
                PaletteEffect::Client {
                    destination: Some(Destination::Settings(())),
                    effect: "units set-base",
                },
            )],
            true,
        );
        shell.navigate(NavInput::Show(noun), &mut frame_at(Spot::Home));
        shell.command(ShellCommand::Command, &mut frame_at(Spot::Home));
        shell
    }

    fn settings_command_run() -> Routed<Spot> {
        Routed::RanEffect(PaletteRun {
            name: "run",
            effect: "units set-base",
            arguments: Vec::new(),
            verdict: Verdict::Run,
        })
    }

    #[test]
    fn a_settings_command_from_another_view_lands_on_its_pages_place() {
        let mut shell = settings_command_on(Noun::Bills);
        let mut router = RecordingRouter {
            page_place: Spot::Page(7),
            ..frame_at(Spot::Index(4))
        };

        assert!(shell.palette_key("enter", &mut router));

        assert_eq!(
            router.routed,
            [
                Routed::Arrived(Arrival::Landed(Spot::Page(7))),
                settings_command_run(),
            ]
        );
        assert_eq!(shell.nav().noun(), Noun::Settings);
    }

    #[test]
    fn a_settings_command_inside_settings_arrives_nowhere() {
        let mut shell = settings_command_on(Noun::Settings);
        let mut router = frame_at(Spot::Index(4));

        assert!(shell.palette_key("enter", &mut router));

        assert_eq!(router.routed, [settings_command_run()]);
    }

    #[test]
    fn a_settings_command_from_another_view_adds_only_the_nouns_place() {
        let mut shell = settings_command_on(Noun::Bills);
        let mut router = frame_at(Spot::Index(4));

        assert!(shell.palette_key("enter", &mut router));

        assert_eq!(shell.nav().noun(), Noun::Settings);
        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Page(4)),
            entered(Noun::Bills),
            "Back lands on Bills, the noun left"
        );
        assert_eq!(shell.nav().noun(), Noun::Bills);
        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Home),
            entered(Noun::Dashboard)
        );
        assert!(
            !shell.can_go_back(),
            "the Command added no place of its own"
        );
    }

    #[test]
    fn showing_a_noun_from_another_reads_no_place_in_settings() {
        let mut shell = placed_shell();
        let mut router = frame_at(Spot::Page(2));

        shell.navigate(NavInput::Show(Noun::Bills), &mut router);

        assert_eq!(router.settings_place_reads.get(), 0);
    }

    #[test]
    fn back_and_forward_with_no_step_read_no_place_in_settings() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));
        shell.forget_history();
        let mut router = frame_at(Spot::Page(2));

        shell.navigate(NavInput::Back, &mut router);
        shell.navigate(NavInput::Forward, &mut router);

        assert_eq!(router.settings_place_reads.get(), 0);
        assert_eq!(shell.nav().noun(), Noun::Settings);
    }

    #[test]
    fn leaving_settings_reads_its_place_once() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));
        let mut router = frame_at(Spot::Page(2));

        shell.navigate(NavInput::Show(Noun::Bills), &mut router);

        assert_eq!(router.settings_place_reads.get(), 1);
        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Home),
            returned(Spot::Page(2))
        );
    }

    #[test]
    fn a_reveal_always_arrives_opening() {
        let mut shell = placed_shell();

        assert_eq!(
            arrivals(&mut shell, NavInput::Reveal(Noun::Bills), Spot::Home),
            [Routed::Arrived(Arrival::Opening(Noun::Bills))]
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Reveal(Noun::Bills), Spot::Home),
            [Routed::Arrived(Arrival::Opening(Noun::Bills))],
            "onto the noun showing too"
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::Reveal(Noun::Settings), Spot::Home),
            [Routed::Arrived(Arrival::Opening(Noun::Settings))]
        );
    }

    #[test]
    fn a_land_from_another_noun_arrives_landed() {
        let mut shell = placed_shell();

        assert_eq!(
            arrivals(&mut shell, NavInput::Land(Spot::Page(2)), Spot::Home),
            [Routed::Arrived(Arrival::Landed(Spot::Page(2)))]
        );
        assert_eq!(shell.nav().noun(), Noun::Settings);
    }

    #[test]
    fn a_land_with_settings_showing_arrives_nowhere() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));
        shell.forget_history();

        assert_eq!(
            arrivals(&mut shell, NavInput::Land(Spot::Index(3)), Spot::Page(2)),
            [],
            "onto Settings showing arrives nowhere"
        );
        assert_eq!(shell.nav().noun(), Noun::Settings);
        assert!(
            !shell.can_go_back(),
            "a Land onto Settings showing records no Trail step"
        );
    }

    #[test]
    fn a_land_from_another_noun_is_a_back_step_to_it() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Bills), &mut frame_at(Spot::Home));

        assert!(shell.navigate(NavInput::Land(Spot::Page(2)), &mut frame_at(Spot::Home)));

        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Page(2)),
            entered(Noun::Bills)
        );
    }

    #[test]
    fn a_reveal_onto_another_noun_is_a_back_step() {
        let mut shell = placed_shell();
        let mut router = frame_at(Spot::Home);

        assert!(shell.navigate(NavInput::Reveal(Noun::Bills), &mut router));
        assert!(!shell.navigate(NavInput::Reveal(Noun::Bills), &mut router));

        assert_eq!(
            arrivals(&mut shell, NavInput::Back, Spot::Home),
            entered(Noun::Dashboard)
        );
    }

    /// Clicks the rail's `noun` with the Settings frame at home, returning what the Router was
    /// asked.
    fn rail_click(shell: &mut PlacedShell, noun: Noun) -> Vec<Routed<Spot>> {
        let mut router = frame_at(Spot::Home);
        shell.rail_click(noun, &mut router);
        router.routed
    }

    #[test]
    fn the_rail_arrives_on_another_noun_and_reenters_only_settings() {
        let mut shell = placed_shell();

        assert_eq!(rail_click(&mut shell, Noun::Bills), entered(Noun::Bills));
        assert_eq!(
            rail_click(&mut shell, Noun::Bills),
            [],
            "the noun showing, not Settings, arrives nothing"
        );
        assert_eq!(
            rail_click(&mut shell, Noun::Settings),
            entered(Noun::Settings)
        );
        assert_eq!(
            rail_click(&mut shell, Noun::Settings),
            [Routed::Arrived(Arrival::Reentered(Noun::Settings))]
        );
    }

    #[test]
    fn the_rail_refuses_a_noun_needing_a_ledger_with_none_open() {
        let mut shell = placed_shell();
        let mut router = RecordingRouter {
            ledger_open: false,
            ..frame_at(Spot::Home)
        };

        shell.rail_click(Noun::Bills, &mut router);

        assert_eq!(router.routed, [Routed::RefusedWithoutLedger]);
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
    }

    #[test]
    fn g_s_while_settings_shows_reenters_it() {
        let mut shell = placed_shell();
        shell.navigate(NavInput::Show(Noun::Settings), &mut frame_at(Spot::Home));
        let mut router = frame_at(Spot::Home);

        shell.key("g", &mut router);
        shell.key("s", &mut router);

        assert_eq!(
            router.routed,
            [Routed::Arrived(Arrival::Reentered(Noun::Settings))]
        );
    }

    #[test]
    fn a_browse_commit_onto_the_noun_showing_arrives_nothing() {
        let mut shell = placed_shell();
        shell.navigate(
            NavInput::Focus(FocusZone::PrimaryRail),
            &mut frame_at(Spot::Home),
        );

        assert_eq!(
            arrivals(&mut shell, NavInput::CommitHighlight, Spot::Home),
            []
        );
        assert_eq!(shell.nav().noun(), Noun::Dashboard);
        assert_eq!(
            arrivals(&mut shell, NavInput::MoveHighlight(Step::Next), Spot::Home),
            []
        );
        assert_eq!(
            arrivals(&mut shell, NavInput::CommitHighlight, Spot::Home),
            entered(Noun::Transactions)
        );
    }

    fn counts(bills: usize, budgets: usize, documents: usize) -> RailCounts {
        RailCounts {
            bills_attention: bills,
            budgets_over: budgets,
            documents_inbox: documents,
        }
    }

    #[test]
    fn with_no_ledger_open_the_shell_holds_no_rail_counts() {
        let mut shell = shell();
        assert_eq!(shell.view_model().rail_counts, None);

        shell.refresh_rail_counts(None, true);
        assert_eq!(shell.view_model().rail_counts, None);
    }

    #[test]
    fn the_rail_counts_are_held_from_a_refresh_until_the_next() {
        let mut shell = shell();
        let ledger = FakeRailCounts::default();
        ledger.counts.set(counts(2, 1, 3));

        shell.refresh_rail_counts(Some(&ledger), true);
        ledger.counts.set(counts(1, 1, 3));
        assert_eq!(
            shell.view_model().rail_counts,
            Some(counts(2, 1, 3)),
            "held until refreshed"
        );

        shell.refresh_rail_counts(Some(&ledger), true);
        assert_eq!(shell.view_model().rail_counts, Some(counts(1, 1, 3)));
    }

    #[test]
    fn an_input_that_changed_nothing_on_the_same_day_reads_no_counts() {
        let mut shell = shell();
        let ledger = FakeRailCounts::default();
        ledger.counts.set(counts(2, 1, 3));
        shell.refresh_rail_counts(Some(&ledger), false);
        assert_eq!(
            shell.view_model().rail_counts,
            Some(counts(2, 1, 3)),
            "none held yet, so the first refresh reads them"
        );

        ledger.counts.set(counts(1, 1, 3));
        shell.refresh_rail_counts(Some(&ledger), false);

        assert_eq!(shell.view_model().rail_counts, Some(counts(2, 1, 3)));
        assert_eq!(ledger.read_on.borrow().len(), 1, "read once");
    }

    #[test]
    fn closing_the_ledger_clears_the_rail_counts() {
        let mut shell = shell();
        let ledger = FakeRailCounts::default();
        ledger.counts.set(counts(2, 1, 3));
        shell.refresh_rail_counts(Some(&ledger), true);

        shell.refresh_rail_counts(None, true);

        assert_eq!(shell.view_model().rail_counts, None);
    }

    #[test]
    fn the_rail_counts_are_read_on_the_day_the_clock_reads_after_a_month_turn() {
        let (clock, day) = Clock::settable(Date::ymd(2026, 9, 30));
        let mut shell = presenter(clock);
        let ledger = FakeRailCounts::default();
        shell.refresh_rail_counts(Some(&ledger), false);

        day.set(Date::ymd(2026, 10, 1));
        shell.handle(ShellInput::DayTick, &mut RecordingRouter::default());
        // Nothing changed in the Ledger, but the day moved, so the counts are read again.
        shell.refresh_rail_counts(Some(&ledger), false);

        assert_eq!(
            *ledger.read_on.borrow(),
            [Date::ymd(2026, 9, 30), Date::ymd(2026, 10, 1)]
        );
    }

    fn hint_keys(shell: &Shell) -> Vec<(ShellCommand, String)> {
        shell
            .view_model()
            .hints
            .into_iter()
            .map(|(command, hint)| (command, hint.chord))
            .collect()
    }

    #[test]
    fn the_hints_carry_their_labels() {
        let actions: Vec<String> = shell()
            .view_model()
            .hints
            .into_iter()
            .map(|(_, hint)| hint.action)
            .collect();

        assert_eq!(
            actions,
            [
                msg::hint_command(),
                msg::hint_help(),
                msg::hint_toggle_sidebar(),
            ]
        );
    }

    #[test]
    fn the_hints_name_each_key_as_bound_now() {
        let mut shell = shell();
        assert_eq!(
            hint_keys(&shell),
            [
                (ShellCommand::Command, ":".to_string()),
                (ShellCommand::Help, "?".to_string()),
                (ShellCommand::ToggleRail, "b".to_string()),
            ]
        );

        let config = KeyBindingConfig::overriding(TOGGLE_RAIL, "ctrl+b").and(HELP, "");
        shell.set_keymap(&config);

        assert_eq!(
            hint_keys(&shell),
            [
                (ShellCommand::Command, ":".to_string()),
                (ShellCommand::ToggleRail, "ctrl+b".to_string()),
            ],
            "a rebound key, and an unbound command drops"
        );
    }

    /// The Shell with the palette open over two Commands in one group, `run` then `stop`.
    fn palette_over_two() -> Shell {
        let mut shell = shell();
        shell.set_palette_listings(
            &[
                listing(
                    "run",
                    crate::CommandGroup::Navigation,
                    "",
                    PaletteEffect::Shell(ShellCommand::Help),
                ),
                listing(
                    "stop",
                    crate::CommandGroup::Navigation,
                    "",
                    PaletteEffect::Shell(ShellCommand::Close),
                ),
            ],
            true,
        );
        shell.command(ShellCommand::Command, &mut RecordingRouter::default());
        shell
    }

    /// The name of the palette's selected Command, `None` with none selected or the palette closed.
    fn selected_name(shell: &Shell) -> Option<&'static str> {
        shell.palette()?.rows.into_iter().find_map(|row| match row {
            crate::palette::PaletteRow::Entry(entry) if entry.selected => Some(entry.name),
            _ => None,
        })
    }

    #[test]
    fn the_palette_click_hover_and_scroll_entry_points_reach_the_palette_and_report_a_change() {
        let mut shell = palette_over_two();
        assert_eq!(selected_name(&shell), Some("run"));

        // Rows: the Navigation header, then run, then stop.
        assert!(shell.palette_hover(Some(1)), "the pointer enters run");
        assert!(!shell.palette_hover(Some(1)), "already there");
        assert_eq!(selected_name(&shell), Some("run"), "hover never selects");

        let mut router = RecordingRouter::default();
        assert!(
            !shell.palette_click(0, 1, &mut router),
            "a group header is ignored"
        );
        assert!(
            shell.palette_click(2, 1, &mut router),
            "a click selects stop"
        );
        assert_eq!(selected_name(&shell), Some("stop"));

        assert!(
            !shell.palette_scroll(-0.5),
            "half a row back steps nothing yet"
        );
        assert!(shell.palette_scroll(-0.5), "the other half steps back");
        assert_eq!(selected_name(&shell), Some("run"));
    }

    #[test]
    fn a_double_click_on_a_header_runs_nothing() {
        let mut shell = palette_over_two();
        let mut router = RecordingRouter::default();

        assert!(!shell.palette_click(0, 2, &mut router));

        assert_eq!(selected_name(&shell), Some("run"));
        assert!(shell.palette_open(), "the palette stays open");
        assert!(router.routed.is_empty(), "{:?}", router.routed);
    }

    #[test]
    fn the_palette_entry_points_do_nothing_with_the_palette_closed() {
        let mut shell = palette_over_two();
        shell.close_palette();

        assert!(!shell.palette_hover(Some(1)));
        assert!(!shell.palette_click(1, 1, &mut RecordingRouter::default()));
        assert!(!shell.palette_scroll(1.0));
    }
}
