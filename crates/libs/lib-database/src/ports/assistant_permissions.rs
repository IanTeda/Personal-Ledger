//! `lib-assistant`'s [`AssistantPermissions`] port over the Assistant Permissions store (ADR-0076):
//! each name found by its name key among the store's rows, and a set on a name with none adding
//! a row of its own, so the store keeps rows only by id.

use lib_assistant::{Access, Approval, AssistantPermission, AssistantPermissions, name_key};
use lib_core::{Date, RowID};

use crate::adapter::assistant_permissions::StoredPermission;
use crate::adapter::store::SharedAssistantPermissionsStore;

/// The Permissions over the shared store. A write reaches the store's recorder, so the commit names
/// [`Domain::AssistantPermissions`](crate::Domain::AssistantPermissions) and a set or a remove is a
/// History entry.
pub(crate) struct StoredAssistantPermissionsPorts(SharedAssistantPermissionsStore);

impl StoredAssistantPermissionsPorts {
    pub(crate) fn new(store: SharedAssistantPermissionsStore) -> Self {
        Self(store)
    }

    /// `name`'s row, if it has one.
    fn held(&self, name: &str) -> Option<StoredPermission> {
        let key = name_key(name);
        self.0
            .borrow()
            .permissions()
            .iter()
            .find(|row| name_key(&row.permission.name) == key)
            .cloned()
    }

    /// Writes `name`'s Permission as `change` leaves it, starting a new one where it has none.
    fn change(&mut self, name: &str, change: impl FnOnce(&mut AssistantPermission)) {
        let mut row = self.held(name).unwrap_or_else(|| StoredPermission {
            id: RowID::new(),
            permission: AssistantPermission::new(name),
        });
        change(&mut row.permission);
        self.0.borrow_mut().upsert_permission(row);
    }
}

impl AssistantPermissions for StoredAssistantPermissionsPorts {
    fn list(&self) -> Vec<AssistantPermission> {
        self.0
            .borrow()
            .permissions()
            .iter()
            .map(|row| row.permission.clone())
            .collect()
    }

    fn set_level(&mut self, name: &str, domain: &str, level: Access) {
        self.change(name, |permission| permission.levels.set(domain, level));
    }

    fn set_approve(&mut self, name: &str, approve: Approval) {
        self.change(name, |permission| permission.approve = approve);
    }

    fn remove(&mut self, name: &str) {
        if let Some(row) = self.held(name) {
            self.0.borrow_mut().delete_permission(row.id);
        }
    }

    fn record_use(&mut self, name: &str, date: Date) {
        if let Some(row) = self.held(name) {
            self.0.borrow_mut().record_use(row.id, date);
        }
    }
}

/// History and the commit over the Sample Ledger's ports, in memory and from a Ledger file alike.
#[cfg(test)]
mod tests {
    use lib_shell::Step;

    use super::*;
    use crate::ports::test_support;
    use crate::{Domain, LedgerPorts};

    fn day(text: &str) -> Date {
        text.parse().expect("an ISO date in the test")
    }

    fn levels_and_history_round_trip(ports: &LedgerPorts) {
        let permissions = ports.assistant_permissions();
        let before = permissions.borrow().list();
        let _ = ports.take_reversal();

        permissions
            .borrow_mut()
            .set_level("claude code", "bills", Access::ReadWrite);
        assert_eq!(
            ports.commit().commit().wrote,
            [Domain::AssistantPermissions]
        );
        let reversal = ports.take_reversal().expect("a set is a History entry");
        assert_eq!(reversal.domains(), [Domain::AssistantPermissions]);

        permissions
            .borrow_mut()
            .record_use("Claude Code", day("2026-09-19"));
        ports.commit().commit();
        assert_eq!(ports.take_reversal(), None, "a use makes no History entry");

        ports.step(&reversal, Step::Undo);
        ports.commit().commit();
        let undone = permissions.borrow().list();
        assert_eq!(undone.len(), before.len());
        assert_eq!(undone[0].levels, before[0].levels);
        assert_eq!(
            undone[0].last_used,
            Some(day("2026-09-19")),
            "Undo leaves Last used as it is"
        );

        permissions
            .borrow_mut()
            .set_approve("New one", Approval::Auto);
        permissions.borrow_mut().remove("Claude Code");
        assert_eq!(
            ports.commit().commit().wrote,
            [Domain::AssistantPermissions]
        );
        let reversal = ports
            .take_reversal()
            .expect("a set and a remove are an entry");
        ports.step(&reversal, Step::Undo);
        ports.commit().commit();
        let names: Vec<String> = permissions
            .borrow()
            .list()
            .into_iter()
            .map(|permission| permission.name)
            .collect();
        assert_eq!(names, ["Claude Code"]);
    }

    #[test]
    fn a_set_is_a_history_entry_and_a_use_is_not_in_memory() {
        levels_and_history_round_trip(&test_support::fakes());
    }

    #[test]
    fn a_set_is_a_history_entry_and_a_use_is_not_from_a_ledger_file() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        levels_and_history_round_trip(&test_support::file(dir.path()));
    }
}
