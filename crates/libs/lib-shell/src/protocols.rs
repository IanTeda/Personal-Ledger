//! What the Shell's Presenter asks of the Client: the root Router, which the bin implements, and
//! the rail's badge counts and the palette's record names, which the bin answers from the open
//! Ledger's stores.

use std::path::Path;

use lib_core::Date;
use lib_core::RowID;
use lib_toast::Notify;
use lib_viper::keymap::RecordKind;

use crate::explorer::LedgerFolders;
use crate::help::{HelpGroup, HelpPresenter};
use crate::navigation::{Movement, Noun};
use crate::not_yet_built::NotYetBuiltPresenter;
use crate::palette::PaletteRun;
use crate::toast_history::ToastHistoryPresenter;
use crate::window_size::WindowSize;

/// A Dialog of the Shell's own, whose Presenter the Shell builds and the Client hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellDialog {
    Help(HelpPresenter),
    ToastHistory(ToastHistoryPresenter),
    /// What a Command not yet built shows over the View, when it belongs to no screen not yet
    /// built.
    NotYetBuilt(NotYetBuiltPresenter),
}

/// The Client's root Router, which acts on what the Shell's Presenter decides, each call inside the
/// input the Presenter is handling, so one commit covers whatever the key ran. The Presenter runs
/// the commands that change only its own state (focus, Insert, a jump, the palette, Help and the
/// Toast history) and calls a typed method here for each that reaches a View or the frame. A View
/// is named by the [`Noun`] showing, since where the person is lives in the Presenter.
///
/// It takes the Shell's Notices as every module Router does (ADR-0048), queueing them with theirs
/// for the Client to show on the Presenter once the input is handled.
pub trait ShellRouter: Notify {
    /// What the Client's storage reports when a write fails. The Client's own, since the Shell
    /// is toolkit-free and storage-free and can't name it.
    type Failure;

    /// What one of the Client's palette Commands does ([`crate::PaletteEffect::Client`]).
    type Effect;

    /// What reverses one History entry's change, the Client's own, since the Shell can't name a
    /// Ledger's or the Configuration's writes ([`crate::History`]).
    type Reversal;

    /// The Client's place in Settings, which its Settings frame owns and the Back/Forward history
    /// holds snapshots of ([`crate::Place`]).
    type SettingsPlace;

    /// The Client's Settings page, which a palette Command's [`crate::Destination::Settings`]
    /// names.
    type SettingsPage;

    /// Where in Settings the person is now, as the Settings frame holds it: read live each time the
    /// history takes a snapshot of it, so nothing the Shell keeps can drift from it (#1954).
    fn settings_place(&self) -> Self::SettingsPlace;

    /// The place in Settings that shows `page`, which a palette Command run from another View
    /// lands on ([`Arrival::Landed`]). The Client's to say, since the Shell can't build its place
    /// from its page (#1951).
    fn settings_place_of(&self, page: Self::SettingsPage) -> Self::SettingsPlace;

    /// The Clock has crossed into a new calendar month, now `today`: generate its Bill Schedule
    /// and move every View dated by the month on to it.
    fn month_turned(&mut self, today: Date);

    /// A write the Client committed failed: put what it named back as stored and tell the person
    /// at once, with an Error Toast (ADR-0046).
    fn write_failed(&mut self, failure: Self::Failure);

    /// Steps `reversal` the way `step` goes: Undo puts back what it changed, Redo makes the change
    /// again. One that didn't apply stays on the History where it was, and returns why; the Shell
    /// words it on the status line.
    fn step(&mut self, reversal: &Self::Reversal, step: crate::Step) -> crate::Result<()>;

    /// A prefix was followed by a key that finishes no sequence (`g x`): say so on the status
    /// line.
    fn not_a_jump(&mut self, sequence: String);

    /// Whether a Ledger is open, which a noun or Command needing one is refused without.
    fn ledger_open(&self) -> bool;

    /// Something that needs a Ledger was refused with none open: say so on the status line.
    fn refused_without_ledger(&mut self);

    /// `b`: the frame drops what hangs off the rail's shape (its hover tooltip) and says the
    /// Window Size it draws at and whether the rail starts hidden there, for the Shell to flip.
    fn toggle_rail(&mut self) -> (WindowSize, bool);

    /// `:exit` or its key: quits the app, as the Client's own close does.
    fn quit(&mut self);

    /// `:toasts toggle`: sets the Toasts Preference to `on`, as Settings' Toasts row does, which
    /// the Client hands back to the Shell's Toasts once written.
    fn set_toasts(&mut self, on: bool);

    /// `esc`: the View showing `noun` backs out of whatever of its own is open. Whether it took
    /// the key.
    fn view_back(&mut self, noun: Noun) -> bool;

    /// The View's part of a movement, while it has focus: the rails' are the Shell's.
    fn move_selection(&mut self, noun: Noun, movement: Movement);

    /// How many rows the context rail lists beside `noun`, which its movement steps through.
    fn context_rail_count(&self, noun: Noun) -> usize;

