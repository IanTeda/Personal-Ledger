//! An Assistant's levels as the page words them: its ACCESS column's summary and each domain's
//! name (16v, ADR-0070).

use crate::protocols::AssistantDomain;
use crate::{Access, AccessLevels, Approval, msg};

/// `read · all`, `read · 4 of 7`, `read & write 1 · read 4 of 7` or `none`, counted over the
/// domains with Assistant Tools: a level kept for a domain no longer listed isn't counted. An
/// Assistant on Don't ask has `· no ask` appended (16v, ADR-0073).
pub(crate) fn access_summary(
    levels: &AccessLevels,
    approve: Approval,
    domains: &[AssistantDomain],
) -> String {
    let summary = levels_summary(levels, domains);
    match approve {
        Approval::Ask => summary,
        Approval::Auto => msg::assistant_access_no_ask(&summary),
    }
}

fn levels_summary(levels: &AccessLevels, domains: &[AssistantDomain]) -> String {
    let at = |level: Access| {
        domains
            .iter()
            .filter(|domain| levels.get(&domain.key) == level)
            .count()
    };
    let (write, read, total) = (at(Access::ReadWrite), at(Access::Read), domains.len());
    match (write, read) {
        (0, 0) => msg::assistant_access_none(),
        (0, read) if read == total => msg::assistant_access_read_all(),
        (0, read) => msg::assistant_access_read_some(&read.to_string(), &total.to_string()),
        (write, 0) if write == total => msg::assistant_access_write_all(),
        (write, 0) => msg::assistant_access_write_some(&write.to_string(), &total.to_string()),
        (write, read) => {
            msg::assistant_access_mixed(&write.to_string(), &read.to_string(), &total.to_string())
        }
    }
}

/// A domain's name by its key, or the key itself for a domain with no Message yet.
pub(crate) fn domain_label(key: &str) -> String {
    match key {
        "accounts" => msg::assistant_domain_accounts(),
        "categories" => msg::assistant_domain_categories(),
        "payees" => msg::assistant_domain_payees(),
        "tags" => msg::assistant_domain_tags(),
        "transactions" => msg::assistant_domain_transactions(),
        "budgets" => msg::assistant_domain_budgets(),
        "bills" => msg::assistant_domain_bills(),
        other => other.to_owned(),
    }
}

/// An Approve changes segment's label.
pub(crate) fn approval_label(approve: Approval) -> String {
    match approve {
        Approval::Ask => msg::assistant_approve_ask(),
        Approval::Auto => msg::assistant_approve_auto(),
    }
}

/// A level's label.
pub(crate) fn level_label(level: Access) -> String {
    match level {
        Access::Off => msg::assistant_level_off(),
        Access::Read => msg::assistant_level_read(),
        Access::ReadWrite => msg::assistant_level_read_write(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::locale;
    use super::*;
    use crate::fake::SampleDomains;
    use crate::protocols::AssistantDomains as _;

    fn summary(levels: &[(&str, Access)]) -> String {
        locale();
        access_summary(
            &levels.iter().copied().collect(),
            Approval::Ask,
            &SampleDomains.domains(),
        )
    }

    #[test]
    fn the_summary_counts_each_level_over_the_listed_domains() {
        let all_read: Vec<_> = SampleDomains
            .domains()
            .into_iter()
            .map(|domain| (domain.key, Access::Read))
            .collect();
        let all_read: Vec<(&str, Access)> = all_read
            .iter()
            .map(|(key, level)| (key.as_str(), *level))
            .collect();
        assert_eq!(summary(&all_read), "read · all");
        assert_eq!(summary(&[]), "none");
        assert_eq!(
            summary(&[("tags", Access::Read), ("bills", Access::Read)]),
            "read · 2 of 7"
        );
        assert_eq!(
            summary(&[
                ("transactions", Access::ReadWrite),
                ("tags", Access::Read),
                ("bills", Access::Read),
                ("payees", Access::Read),
                ("accounts", Access::Read),
            ]),
            "read & write 1 · read 4 of 7"
        );
        assert_eq!(
            summary(&[("transactions", Access::ReadWrite)]),
            "read & write · 1 of 7"
        );
        assert_eq!(
            summary(&[("gone", Access::Read)]),
            "none",
            "a domain no longer listed isn't counted"
        );
    }

    #[test]
    fn an_assistant_on_dont_ask_has_no_ask_appended() {
        locale();
        let levels = [("transactions", Access::ReadWrite), ("tags", Access::Read)]
            .into_iter()
            .collect();

        assert_eq!(
            access_summary(&levels, Approval::Auto, &SampleDomains.domains()),
            "read & write 1 · read 1 of 7 · no ask"
        );
        assert_eq!(
            access_summary(&levels, Approval::Ask, &SampleDomains.domains()),
            "read & write 1 · read 1 of 7"
        );
    }

    #[test]
    fn a_domain_with_no_message_is_named_by_its_key() {
        locale();
        assert_eq!(domain_label("budgets"), "Budgets");
        assert_eq!(domain_label("prices"), "prices");
    }
}
