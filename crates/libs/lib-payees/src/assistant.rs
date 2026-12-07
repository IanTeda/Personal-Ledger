//! The Payees' Assistant Tools (ADR-0069): `list_payees`, every Payee with its Payee Aliases over
//! the [`PayeeRepository`] read. Transport-free: the types derive `serde` and `schemars` and the
//! descriptors are `lib-viper`'s, so `lib-database` binds them to its read snapshot and `lib-mcp`
//! serves them without this crate knowing either.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::AssistantTool;

use crate::{Payee, PayeeRepository, sorted_by_name};

/// The key an Assistant's access to the Payees is set by (ADR-0070).
pub const DOMAIN: &str = "payees";

const LIST_PAYEES: &str = "list_payees";

const LIST_PAYEES_DESCRIPTION: &str = "Lists every Payee on the Ledger, A to Z by name, retired \
     (inactive) ones included, each with its Payee Aliases (the text a statement line is matched \
     to it by) and the id of its default Category, if it has one. Use a Payee's id, never its \
     name, to filter other tools by it.";

/// The Payees' tools, over the Payees read.
pub fn tools() -> Vec<AssistantTool<dyn PayeeRepository>> {
    vec![AssistantTool::read(
        LIST_PAYEES,
        LIST_PAYEES_DESCRIPTION,
        DOMAIN,
        list_payees,
    )]
}

/// `list_payees` takes no arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListPayees {}

/// Every Payee, A to Z.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PayeeList {
    pub payees: Vec<AssistantPayee>,
}

/// One Payee as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantPayee {
    /// The Payee's id, which other tools filter by.
    pub id: String,
    pub name: String,
    /// The Payee's Payee Aliases, as stored.
    pub aliases: Vec<String>,
    /// The id of the Category a new Split to this Payee defaults to, if it has one.
    pub default_category_id: Option<String>,
    /// `false` for a retired Payee: it keeps its history but isn't offered for new Transactions.
    pub is_active: bool,
}

impl From<&Payee> for AssistantPayee {
    fn from(payee: &Payee) -> Self {
        Self {
            id: payee.id.to_string(),
            name: payee.name.clone(),
            aliases: payee.aliases.clone(),
            default_category_id: payee.default_category.map(|category| category.to_string()),
            is_active: payee.is_active,
        }
    }
}

/// Every Payee, retired ones included, in the Settings page's A to Z order.
pub fn list_payees(payees: &dyn PayeeRepository, _: ListPayees) -> PayeeList {
    let rows = payees.payees();
    PayeeList {
        payees: sorted_by_name(&rows)
            .into_iter()
            .map(AssistantPayee::from)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use lib_viper::assistant::ToolAccess;
    use serde_json::json;

    use super::*;
    use crate::fake::InMemoryPayees;

    #[test]
    fn list_payees_lists_every_payee_a_to_z_with_its_aliases() {
        let payees = InMemoryPayees {
            payees: crate::sample_payees(),
        };

        let listed = list_payees(&payees, ListPayees {});

        let rows = payees.payees();
        let expected: Vec<AssistantPayee> = sorted_by_name(&rows)
            .into_iter()
            .map(AssistantPayee::from)
            .collect();
        assert_eq!(listed.payees, expected);
        assert_eq!(listed.payees.len(), rows.len());
        assert!(listed.payees.iter().any(|payee| !payee.aliases.is_empty()));
    }

    #[test]
    fn a_payee_reads_as_its_id_name_aliases_default_category_and_whether_it_is_active() {
        let payee = crate::sample_payees()
            .into_iter()
            .find(|payee| payee.default_category.is_some() && !payee.aliases.is_empty())
            .expect("the sample has one");
        let payees = InMemoryPayees {
            payees: vec![payee.clone()],
        };

        let listed = list_payees(&payees, ListPayees {});

        assert_eq!(
            listed.payees,
            [AssistantPayee {
                id: payee.id.to_string(),
                name: payee.name.clone(),
                aliases: payee.aliases.clone(),
                default_category_id: payee.default_category.map(|c| c.to_string()),
                is_active: payee.is_active,
            }]
        );
    }

    #[test]
    fn list_payees_is_one_read_tool_of_the_payees_domain() {
        let tools = tools();

        let [tool] = tools.as_slice() else {
            panic!("one tool, found {tools:?}");
        };
        assert_eq!(tool.name, "list_payees");
        assert_eq!(tool.domain, "payees");
        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
    }

    #[test]
    fn list_payees_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let payees = InMemoryPayees {
            payees: crate::sample_payees(),
        };

        let listed = tool.call(&payees, json!({})).expect("no arguments");
        let refused = tool.call(&payees, json!({ "name": "Woolworths" }));

        assert_eq!(
            listed["payees"].as_array().map(Vec::len),
            Some(payees.payees.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