    /// The person arrived on a View, as `arrival` says how: the one door every way onto a View
    /// goes through, called by the Shell's Presenter once per input (#1955). The View's scroll
    /// goes back to the top, and the View is cued as the arrival asks.
    fn arrive(&mut self, arrival: Arrival<Self::SettingsPlace>);

    /// The keys the View showing `noun` adds to the Help Dialog, if any.
    fn help_group(&mut self, noun: Noun) -> Option<HelpGroup>;

    /// Hosts one of the Shell's own Dialogs over the View: Help, the Toast history, or the "not
    /// yet built" Dialog a Command the Client hasn't built opens.
    fn host_dialog(&mut self, dialog: ShellDialog);

    /// `:close`: closes the Open Ledger. The Shell lands on the Dashboard after.
    fn close_ledger(&mut self);

    /// Runs one of the Client's palette Commands, its destination already showing.
    fn run_effect(&mut self, run: PaletteRun<Self::Effect>);

    /// The folders the file explorer reads.
    fn folders(&self) -> &dyn LedgerFolders;

    /// The file explorer chose the Ledger file at `path`: opens it in place of the Open Ledger.
    /// Whether it opened; one that didn't says why, with an Error Toast.
    fn open_ledger(&mut self, path: &Path) -> bool;

    /// `:new`'s file explorer chose `path`: creates a Ledger file there and opens it. Whether it
    /// opened. A Client that asks first (the Desktop's Create ledger Dialog) returns `false` and
    /// reports the open later through `Presenter::explorer_chosen`.
    fn create_ledger(&mut self, path: &Path) -> bool;

    /// The folder picker picked `folder` as the Data folder: has it written, by the one place that
    /// writes it, which says how that went. Whether `folder` is now the Data folder in effect, so
    /// `:open` and `:new` start there: only when the write applied, not when it was already the
    /// folder shown, when a source above the configuration file still sets it, or when it wasn't
    /// written. lib-shell can't reach `lib-settings`, so the Desktop maps General's outcome to this
    /// `bool` in one place, `DataFolderOutcome::in_effect`.
    fn set_data_folder(&mut self, folder: &Path) -> bool;
}

/// How the person arrived on a View, which [`ShellRouter::arrive`] cues it with. `S` is the
/// Client's place in Settings ([`ShellRouter::SettingsPlace`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival<S> {
    /// Onto another noun: from the rail, `g`, a palette noun, a browse-commit, or a Back or Forward
    /// onto a noun's place. The View resumes what it showed when left.
    Entered(Noun),
    /// A jump onto the noun already showing: the View goes home, Settings to its index.
    Reentered(Noun),
    /// A Back or Forward onto a place in Settings, from another View or inside Settings: the
    /// Settings frame restores it.
    Returned(S),
    /// An arrival whose hand-off or effect opens what it shows, so the View resumes nothing. For
    /// every View but Settings it is the same as [`Self::Entered`].
    Opening(Noun),
    /// An arrival on Settings from another View that names its place (a palette Command on a
    /// Settings page, a Reveal of a record a Settings page owns): the one way a page lands from
    /// another View, which the Settings frame shows without announcing a move.
    Landed(S),
}

impl<S> Arrival<S> {
    /// The noun arrived on: a place in Settings is Settings'.
    pub fn noun(&self) -> Noun {
        match self {
            Self::Entered(noun) | Self::Reentered(noun) | Self::Opening(noun) => *noun,
            Self::Returned(_) | Self::Landed(_) => Noun::Settings,
        }
    }
}

/// A Back or Forward onto `place`: a noun's is entered, a place in Settings returned to.
impl<S> From<crate::trail::Place<S>> for Arrival<S> {
    fn from(place: crate::trail::Place<S>) -> Self {
        match place {
            crate::trail::Place::Settings(place) => Self::Returned(place),
            crate::trail::Place::Noun(noun) => Self::Entered(noun),
        }
    }
}

/// The counts the primary rail's badges show, each worked out by the domain that owns its rule.
/// A zero draws no badge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RailCounts {
    /// The Bills badge: how many Bill Schedule entries need attention.
    pub bills_attention: usize,
    /// The Budgets badge: how many of the default Budget's Categories are over this month.
    pub budgets_over: usize,
    /// The Documents badge: how many Documents wait in the Inbox.
    pub documents_inbox: usize,
}

/// The rail's badge counts on `today`, read from the open Ledger. The Shell depends on no feature
/// crate, so it receives each count through this port rather than reaching the rules itself.
pub trait ShellRailCounts {
    fn rail_counts(&self, today: Date) -> RailCounts;
}

/// The records a record Argument names (`accounts delete Home Loan`), read from the open Ledger:
/// each of `kind`'s records as its name and id, inactive ones included, in any order. The Shell
/// depends on no feature crate, so it reads them through this one port, whether or not the page
/// the Command runs on is hosted. A Unit is named by its code.
pub trait PaletteRecords {
    fn palette_records(&self, kind: RecordKind) -> Vec<(String, RowID)>;
}
