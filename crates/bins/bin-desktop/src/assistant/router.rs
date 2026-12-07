//! `impl AssistantsRouter` for the Desktop: each Dialog the page asks for opens as a
//! `ModuleDialog` in the Dialog host through the generic [`PageRouter`], its confirmed outcome
//! landing back on the page.

use gpui::{AppContext as _, Context, Entity};
use lib_assistant::presenter::{
    AssistantFormPresenter, AssistantsPagePresenter, RevokeAssistantPresenter,
};
use lib_assistant::{AssistantsDialog, AssistantsRouter};

use super::{AssistantsPage, AssistantsSetup};
use crate::settings::state::SettingsView;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::PageRouter;
use crate::view::event::ViewEvent;

impl AssistantsRouter for PageRouter<'_, '_, AssistantsPagePresenter> {
    /// Builds `dialog`'s Presenter on the shared ports: none for an Assistant revoked since, or
    /// while `assistants.conf` won't read. It clears the status line as the other pages' Dialogs
    /// do.
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool {
        let setup = self.setup;
        let keys = setup.dialog_keys.get();
        let ports = setup.ports.clone();
        let opened = match dialog {
            AssistantsDialog::AddAssistant => {
                AssistantFormPresenter::add(ports, setup.port, keys).map(|form| self.open(form))
            }
            AssistantsDialog::EditAssistant(id) => {
                AssistantFormPresenter::edit(ports, id, keys).map(|form| self.open(form))
            }
            AssistantsDialog::RevokeAssistant(id) => {
                RevokeAssistantPresenter::new(ports, id, keys).map(|revoke| self.open(revoke))
            }
        };
        if opened.is_some() {
            self.cx.emit(ViewEvent::SetStatus(None));
        }
        opened.is_some()
    }
}

/// The module's entry point: its Settings page, `presenter` routed over `setup`. It reads no
/// Ledger, so it stands before one opens, as the other This device pages do.
pub(crate) fn assistants_page(
    presenter: AssistantsPagePresenter,
    setup: AssistantsSetup,
    cx: &mut Context<'_, SettingsView>,
) -> Entity<AssistantsPage> {
    cx.new(|cx| ModulePage::detached(presenter, setup, cx))
}
