//! The Tags' Assistant Tools (ADR-0069): `list_tags`, every Tag, retired ones included, over the
//! [`TagRepository`] read. Transport-free: the types derive `serde` and `schemars` and the
//! descriptors are `lib-viper`'s, so `lib-database` binds them to its read snapshot and `lib-mcp`
//! serves them without this crate knowing either.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::AssistantTool;

use crate::{Tag, TagRepository, sorted_by_name};

/// The key an Assistant's access to the Tags is set by (ADR-0070).
pub const DOMAIN: &str = "tags";

const LIST_TAGS: &str = "list_tags";

const LIST_TAGS_DESCRIPTION: &str = "Lists every Tag on the Ledger, A to Z by name, retired \
     (inactive) ones included. A Tag is a free-form label on a Transaction's Splits. Use a Tag's \
     id, never its name, to filter other tools by it.";

/// The Tags' tools, over the Tags read.
pub fn tools() -> Vec<AssistantTool<dyn TagRepository>> {
    vec![AssistantTool::read(
        LIST_TAGS,
        LIST_TAGS_DESCRIPTION,
        DOMAIN,
        list_tags,
    )]
}

/// `list_tags` takes no arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTags {}

/// Every Tag, A to Z.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TagList {
    pub tags: Vec<AssistantTag>,
}

/// One Tag as an Assistant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssistantTag {
    /// The Tag's id, which other tools filter by.
    pub id: String,
    pub name: String,
    /// The Tag's colour as `#rrggbb`, if it has one.
    pub color: Option<String>,
    /// `false` for a retired Tag: it keeps its history but isn't offered for new Splits.
    pub is_active: bool,
}

impl From<&Tag> for AssistantTag {
    fn from(tag: &Tag) -> Self {
        Self {
            id: tag.id.to_string(),
            name: tag.name.clone(),
            color: tag.color.as_ref().map(|color| color.as_str().to_string()),
            is_active: tag.is_active,
        }
    }
}

/// Every Tag, retired ones included, in the Settings page's A to Z order.
pub fn list_tags(tags: &dyn TagRepository, _: ListTags) -> TagList {
    let rows = tags.tags();
    TagList {
        tags: sorted_by_name(&rows)
            .into_iter()
            .map(AssistantTag::from)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{HexColor, TagId};
    use lib_viper::assistant::ToolAccess;
    use serde_json::json;

    use super::*;
    use crate::fake::InMemoryTags;

    fn tag(id: u32, name: &str, is_active: bool) -> Tag {
        Tag {
            id: TagId::seed(id),
            name: name.to_string(),
            color: None,
            is_active,
        }
    }

    #[test]
    fn list_tags_lists_every_tag_a_to_z_retired_ones_included() {
        let tags = InMemoryTags {
            tags: vec![
                tag(1, "shared", true),
                tag(2, "Bali 2025", false),
                tag(3, "gift", true),
            ],
        };

        let names: Vec<(String, bool)> = list_tags(&tags, ListTags {})
            .tags
            .into_iter()
            .map(|tag| (tag.name, tag.is_active))
            .collect();

        assert_eq!(
            names,
            [
                ("Bali 2025".to_string(), false),
                ("gift".to_string(), true),
                ("shared".to_string(), true),
            ]
        );
    }

    #[test]
    fn a_tag_reads_as_its_id_name_colour_and_whether_it_is_active() {
        let mut red = tag(1, "Japan Trip 2026", true);
        red.color = Some(HexColor::from_rgb(0xec, 0x30, 0x13));
        let tags = InMemoryTags { tags: vec![red] };

        let listed = list_tags(&tags, ListTags {});

        assert_eq!(
            listed.tags,
            [AssistantTag {
                id: TagId::seed(1).to_string(),
                name: "Japan Trip 2026".to_string(),
                color: Some("#EC3013".to_string()),
                is_active: true,
            }]
        );
    }

    #[test]
    fn list_tags_is_one_read_tool_of_the_tags_domain() {
        let tools = tools();

        let [tool] = tools.as_slice() else {
            panic!("one tool, found {tools:?}");
        };
        assert_eq!(tool.name, "list_tags");
        assert_eq!(tool.domain, "tags");
        assert_eq!(tool.access, ToolAccess::Read);
        assert!(tool.annotations.read_only);
    }

    #[test]
    fn list_tags_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let tags = InMemoryTags::sample();

        let listed = tool.call(&tags, json!({})).expect("no arguments");
        let refused = tool.call(&tags, json!({ "name": "gift" }));

        assert_eq!(
            listed["tags"].as_array().map(Vec::len),
            Some(tags.tags.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
