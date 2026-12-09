//! Settings › Permissions' Desktop half (#1831, ADR-0076): the `lib-assistant` Permissions page
//! Presenter hosted as a This Ledger page, its Remove from this Ledger Dialog, and the Router that
//! opens it. Every rule, piece of text and key is `lib-assistant`'s; this folder draws and routes.
//!
//! - `page.rs` is the page Presenter's `PageView`, repainting on
//!   `LedgerChanged { AssistantPermissions }` so Undo and an Assistant's use show at once.
//! - `render.rs` draws the list over the selected Assistant's domains (DESKTOP-226's stacked
//!   arrangement, at every Window Size), and `remove.rs` the Dialog.
//!
//! The ports are the Open Ledger's `LedgerPorts::assistant_permissions()` beside the device's
//! Assistants and domains from the installed hosting, so the page lists what the server serves.

mod page;
mod remove;
mod render;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AppContext as _, Entity};
use lib_assistant::presenter::{PermissionsPagePresenter, RemovePermissionPresenter};
use lib_assistant::{PermissionsPorts, PermissionsRouter};
use lib_core::configuration::KeyBindingConfig;

use crate::announcer::Announcer;
use crate::dialog_keys::LiveDialogKeys;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::{Built, PageRouter};

/// Settings › Permissions: the page Presenter in the generic page Entity.
pub type PermissionsPage = ModulePage<PermissionsPagePresenter>;

/// What the page's Router is built from: the ports Remove from this Ledger opens on, and the
/// Dialog keys its hints read.
pub struct PermissionsSetup {
    pub ports: PermissionsPorts,
    pub dialog_keys: LiveDialogKeys,
}

impl PermissionsSetup {
    /// The page's Presenter over the Open Ledger's `permissions`, its file named `ledger`, and the
    /// installed hosting's Assistants and domains, its keys from `config`.
    pub fn new(
        permissions: Rc<RefCell<dyn lib_assistant::AssistantPermissions>>,
        ledger: Option<String>,
        dialog_keys: LiveDialogKeys,
        config: &KeyBindingConfig,
        cx: &gpui::App,
    ) -> (PermissionsPagePresenter, Self) {
        let ports = super::hosting(cx).permissions(permissions, ledger);
        let presenter = PermissionsPagePresenter::new(ports.clone(), config);
        (presenter, Self { ports, dialog_keys })
    }
}

/// The Permissions page as the UI tests read it (ADR-0030): the rows A–Z, the selection and the
/// selected Assistant's levels.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPermissionsSnapshot {
    pub names: Vec<String>,
    pub summaries: Vec<String>,
    pub last_used: Vec<String>,
    /// Each row's `not on this device` tag.
    pub not_on_device: Vec<bool>,
    pub selected: Option<String>,
    /// `Assistants` or `Domains`.
    pub focus: String,
    /// The selected Assistant's level per domain, `key=Level`.
    pub levels: Vec<String>,
    /// The domain the keyboard is on, while the domains are focused.
    pub focused_domain: Option<String>,
    pub approve: Option<lib_assistant::Approval>,
    pub approve_dim: bool,
    /// Whether **Remove from this Ledger…** shows.
    pub remove: bool,
    pub count: String,
}

impl PermissionsRouter for PageRouter<'_, '_, PermissionsPagePresenter> {
    /// Hosts Remove from this Ledger on `name`; none where it has no Permission. It clears the
    /// status line as the other pages' Dialogs do.
    fn open_remove(&mut self, name: &str) -> bool {
        let setup = self.setup;
        let Some(dialog) =
            RemovePermissionPresenter::new(setup.ports.clone(), name, setup.dialog_keys.get())
        else {
            return false;
        };
        self.open(dialog);
        self.cx.emit(crate::view::event::ViewEvent::SetStatus(None));
        true
    }
}

/// The module's entry point: Settings › Permissions, repainting on `announcer`'s Assistant
/// Permissions.
pub fn permissions_page(
    (presenter, setup): Built<PermissionsPagePresenter>,
    announcer: &Entity<Announcer>,
    cx: &mut gpui::App,
) -> Entity<PermissionsPage> {
    cx.new(|cx| ModulePage::new(presenter, setup, announcer, cx))
}
