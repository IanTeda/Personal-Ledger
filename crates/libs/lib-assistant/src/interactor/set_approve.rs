use crate::protocols::AssistantPermissions;
use crate::{Access, Approval, Error, Result};

/// Set the Approve changes of the Assistant named `name` on the Open Ledger's Assistant Permission
/// (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetApprove {
    pub name: String,
    pub approve: Approval,
}

impl SetApprove {
    /// Writes Approve changes. Refuses while no domain is on Read & write; a value the Permission
    /// already has writes nothing.
    pub fn run(self, permissions: &mut dyn AssistantPermissions) -> Result<()> {
        let outcome = self.apply(permissions);
        match &outcome {
            Ok(()) => tracing::info!("Set an Assistant's Approve changes on the Ledger"),
            Err(refusal) => {
                tracing::info!(%refusal, "Refused to set an Assistant's Approve changes on the Ledger");
            }
        }
        outcome
    }

    fn apply(&self, permissions: &mut dyn AssistantPermissions) -> Result<()> {
        let key = lib_core::assistant_name::name_key(&self.name);
        let held = permissions
            .list()
            .into_iter()
            .find(|permission| lib_core::assistant_name::name_key(&permission.name) == key);
        let current = held
            .as_ref()
            .map_or(Approval::Ask, |permission| permission.approve);
        if current == self.approve {
            return Ok(());
        }
        let writes = held.is_some_and(|permission| {
            permission
                .levels
                .iter()
                .any(|(_, access)| access == Access::ReadWrite)
        });
        if !writes {
            return Err(Error::ApproveNeedsWrite);
        }
        permissions.set_approve(&self.name, self.approve);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantPermissions;

    #[test]
    fn approve_is_set_with_a_domain_on_read_and_write() {
        let mut permissions = InMemoryAssistantPermissions::default();
        permissions.set_level("Claude Code", "bills", Access::ReadWrite);

        SetApprove {
            name: "Claude Code".into(),
            approve: Approval::Auto,
        }
        .run(&mut permissions)
        .expect("a writing Permission is set");

        assert_eq!(permissions.list()[0].approve, Approval::Auto);
    }

    #[test]
    fn dont_ask_with_no_read_and_write_domain_is_refused_and_writes_nothing() {
        let mut permissions = InMemoryAssistantPermissions::default();
        permissions.set_level("Claude Code", "tags", Access::Read);
        let before = permissions.list();

        assert_eq!(
            SetApprove {
                name: "Claude Code".into(),
                approve: Approval::Auto
            }
            .run(&mut permissions),
            Err(Error::ApproveNeedsWrite)
        );
        assert_eq!(permissions.list(), before);
    }

    #[test]
    fn an_unchanged_value_is_ok_and_writes_nothing() {
        let mut permissions = InMemoryAssistantPermissions::default();

        SetApprove {
            name: "Claude Code".into(),
            approve: Approval::Ask,
        }
        .run(&mut permissions)
        .expect("unchanged is Ok");
        assert_eq!(permissions.list(), Vec::new());
    }
}
