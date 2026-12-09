use crate::protocols::{AssistantDomain, AssistantPermissions};
use crate::{Access, Error, Result};

/// Set the Assistant named `name`'s level on `domain` on the Open Ledger's Assistant Permission,
/// making the Permission where it has none, every other domain Off (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetLevel {
    pub name: String,
    pub domain: String,
    pub level: Access,
}

impl SetLevel {
    /// Writes the level. Refuses a domain not in `domains`, and Read & write on a domain with no
    /// write tool (ADR-0070); a level the Permission already has writes nothing.
    pub fn run(
        self,
        permissions: &mut dyn AssistantPermissions,
        domains: &[AssistantDomain],
    ) -> Result<()> {
        let outcome = self.apply(permissions, domains);
        match &outcome {
            Ok(()) => {
                tracing::info!(domain = %self.domain, "Set an Assistant's level on the Ledger")
            }
            Err(refusal) => tracing::info!(
                %refusal,
                domain = %self.domain,
                "Refused to set an Assistant's level on the Ledger"
            ),
        }
        outcome
    }

    fn apply(
        &self,
        permissions: &mut dyn AssistantPermissions,
        domains: &[AssistantDomain],
    ) -> Result<()> {
        let listed = domains
            .iter()
            .find(|listed| listed.key == self.domain)
            .ok_or(Error::UnknownDomain)?;
        if self.level == Access::ReadWrite && !listed.writes {
            return Err(Error::NoWriteTool);
        }
        let key = lib_core::assistant_name::name_key(&self.name);
        let current = permissions
            .list()
            .into_iter()
            .find(|permission| lib_core::assistant_name::name_key(&permission.name) == key)
            .map_or(Access::Off, |permission| {
                permission.levels.get(&self.domain)
            });
        if current != self.level {
            permissions.set_level(&self.name, &self.domain, self.level);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantPermissions;

    fn domains() -> Vec<AssistantDomain> {
        vec![
            AssistantDomain {
                key: "tags".into(),
                writes: false,
            },
            AssistantDomain {
                key: "bills".into(),
                writes: true,
            },
        ]
    }

    fn set(domain: &str, level: Access) -> SetLevel {
        SetLevel {
            name: "Claude Code".into(),
            domain: domain.into(),
            level,
        }
    }

    #[test]
    fn a_name_with_no_row_gets_one_with_every_other_domain_off() {
        let mut permissions = InMemoryAssistantPermissions::default();

        set("tags", Access::Read)
            .run(&mut permissions, &domains())
            .expect("a known domain is set");

        let listed = permissions.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].levels.get("tags"), Access::Read);
        assert_eq!(listed[0].levels.get("bills"), Access::Off);
    }

    #[test]
    fn read_and_write_on_a_domain_with_no_write_tool_is_refused() {
        let mut permissions = InMemoryAssistantPermissions::default();
        set("tags", Access::Read)
            .run(&mut permissions, &domains())
            .expect("set");
        let before = permissions.list();

        assert_eq!(
            set("tags", Access::ReadWrite).run(&mut permissions, &domains()),
            Err(Error::NoWriteTool)
        );
        assert_eq!(permissions.list(), before);
    }

    #[test]
    fn an_unknown_domain_is_refused() {
        let mut permissions = InMemoryAssistantPermissions::default();

        assert_eq!(
            set("nope", Access::Read).run(&mut permissions, &domains()),
            Err(Error::UnknownDomain)
        );
        assert_eq!(permissions.list(), Vec::new());
    }

    #[test]
    fn the_level_it_already_has_is_ok_and_writes_nothing() {
        let mut permissions = InMemoryAssistantPermissions::default();

        set("tags", Access::Off)
            .run(&mut permissions, &domains())
            .expect("unchanged is Ok");
        assert_eq!(permissions.list(), Vec::new(), "Off on no row makes no row");
    }
}
