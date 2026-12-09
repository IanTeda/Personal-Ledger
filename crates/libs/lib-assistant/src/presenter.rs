//! One Presenter per AI assistants View (#1741): the page, the Add and Edit assistant form, the
//! Revoke assistant confirmation, the Rotate token Dialog (#1794) and Change port (#1816). Each takes events through `handle` and builds a plain-data view
//! model through `view_model`, its text already localised from [`crate::msg`], so a View only
//! draws, and both Clients host the same Presenters (ADR-0071). They share the ports as
//! [`AssistantPorts`]; the page asks for its Dialogs through the
//! [`AssistantsRouter`](crate::protocols::AssistantsRouter), which builds the Presenter through
//! [`AssistantsDialog::open`](crate::AssistantsDialog::open), and each Dialog closes through
//! `lib-viper`'s `DialogRouter`.
//!
//! The MCP server never reads `assistants.conf`; the Interactors hand it the Assistants afresh on
//! every start, Add, Edit, Revoke and Rotate, so no Presenter does.

mod access;
mod assistant_form;
mod assistants_dialog;
mod assistants_page;
mod assistants_pane;
mod change_port;
mod permissions_page;
mod remove_permission;
mod revoke_assistant;
mod rotate_token;
mod token_step;

use access::{access_summary, domain_label, level_label};
pub use assistant_form::{
    AccessField, ApproveField, AssistantField, AssistantFormEvent, AssistantFormPresenter,
    AssistantFormViewModel, CreatedView, DomainRow,
};
pub use assistants_dialog::AssistantsDialogPresenter;
pub use assistants_page::{
    AssistantRow, AssistantsPageEvent, AssistantsPagePresenter, AssistantsPageViewModel,
    LedgerState, MenuAction, MenuEntry, RowMenu, ServerBlock, ServerState,
};
pub use assistants_pane::{
    AccessGroup, ActivityGroup, ActivityLine, AssistantGroup, AssistantsPane, Fact, PaneButton,
    PaneGroup, ServerGroup,
};
pub use change_port::{ChangePortEvent, ChangePortPresenter, ChangePortViewModel};
pub use permissions_page::{
    PermissionApprove, PermissionDetail, PermissionDomain, PermissionRow, PermissionsFocus,
    PermissionsPageEvent, PermissionsPagePresenter, PermissionsPageViewModel,
};
pub use remove_permission::{
    RemovePermissionEvent, RemovePermissionPresenter, RemovePermissionViewModel,
};
pub use revoke_assistant::{RevokeAssistantEvent, RevokeAssistantPresenter, RevokeViewModel};
pub use rotate_token::{RotateTokenEvent, RotateTokenPresenter, RotateTokenViewModel};

use crate::{Error, msg};

/// The Message for a refusal of Add, Edit, Revoke or Rotate token.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NotFound(_) => msg::assistant_refusal_gone(),
        Error::NotRestricted { path, fix } => {
            msg::assistant_refusal_not_restricted(&path.display().to_string(), fix.mode())
        }
        Error::Unreadable => msg::assistant_refusal_unreadable(),
        Error::NoFile => msg::assistant_refusal_no_file(),
        Error::WriteFailed => msg::assistant_refusal_write_failed(),
        error @ (Error::NameRequired
        | Error::PortOutOfRange
        | Error::SamePort(_)
        | Error::PortOverridden
        | Error::PortTaken { .. }) => {
            debug_assert!(
                false,
                "a blank name only keeps the form from confirming: {error:?}"
            );
            tracing::error!(
                error = ?error,
                "An Assistant write was refused with an error it never returns"
            );
            msg::assistant_refusal_write_failed()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use lib_viper::dialog::{DialogKeys, dialog_keymap};
    use lib_viper::keymap::KeyBindingConfig;

    pub use crate::interactor::test_support::{Fakes, fakes, locale};

    /// The Dialog keys a Dialog's legend reads, bound as `lib-shell`'s defaults bind them.
    pub fn dialog_keys() -> DialogKeys {
        DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()))
    }
}
