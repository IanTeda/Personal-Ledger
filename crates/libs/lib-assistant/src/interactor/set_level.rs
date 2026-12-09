use crate::Access;
use crate::protocols::AssistantPermissions;

/// Set the Assistant named `name`'s level on `domain` on the Open Ledger's Assistant Permission,
/// making the Permission where it has none, every other domain Off (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetLevel {
    pub name: String,
    pub domain: String,
    pub level: Access,
}

impl SetLevel {
    /// Writes the level; the Presenter has already checked the domain and that the level changes.
    pub fn run(self, permissions: &mut dyn AssistantPermissions) {
        self.apply(permissions);
        tracing::info!(domain = %self.domain, "Set an Assistant's level on the Ledger");
    }

    fn apply(&self, permissions: &mut dyn AssistantPermissions) {
        permissions.set_level(&self.name, &self.domain, self.level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantPermissions;

    #[test]
    fn a_name_with_no_row_gets_one_with_every_other_domain_off() {
        let mut permissions = InMemoryAssistantPermissions::default();

        SetLevel {
            name: "Claude Code".into(),
            domain: "tags".into(),
            level: Access::Read,
        }
        .run(&mut permissions);

        let listed = permissions.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].levels.get("tags"), Access::Read);
        assert_eq!(listed[0].levels.get("bills"), Access::Off);
    }
}
