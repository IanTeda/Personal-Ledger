//! The AI assistants module's Desktop half (ADR-0071, #1755): the Views for Settings › AI
//! assistants and its Add and Revoke assistant, Rotate token and Change port Dialogs, `impl AssistantsRouter`, and the
//! clipboard. Every rule, every piece of text, the keymap and the hints are `lib-assistant`'s, and
//! the other device ports and the hosting `lib-mcp`'s; this folder draws the view models, routes,
//! and answers the clipboard.
//!
//! - `clipboard.rs` answers the `Clipboard` port over gpui's.
//! - `hosting.rs` installs `lib-mcp`'s `AssistantHosting` with the bound tools the Shell runs its
//!   writes on, as a gpui `Global`, which the Shell tells of each Ledger opened or closed.
//! - `view/page.rs` is the page Presenter's `PageView`, hosted in the generic `ModulePage` as a
//!   This device page; `view/dialog.rs` is the Dialogs' `DialogView`s.
//! - `router.rs` is the Router and the module's entry point ([`assistants_page`]).

mod clipboard;
mod hosting;
mod permissions;
mod router;
mod view;

pub(crate) use clipboard::DesktopClipboard;
pub use hosting::{device_tools, install};
pub(crate) use hosting::{hosting, stop, take_used, take_writes};
pub use permissions::{
    PermissionsPage, PermissionsSetup, SettingsPermissionsSnapshot, permissions_page,
};
pub(crate) use router::assistants_page;

use lib_assistant::AssistantPorts;
use lib_assistant::presenter::AssistantsPagePresenter;

use crate::dialog_keys::LiveDialogKeys;
use crate::shell::view::module_page::ModulePage;

/// Settings › AI assistants: the page Presenter in the generic page Entity.
pub type AssistantsPage = ModulePage<AssistantsPagePresenter>;

/// What the page's Router is built from: the ports its Dialogs share and the Dialog keys every
/// Dialog's hints read.
pub struct AssistantsSetup {
    pub ports: AssistantPorts,
    pub dialog_keys: LiveDialogKeys,
}

/// The AI assistants page as the UI tests read it (ADR-0030): the Server block, then the rows A–Z
/// and the selected row's name.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsAssistantsSnapshot {
    /// `Off`, `On` or `Not running`.
    pub server_status: String,
    /// The Port row, `7421`, and the Address row, `http://127.0.0.1:7421/mcp`.
    pub port: String,
    pub address: String,
    /// `This device only`.
    pub reachable: String,
    pub switch_on: bool,
    /// The note under the switch while an environment variable sets it.
    pub server_overridden: Option<String>,
    pub server_reason: Option<String>,
    pub no_ledger: Option<String>,
    pub names: Vec<String>,
    /// Each row's ADDED.
    pub added: Vec<String>,
    /// Each row's Override tag, `set by <file>`, or `None` for the user's own Assistant.
    pub overridden: Vec<Option<String>>,
    /// The line under the heading pointing to This Ledger › Permissions, whole.
    pub permissions_link: String,
    pub selected: Option<String>,
    pub add_available: bool,
    pub empty: Option<String>,
    pub load_error: Option<String>,
    /// The slugs of the open row menu's entries, `None` while no menu is open.
    pub menu: Option<Vec<&'static str>>,
    /// The detail pane, while docked at X-Large.
    pub pane: Option<lib_assistant::presenter::AssistantsPane>,
}
