//! `ViewEvent` -- the requests a View makes of `Root`. A View emits one of these with
//! `cx.emit` and never holds a handle to `Root` (ADR-0032): `Root` subscribes to each View
//! and handles every event in one place (`shell/router/view_events.rs`).

use lib_core::{AccountId, BillPlanId, PayeeId, PriceSourceId};
use lib_toast::ToastKind;

use crate::{
    bills::EntryId,
    navigation::nav::{InputMode, Noun},
    period::Period,
    shell::view::dialog_entity::DialogHandle,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewEvent {
    /// Raise a Toast whose Message the View has already resolved to text.
    RaiseToast { kind: ToastKind, text: String },
    /// Open a module's Dialog, an Entity holding its Presenter (`dialog_entity::ModuleDialog::open`).
    HostDialog(DialogHandle),
    /// Open the Transactions destination's Import step on the seeded statement, as `:transactions
    /// import` and `i` do.
    OpenImport,
    /// Make `Noun` the active destination, as the rail or a `g`-jump would.
    Navigate(Noun),
    /// Replace the status message shown in the Shell; `None` clears it.
    SetStatus(Option<String>),
    /// Jump to a record another View owns (ADR-0037): `Root` makes its destination active, then
    /// asks that View to show it.
    Reveal(Reveal),
    /// Enter a mode for something the View has opened itself: an edit in place (Budgets' Plan
    /// cell), its Search box or its filter popover (Transactions). While it lasts, `Root` hands
    /// the View that mode's keys, and `Esc` comes back to the View as `escape`.
    EnterMode(ViewMode),
    /// Leave the mode the View entered, once what it opened is closed.
    ExitMode,
    /// The Display output changed on Settings › Display. It is cross-cutting: `Root` hands it to
    /// the Views that draw with it.
    DisplayChanged(lib_settings::DisplayOutput),
    /// Toasts was saved on or off, on Settings › General or by `:toasts`: `Root` hands it to the
    /// Toasts.
    ToastsChanged(bool),
    /// General's **Test** asked for the Toasts test (DESKTOP-184): `Root` raises it on the Toasts.
    TestToasts,
    /// General's **Change…** asked for the Data folder picker (DESKTOP-187): `Root` opens the file
    /// explorer to pick it, as `:data` does.
    PickDataFolder,
    /// Undo or Redo put back a Data folder that takes effect: `Root` starts `:open` and `:new`
    /// there. No Toast, which belongs to a pick's write.
    DataFolderChanged(std::path::PathBuf),
}

/// A mode a View enters for something it has opened itself: the [`InputMode`]s `Root` hands
/// back to the View rather than reading itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// An edit in place. `Root` hands the View every key first.
    Insert,
    /// The View's Search box. `Root` hands the View every key through `mode_key`.
    Search,
    /// A filter popover. `Root` hands the View every key first.
    Filter,
}

impl ViewMode {
    pub fn input_mode(self) -> InputMode {
        match self {
            Self::Insert => InputMode::Insert,
            Self::Search => InputMode::Search,
            Self::Filter => InputMode::Filter,
        }
    }
}

/// A record one View hands off to the View that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    /// A Bill Schedule entry, selected on the Schedule tab in the period that shows it.
    BillEntry(EntryId),
    /// A Bill Plan, by id, selected on the Planner tab.
    BillPlan(BillPlanId),
    /// The Bills Schedule tab on a period, with no filter hiding its rows.
    BillsPeriod(Period),
    /// An Account, by id, selected on Settings › Accounts.
    Account(AccountId),
    /// A Payee, by id, selected on Settings › Payees.
    Payee(PayeeId),
    /// A Price Source, by id, selected on Settings › Price Sources: the Units page's Open source.
    PriceSource(PriceSourceId),
}

impl Reveal {
    /// The destination that owns the record.
    pub fn noun(self) -> Noun {
        match self {
            Self::BillEntry(_) | Self::BillPlan(_) | Self::BillsPeriod(_) => Noun::Bills,
            Self::Account(_) | Self::Payee(_) | Self::PriceSource(_) => Noun::Settings,
        }
    }
}
