use crate::Approval;
use crate::protocols::AssistantPermissions;

/// Set the Approve changes of the Assistant named `name` on the Open Ledger's Assistant Permission
/// (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetApprove {
    pub name: String,
    pub approve: Approval,
}

impl SetApprove {
    /// Writes Approve changes; the Presenter has already checked a domain is on Read & write.
    pub fn run(self, permissions: &mut dyn AssistantPermissions) {
        permissions.set_approve(&self.name, self.approve);
        tracing::info!("Set an Assistant's Approve changes on the Ledger");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantPermissions;

    #[test]
    fn approve_is_set() {
        let mut permissions = InMemoryAssistantPermissions::default();

        SetApprove {
            name: "Claude Code".into(),
            approve: Approval::Auto,
        }
        .run(&mut permissions);

        assert_eq!(permissions.list()[0].approve, Approval::Auto);
    }
}
