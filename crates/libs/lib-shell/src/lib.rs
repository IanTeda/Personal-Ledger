//! The Shell: the frame every View and module is hosted in, as a toolkit-free VIPER module
//! (`docs/development/viper-architecture.md`, ADR-0048). Its Presenter decides what the frame
//! does and asks the Client's root Router to act; the Client keeps every timer and delivers each
//! tick as an input, so the Presenter never reads time itself and its tests stay deterministic.
//!
//! It grows ticket by ticket (#820). It holds what the frame shows: the status line, the Toast
//! stack and history (`lib-toast`'s model) and where the person is ([`NavState`]: the [`Noun`]
//! showing, focus and the input mode), with the Shell's own status-line hints keyed as the global
//! keymap binds them now ([`ShellViewModel`]). It holds the [`Clock`](lib_core::Clock) and the
//! month turn: on a [`ShellInput::DayTick`] that reads a new calendar month, it calls
//! [`ShellRouter::month_turned`]. It knows whether a Dialog is open, and holds the Dialog keymap
//! every Dialog's keys resolve through ([`dialog`]). It holds the global keymap and resolves each
//! key the Client offers it ([`keymap`], [`ShellPresenter::key`]), with the `g` prefix the Client's
//! timer ends ([`ShellInput::PrefixExpired`]), and owns the [`Noun`] and [`ActiveView`] the Client
//! navigates by ([`navigation`]). It runs each global command itself, inside the input the Client is
//! handling, and reaches a View or the frame through [`ShellRouter`]'s typed methods
//! ([`ShellPresenter::command`]). It holds the command palette ([`palette`]): its input, matching,
//! selection and history, over the Commands the Client lists, running its own and handing the
//! Client's to the Router ([`PaletteEffect`]). It holds the file explorer
//! behind `:open` and `:new` ([`explorer`]), reading folders through [`LedgerFolders`]. A Notice from a View not
//! yet a module and a failed write pass through it to the Router. It holds the rail's badge counts, read through [`ShellRailCounts`]
//! after each input while a Ledger is open. It holds the [`History`] the global `undo` and `redo` step
//! through, reaching the Client through [`ShellRouter::step`] with a [`Step`]. A Command the Client
//! hasn't built ([`Unavailable::NotYetBuilt`]) shows where it will be ([`Verdict`]): its screen's
//! placeholder where the Client draws one, or the "not yet built" Dialog over the View
//! ([`not_yet_built`]). No module depends on it; only the
//! bins and the adapter answering that port do.

mod client_command;
pub mod dialog;
mod error;
pub mod explorer;
pub mod fake;
pub mod help;
pub mod history;
pub mod keymap;
pub mod nav;
pub mod navigation;
pub mod not_yet_built;
pub mod palette;
pub mod presenter;
pub mod protocols;
pub mod rail;
pub mod toast_history;
pub mod trail;
pub mod window_size;

pub use client_command::ClientCommand;
pub use dialog::{DialogCommand, dialog_keymap};
pub use error::{Error, Result};
pub use explorer::{
    EntryKind, ExplorerChoice, ExplorerFilter, ExplorerFilters, ExplorerMode, ExplorerOutcome,
    ExplorerRow, ExplorerViewModel, FolderEntry, LedgerFolders,
};
pub use help::{HelpEvent, HelpGroup, HelpPresenter, HelpViewModel};
pub use history::{Entry, History, HistoryRow, HistoryViewModel, Step, Stepped, Steps};
pub use keymap::{ShellCommand, global_keymap};
pub use nav::{ContextSelection, FocusZone, InputMode, NavState};
pub use navigation::{ActiveView, Movement, Noun};
pub use not_yet_built::{NotYetBuiltEvent, NotYetBuiltPresenter, NotYetBuiltViewModel};
pub use palette::{
    Availability, CommandGroup, Destination, Listing, PaletteColumns, PaletteEffect, PaletteEntry,
    PaletteEntryRow, PaletteHint, PaletteKeys, PaletteOutcome, PaletteRow, PaletteRun,
    PaletteViewModel, Thumb, Unavailable, Verdict, fit_name_column, global_listings, page_listings,
    signature,
};
pub use presenter::{
    DialogInput, NavInput, ShellInput, ShellKey, ShellPresenter, ShellViewModel, ToastInput,
};
pub use protocols::{
    Arrival, PaletteRecords, RailCounts, ShellDialog, ShellRailCounts, ShellRouter,
};
pub use rail::RailMode;
pub use toast_history::{
    ToastHistoryEvent, ToastHistoryPresenter, ToastHistoryRow, ToastHistoryViewModel,
};
pub use trail::{Place, Trail};
pub use window_size::WindowSize;

/// The kinds of record [`PaletteRecords`] answers for, so its implementer names them here.
pub use lib_viper::keymap::RecordKind;
/// What every status-line hint is, the Shell's own and each module's, so the bins name it here.
pub use lib_viper::view::Hint;
