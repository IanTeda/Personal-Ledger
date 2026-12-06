//! The Shell's gpui View state, which `Root` owns as its `state` field: the hosted Dialog Entity
//! and its Subscription, the collapsed rail's hover tooltip and its generation, and whether the top
//! bar's History list is open and which of its rows the pointer is over. These are gpui View state, not a stand-in for Presenter
//! state, so they do not move into `lib_shell` and do not become Entities (ADR-0032). The status
//! message, the Toasts, focus, modes, the rail's `b` override and the Dialog keymap are the Shell's
//! Presenter's (`lib_shell`), and so is the command palette's input, selection and history (#1063):
//! only its row list's scroll handle is View state here. So is the file explorer's (#1064): its
//! row list's scroll handle is the one piece of it here.

use crate::{
    navigation::nav::Noun,
    shell::view::{dialog_entity::DialogHandle, topbar::HistoryPick},
};

pub(crate) struct ShellState {
    /// The file explorer's row list scroll, back at the top on each folder it browses.
    pub(crate) explorer_scroll: gpui::ScrollHandle,
    /// The folder the explorer's scroll belongs to, so a new one starts at the top.
    pub(crate) explorer_folder: Option<std::path::PathBuf>,
    /// The collapsed primary rail's row whose hover has settled past
    /// `TOOLTIP_REVEAL_DELAY` -- `None` while nothing's hovered, the delay hasn't elapsed
    /// yet, or the rail isn't collapsed (see `shell::view::rail::primary::PrimaryRail`, which only wires
    /// hover at all in its collapsed rendering).
    pub(crate) collapsed_rail_tooltip: Option<Noun>,
    /// Bumped on every hover transition; a pending reveal timer checks this against the value
    /// it captured before applying, so hovering a second row (or leaving the rail entirely)
    /// before the first row's delay elapses can't reveal the wrong tooltip.
    pub(crate) hover_generation: u64,
    /// Start Sidebar minimised as the configuration held it at launch: the primary rail reads it
    /// once, so a write, an undo or a redo of the key waits for the next start (#1279).
    pub(crate) start_sidebar_minimised: bool,
    /// The open module Dialog, an Entity holding its Presenter (`crate::shell::view::dialog_entity`),
    /// and the subscription that closes it once its Presenter does. Only `Root::host_dialog` and
    /// `Root::close_dialog` change it, so `NavState::mode` is `InputMode::Dialog` for exactly as
    /// long as this is `Some`.
    pub(crate) hosted: Option<(DialogHandle, gpui::Subscription)>,
    /// The top bar's History list below Undo is open.
    pub(crate) undo_menu_open: bool,
    /// The History row the pointer is over, if the list is open.
    pub(crate) undo_hover: Option<HistoryPick>,
    /// A trackpad's smooth scroll over the palette's rows not yet a whole row's height, carried
    /// to the next delta so the deltas add up to one step per row.
    pub(crate) palette_wheel: gpui::Pixels,
}
