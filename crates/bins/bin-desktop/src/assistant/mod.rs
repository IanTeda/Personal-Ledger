//! The AI assistants module's Desktop half (ADR-0071, #1755): the Views for Settings › AI
//! assistants and its Add, Edit and Revoke assistant Dialogs, `impl AssistantsRouter`, and the
//! device ports `lib-assistant`'s Presenters reach. Every rule, every piece of text, the keymap
//! and the hints are `lib-assistant`'s; this folder draws the view models, routes, and answers
//! the ports.
//!
//! - `device.rs` answers the ports over `lib-config`, the OS random source and gpui.
//! - `hosting.rs` is what the page is hosted over: the device's ports and `lib-mcp`'s server,
//!   installed by the composition root, which the Shell tells of each Ledger opened or closed.
//! - `view/page.rs` is the page Presenter's `PageView`, hosted in the generic `ModulePage` as a
//!   This device page; `view/dialog.rs` is the Dialogs' `DialogView`s.
//! - `router.rs` is the Router and the module's entry point ([`assistants_page`]).

mod device;
mod hosting;
mod router;
mod view;

pub(crate) use device::DesktopClipboard;
pub use device::{AssistantsConfFile, ConfSwitch, OsTokenMint, ToolDomains};
pub use hosting::{AssistantHosting, install};
pub(crate) use hosting::{hosting, ledger_opened, stop, take_uses, take_writes};
pub(crate) use router::assistants_page;

use lib_assistant::presenter::AssistantsPagePresenter;
use lib_assistant::{AssistantId, AssistantPorts};

use crate::dialog_keys::LiveDialogKeys;
use crate::shell::view::module_page::ModulePage;

/// Settings › AI assistants: the page Presenter in the generic page Entity.
pub type AssistantsPage = ModulePage<AssistantsPagePresenter>;

/// What the page's Router is built from: the ports its Dialogs share, the server's port for the
/// address Add shows, and the Dialog keys every Dialog's hints read.
pub struct AssistantsSetup {
    pub ports: AssistantPorts,
    pub port: u16,
    pub dialog_keys: LiveDialogKeys,
}

/// The AI assistants page as the UI tests read it (ADR-0030): the Server block, then the rows A–Z
/// and the selected row's name.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsAssistantsSnapshot {
    /// `Off`, `On · 127.0.0.1:7421` or `Not running`.
    pub server_status: String,
    pub switch_on: bool,
    pub server_reason: Option<String>,
    pub no_ledger: Option<String>,
    pub names: Vec<String>,
    pub ids: Vec<AssistantId>,
    pub access: Vec<String>,
    /// Each row's LAST USED: a date, or `—` until a request passes with its token.
    pub last_used: Vec<String>,
    pub selected: Option<String>,
    pub add_available: bool,
    pub empty: Option<String>,
    pub load_error: Option<String>,
}
