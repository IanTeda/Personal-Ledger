//! `impl AssistantsRouter` for the Desktop: each Dialog the page asks for opens as a
//! `ModuleDialog` in the Dialog host through the generic [`PageRouter`], its confirmed outcome
//! landing back on the page.

use gpui::{AppContext as _, Context, Entity};
use lib_assistant::presenter::{AssistantsDialogPresenter, AssistantsPagePresenter};
use lib_assistant::{AssistantsDialog, AssistantsRouter};

use super::{AssistantsPage, AssistantsSetup};
use crate::settings::state::SettingsView;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::PageRouter;
use crate::view::event::ViewEvent;

impl AssistantsRouter for PageRouter<'_, '_, AssistantsPagePresenter> {
    /// Hosts the Presenter `lib-assistant` builds for `dialog`: none for an Assistant revoked
    /// since, or while a configuration file is refused. It clears the status line as the other pages'
    /// Dialogs do.
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool {
        let setup = self.setup;
        let Some(presenter) = dialog.open(setup.ports.clone(), setup.dialog_keys.get()) else {
            return false;
        };
        match presenter {
            AssistantsDialogPresenter::Form(form) => self.open(*form),
            AssistantsDialogPresenter::Revoke(revoke) => self.open(revoke),
            AssistantsDialogPresenter::Rotate(rotate) => self.open(rotate),
            AssistantsDialogPresenter::Port(port) => self.open(port),
        }
        self.cx.emit(ViewEvent::SetStatus(None));
        true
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
