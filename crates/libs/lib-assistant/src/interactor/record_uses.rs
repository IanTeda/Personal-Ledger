use lib_core::Date;

use crate::entity::name_key;
use crate::protocols::AssistantPermissions;

/// Date the Assistant named `used`, whose request passed the bearer check, as having last used the
/// Open Ledger `today`, on its Assistant Permission (ADR-0076). Written at most once per Assistant
/// per day: a Permission already dated today is left as it is, and an Assistant the Ledger has no
/// Permission for gets none, since a use never grants one. A use is a read record outside History,
/// so it logs at `debug`, never `info`, and never the name (ADR-0047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordUses {
    pub used: String,
    pub today: Date,
}

impl RecordUses {
    /// Returns whether the Permission was written, for the Client to commit it as one input.
    pub fn run(self, permissions: &mut dyn AssistantPermissions) -> bool {
        let key = name_key(&self.used);
        let due = permissions
            .list()
            .iter()
            .find(|permission| name_key(&permission.name) == key)
            .is_some_and(|permission| permission.last_used != Some(self.today));
        if due {
            permissions.record_use(&self.used, self.today);
            tracing::debug!("Dated an Assistant's last use of the Ledger");
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::AssistantPermission;
    use crate::fake::InMemoryAssistantPermissions;
    use crate::interactor::test_support::day;

    fn used(name: &str, today: &str) -> RecordUses {
        RecordUses {
            used: name.to_owned(),
            today: day(today),
        }
    }

    fn holding(names: &[&str]) -> InMemoryAssistantPermissions {
        InMemoryAssistantPermissions {
            permissions: names
                .iter()
                .map(|name| AssistantPermission::new(name))
                .collect(),
        }
    }

    #[test]
    fn a_first_use_of_the_day_dates_the_permission_and_a_second_writes_nothing() {
        let mut permissions = holding(&["Claude Code", "Desk"]);

        assert!(used(" claude code ", "2026-12-07").run(&mut permissions));
        let listed = permissions.list();
        assert_eq!(listed[0].last_used, Some(day("2026-12-07")));
        assert_eq!(listed[1].last_used, None);

        assert!(
            !used("Claude Code", "2026-12-07").run(&mut permissions),
            "a second use the same day writes nothing"
        );
        assert!(
            used("Claude Code", "2026-12-08").run(&mut permissions),
            "the next day's first use writes again"
        );
        assert_eq!(permissions.list()[0].last_used, Some(day("2026-12-08")));
    }

    #[test]
    fn an_assistant_with_no_permission_gets_none() {
        let mut permissions = holding(&["Claude Code"]);

        assert!(!used("Stranger", "2026-12-07").run(&mut permissions));
        assert_eq!(permissions, holding(&["Claude Code"]));
    }
}
