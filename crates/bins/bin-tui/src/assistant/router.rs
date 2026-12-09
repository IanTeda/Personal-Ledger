//! `impl AssistantsRouter` for the TUI. A Presenter's `handle` can't reach the host it runs in, so
//! the Router collects what it asked for (a Dialog to open, the open one to close, Toasts) and the
//! host applies them once `handle` returns. Built for each call, as the Units' is.

use lib_assistant::{AssistantPorts, AssistantsDialog, AssistantsOutcome, AssistantsRouter};
use lib_shell::DialogCommand;
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::dialog::{DialogKeys, DialogRouter};
use lib_viper::keymap::Keymap;

use super::dialog::Dialog;

pub(super) struct Router<'a> {
    ports: AssistantPorts,
    keys: DialogKeys,
    toasts: &'a mut Vec<(ToastKind, String)>,
    pub(super) opened: Option<Dialog>,
    /// Set once the open Dialog asked to close, with its confirmed outcome or `None` on cancel.
    pub(super) closed: Option<Option<AssistantsOutcome>>,
}

pub(super) fn router<'a>(
    ports: &AssistantPorts,
    dialog_keymap: &Keymap<DialogCommand>,
    toasts: &'a mut Vec<(ToastKind, String)>,
) -> Router<'a> {
    Router {
        ports: ports.clone(),
        keys: DialogKeys::of(dialog_keymap),
        toasts,
        opened: None,
        closed: None,
    }
}

impl AssistantsRouter for Router<'_> {
    /// Wraps the Presenter `lib-assistant` builds for `dialog` in its View: none for an Assistant
    /// revoked since, or while a configuration file is refused.
    fn open_dialog(&mut self, dialog: AssistantsDialog) -> bool {
        self.opened = dialog
            .open(self.ports.clone(), self.keys.clone())
            .map(Dialog::from);
        self.opened.is_some()
    }
}

impl DialogRouter<AssistantsOutcome> for Router<'_> {
    fn close(&mut self, outcome: Option<AssistantsOutcome>) {
        self.closed = Some(outcome);
    }
}

impl Notify for Router<'_> {
    /// The TUI's status line has no message slot, so a status reads as an Info Toast, as the Units
    /// Router's does. The Shell's own `Notice::Status` sites report an Assistant's write outside
    /// any page, to the status line.
    fn notify(&mut self, notice: Notice) {
        self.toasts.push(match notice {
            Notice::Toast(kind, text) => (kind, text),
            Notice::Status(text) => (ToastKind::Info, text),
            // The TUI keeps no History.
            Notice::Changed(_) => return,
        });
    }
}
