//! The Categories' Assistant Tools (ADR-0069): `list_categories`, the Category tree over the
//! [`CategoryRepository`] read. Transport-free: the types derive `serde` and `schemars` and the
//! descriptors are `lib-viper`'s, so `lib-database` binds them to its read snapshot and `lib-mcp`
//! serves them without this crate knowing either.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::AssistantTool;

use crate::{Category, CategoryRepository};

/// The key an Assistant's access to the Categories is set by (ADR-0070).
pub const DOMAIN: &str = "categories";

const LIST_CATEGORIES: &str = "list_categories";

const LIST_CATEGORIES_DESCRIPTION: &str = "Lists every Category on the Ledger as a tree, each \
     parent before its children, with its Category Type (expense or income) and its parent's id. \
     A top-level Category has no parent. Use a Category's id, never its name, to filter other \
     tools by it.";

/// The Categories' tools, over the Categories read.
pub fn tools() -> Vec<AssistantTool<dyn CategoryRepository>> {
    vec![AssistantTool::read(
        LIST_CATEGORIES,
        LIST_CATEGORIES_DESCRIPTION,
        DOMAIN,
        list_categories,
    )]
}

/// `list_categories` takes no arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListCategories {}

/// Every Category, in tree order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CategoryList {
    pub categories: Vec<AssistantCategory>,
}

/// One Category as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantCategory {
    /// The Category's id, which other tools filter by.
    pub id: String,
    pub name: String,
    /// The id of the Category it is nested under, or none for a top-level one.
    pub parent_id: Option<String>,
    /// `expense` or `income`.
    pub category_type: String,
}

impl From<&Category> for AssistantCategory {
    fn from(category: &Category) -> Self {
        Self {
            id: category.id.to_string(),
            name: category.name.clone(),
            parent_id: category.parent.map(|parent| parent.to_string()),
            category_type: category.category_type.to_string(),
        }
    }
}

/// Every Category in the Settings page's tree order.
pub fn list_categories(categories: &dyn CategoryRepository, _: ListCategories) -> CategoryList {
    CategoryList {
        categories: categories
            .categories()
            .iter()
            .map(AssistantCategory::from)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use lib_core::CategoryTypes;
    use lib_viper::assistant::ToolAccess;
    use serde_json::json;

    use super::*;
    use crate::fake::InMemoryCategories;
    use crate::tree_order;

    #[test]
    fn list_categories_lists_the_tree_in_the_pages_order() {
        let categories = InMemoryCategories::sample();

        let listed = list_categories(&categories, ListCategories {});

        let ids: Vec<String> = tree_order(&categories.categories)
            .iter()
            .map(|category| category.id.to_string())
            .collect();
        let listed_ids: Vec<String> = listed.categories.iter().map(|c| c.id.clone()).collect();
        assert!(!ids.is_empty());
        assert_eq!(listed_ids, ids);
    }

    #[test]
    fn a_category_reads_as_its_id_name_type_and_parent() {
        let categories = InMemoryCategories::sample();
        let child = categories
            .categories
            .iter()
            .find(|category| category.parent.is_some())
            .expect("the sample has a nested Category");

        let listed = list_categories(&categories, ListCategories {});

        let read = listed
            .categories
            .iter()
            .find(|category| category.id == child.id.to_string())
            .expect("listed");
        assert_eq!(read.name, child.name);
        assert_eq!(
            read.parent_id,
            child.parent.map(|parent| parent.to_string())
        );
        assert_eq!(read.category_type, child.category_type.to_string());
        assert!(
            listed
                .categories
                .iter()
                .any(|category| category.parent_id.is_none()
                    && category.category_type == CategoryTypes::Income.to_string())
        );
    }

    #[test]
    fn list_categories_is_one_read_tool_of_the_categories_domain() {
        let tools = tools();

        let [tool] = tools.as_slice() else {
            panic!("one tool, found {tools:?}");
        };
        assert_eq!(tool.name, "list_categories");
        assert_eq!(tool.domain, "categories");
        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
    }

    #[test]
    fn list_categories_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let categories = InMemoryCategories::sample();

        let listed = tool.call(&categories, json!({})).expect("no arguments");
        let refused = tool.call(&categories, json!({ "name": "Food" }));

        assert_eq!(
            listed["categories"].as_array().map(Vec::len),
            Some(categories.categories.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
