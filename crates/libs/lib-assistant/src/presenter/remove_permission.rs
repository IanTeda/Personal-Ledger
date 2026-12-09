//! Remove from this Ledger (DESKTOP-229, TUI-101): a plain confirmation with no typed-back name.
//! Remove forgets the Assistant's Permission on the Open Ledger, its levels and Approve changes,
//! as one write named for History, so Undo brings it back; the device keeps the Assistant and its
//! token. Cancel changes nothing.

use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::BACK;
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::view::{DialogFrame, DialogHint, Hint};

use crate::interactor::RemovePermission;
use crate::protocols::{PermissionsOutcome, PermissionsPorts};
use crate::{msg, name_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovePermissionEvent {
    /// A Dialog command or typed key: `Enter` removes, and the Dialog has no field to type into.
    Input(DialogInput),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovePermissionViewModel {
    pub frame: DialogFrame,
    /// `Remove Claude Code from teda.pldb? It loses every domain …`.
    pub warning: String,
    /// What stays: the device's Assistant and token, the other Ledgers' Permissions.
    pub keeps: String,
    pub hints: Vec<Hint>,
}

pub struct RemovePermissionPresenter {
    ports: PermissionsPorts,
    keys: DialogKeys,
    /// The name as the Permission keeps it.
    name: String,
}

impl RemovePermissionPresenter {
    /// The confirmation for the Assistant named `name`, or `None` where this Ledger gives it no
    /// Permission.
    pub fn new(ports: PermissionsPorts, name: &str, keys: DialogKeys) -> Option<Self> {
        let key = name_key(name);
        let name = ports
            .permissions
            .borrow()
            .list()
            .into_iter()
            .find(|permission| name_key(&permission.name) == key)?
            .name;
        Some(Self { ports, keys, name })
    }

    fn ledger(&self) -> String {
        self.ports
            .ledger
            .clone()
            .unwrap_or_else(msg::assistant_permissions_this_ledger)
    }

    fn remove(&mut self, router: &mut dyn DialogRouter<PermissionsOutcome>) {
        RemovePermission {
            name: self.name.clone(),
        }
        .run(&mut *self.ports.permissions.borrow_mut());
        router.notify(Notice::Changed(msg::assistant_permissions_changed_removed(
            &self.name,
            &self.ledger(),
        )));
        router.close(Some(PermissionsOutcome::Removed {
            name: self.name.clone(),
        }));
    }
}

impl Presenter for RemovePermissionPresenter {
    type Event = RemovePermissionEvent;
    type ViewModel = RemovePermissionViewModel;
    type Router<'r> = dyn DialogRouter<PermissionsOutcome> + 'r;

    fn handle(&mut self, event: RemovePermissionEvent, router: &mut Self::Router<'_>) {
        match event {
            RemovePermissionEvent::Input(DialogInput::Select | DialogInput::Submit)
            | RemovePermissionEvent::Confirm => self.remove(router),
            RemovePermissionEvent::Input(_) => {}
            RemovePermissionEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> RemovePermissionViewModel {
        let hints = vec![DialogHint::new(
            &[BACK],
            lib_locale::msg::dialog_hint_cancel(),
        )];
        let ledger = self.ledger();
        RemovePermissionViewModel {
            frame: DialogFrame {
                title: msg::assistant_permissions_remove_title(),
                submit: msg::assistant_permissions_remove_submit(),
                can_confirm: true,
                destructive: true,
                hints: hints.clone(),
            },
            warning: msg::assistant_permissions_remove_warning(&self.name, &ledger),
            keeps: msg::assistant_permissions_remove_keeps(&self.name),
            hints: self
                .keys
                .status_legend(lib_locale::msg::dialog_hint_confirm(), &hints),
        }
    }
}

impl DialogPresenter for RemovePermissionPresenter {
    type Outcome = PermissionsOutcome;

    fn input_event(input: DialogInput) -> RemovePermissionEvent {
        RemovePermissionEvent::Input(input)
    }

    fn confirm_event() -> RemovePermissionEvent {
        RemovePermissionEvent::Confirm
    }

    fn cancel_event() -> RemovePermissionEvent {
        RemovePermissionEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_toast::Notify;

    use super::super::test_support::{dialog_keys, fakes};
    use super::*;
    use crate::fake::InMemoryAssistantPermissions;
    use crate::protocols::AssistantPermissions as _;
    use crate::{Access, AssistantPermission};

    #[derive(Default)]
    struct Router {
        closed: Vec<Option<PermissionsOutcome>>,
        notices: Vec<Notice>,
    }

    impl Notify for Router {
        fn notify(&mut self, notice: Notice) {
            self.notices.push(notice);
        }
    }

    impl DialogRouter<PermissionsOutcome> for Router {
        fn close(&mut self, outcome: Option<PermissionsOutcome>) {
            self.closed.push(outcome);
        }
    }

    fn ports() -> (PermissionsPorts, Rc<RefCell<InMemoryAssistantPermissions>>) {
        let fakes = fakes(Vec::new());
        let mut held = InMemoryAssistantPermissions::default();
        held.set_level("Claude Code", "tags", Access::Read);
        let held = Rc::new(RefCell::new(held));
        let ports = PermissionsPorts::over(&fakes.ports, held.clone(), Some("teda.pldb".into()));
        (ports, held)
    }

    #[test]
    fn remove_forgets_the_permission_as_one_change_and_closes_with_its_name() {
        let (ports, held) = ports();
        let mut dialog =
            RemovePermissionPresenter::new(ports, "claude code", dialog_keys()).expect("held");
        assert_eq!(
            dialog.view_model().warning,
            "Remove Claude Code from teda.pldb? It loses every domain on this Ledger at once, and its levels and Approve changes here are forgotten."
        );

        let mut router = Router::default();
        dialog.handle(RemovePermissionEvent::Confirm, &mut router);

        assert_eq!(held.borrow().list(), Vec::<AssistantPermission>::new());
        assert_eq!(
            router.notices,
            [Notice::Changed("Removed Claude Code from teda.pldb".into())]
        );
        assert_eq!(
            router.closed,
            [Some(PermissionsOutcome::Removed {
                name: "Claude Code".into()
            })]
        );
    }

    #[test]
    fn cancel_changes_nothing_and_a_name_with_no_permission_opens_nothing() {
        let (ports, held) = ports();
        assert!(RemovePermissionPresenter::new(ports.clone(), "Desk", dialog_keys()).is_none());

        let mut dialog =
            RemovePermissionPresenter::new(ports, "Claude Code", dialog_keys()).expect("held");
        let mut router = Router::default();
        dialog.handle(RemovePermissionEvent::Cancel, &mut router);

        assert_eq!(held.borrow().list().len(), 1);
        assert_eq!(router.closed, [None]);
    }
}
