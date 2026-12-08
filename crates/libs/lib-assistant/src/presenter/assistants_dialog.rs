//! The one place an AI assistants Dialog's Presenter is built (#1792): the page asks its Router
//! for an [`AssistantsDialog`], and each Client hands it to [`AssistantsDialog::open`] and only
//! wraps the Presenter it gets in its own View.

use lib_viper::dialog::DialogKeys;

use super::{
    AssistantFormPresenter, ChangePortPresenter, RevokeAssistantPresenter, RotateTokenPresenter,
};
use crate::protocols::{AssistantPorts, AssistantsDialog};

/// An AI assistants Dialog's Presenter, as [`AssistantsDialog::open`] builds it: the Add or Edit
/// assistant form, the Revoke assistant confirmation, the Rotate token Dialog or Change port.
pub enum AssistantsDialogPresenter {
    /// Boxed, as the form is many times the confirmation's size.
    Form(Box<AssistantFormPresenter>),
    Revoke(RevokeAssistantPresenter),
    Rotate(RotateTokenPresenter),
    Port(ChangePortPresenter),
}

impl AssistantsDialog {
    /// This Dialog's Presenter on the shared `ports`, its hints showing `keys`: none for an
    /// Assistant revoked since the page asked for it, or while `assistants.conf` won't read.
    pub fn open(
        self,
        ports: AssistantPorts,
        keys: DialogKeys,
    ) -> Option<AssistantsDialogPresenter> {
        match self {
            Self::AddAssistant => AssistantFormPresenter::add(ports, keys)
                .map(|form| AssistantsDialogPresenter::Form(Box::new(form))),
            Self::EditAssistant(id) => AssistantFormPresenter::edit(ports, id, keys)
                .map(|form| AssistantsDialogPresenter::Form(Box::new(form))),
            Self::RevokeAssistant(id) => RevokeAssistantPresenter::new(ports, id, keys)
                .map(AssistantsDialogPresenter::Revoke),
            Self::RotateToken(id) => {
                RotateTokenPresenter::new(ports, id, keys).map(AssistantsDialogPresenter::Rotate)
            }
            Self::ChangePort => Some(AssistantsDialogPresenter::Port(ChangePortPresenter::new(
                ports, keys,
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::presenter::Presenter as _;

    use super::super::test_support::{dialog_keys, fakes};
    use super::*;
    use crate::AssistantId;
    use crate::interactor::test_support::kept;

    fn open(dialog: AssistantsDialog) -> Option<AssistantsDialogPresenter> {
        let fakes = fakes(vec![kept(1, "Claude Code"), kept(2, "Desk")]);
        dialog.open(fakes.ports, dialog_keys())
    }

    #[test]
    fn add_opens_a_blank_form() {
        let Some(AssistantsDialogPresenter::Form(form)) = open(AssistantsDialog::AddAssistant)
        else {
            panic!("Add opens the form");
        };

        let view = form.view_model();
        assert!(!view.editing);
        assert_eq!(view.name.text, "");
    }

    #[test]
    fn edit_opens_the_form_filled_from_the_assistant() {
        let Some(AssistantsDialogPresenter::Form(form)) =
            open(AssistantsDialog::EditAssistant(AssistantId(2)))
        else {
            panic!("Edit opens the form");
        };

        let view = form.view_model();
        assert!(view.editing);
        assert_eq!(view.name.text, "Desk");
    }

    #[test]
    fn revoke_opens_the_confirmation_naming_the_assistant() {
        let Some(AssistantsDialogPresenter::Revoke(revoke)) =
            open(AssistantsDialog::RevokeAssistant(AssistantId(1)))
        else {
            panic!("Revoke opens the confirmation");
        };

        assert!(revoke.view_model().warning.contains("Claude Code"));
    }

    #[test]
    fn rotate_opens_the_confirmation_naming_the_assistant() {
        let Some(AssistantsDialogPresenter::Rotate(rotate)) =
            open(AssistantsDialog::RotateToken(AssistantId(1)))
        else {
            panic!("Rotate token opens its confirmation");
        };

        assert!(rotate.view_model().warning.contains("Claude Code"));
    }

    #[test]
    fn change_port_opens_on_the_current_port() {
        let Some(AssistantsDialogPresenter::Port(port)) = open(AssistantsDialog::ChangePort) else {
            panic!("Change port opens its Dialog");
        };

        assert_eq!(port.view_model().port.text, "7421");
    }

    #[test]
    fn an_assistant_revoked_since_it_was_asked_for_opens_none() {
        assert!(open(AssistantsDialog::EditAssistant(AssistantId(9))).is_none());
        assert!(open(AssistantsDialog::RevokeAssistant(AssistantId(9))).is_none());
        assert!(open(AssistantsDialog::RotateToken(AssistantId(9))).is_none());
    }
}
