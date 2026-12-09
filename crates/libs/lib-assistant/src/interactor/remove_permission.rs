use crate::protocols::AssistantPermissions;

/// Remove the Open Ledger's Assistant Permission for the Assistant named `name`, its levels with
/// it. The Assistant stays on the device (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovePermission {
    pub name: String,
}

impl RemovePermission {
    pub fn run(self, permissions: &mut dyn AssistantPermissions) {
        permissions.remove(&self.name);
        tracing::info!("Removed an Assistant's Permission from the Ledger");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::AssistantPermission;
    use crate::fake::InMemoryAssistantPermissions;

    #[test]
    fn the_row_is_removed() {
        let mut permissions = InMemoryAssistantPermissions {
            permissions: vec![
                AssistantPermission::new("Claude Code"),
                AssistantPermission::new("Desk"),
            ],
        };

        RemovePermission {
            name: " claude code ".into(),
        }
        .run(&mut permissions);

        let names: Vec<_> = permissions.list().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Desk"]);
    }
}
