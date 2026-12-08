//! The Tags' Assistant Tools (ADR-0069): `list_tags`, every Tag, retired ones included, over the
//! [`TagRepository`] read, and the write tools `add_tag` and `edit_tag` (ADR-0072), each wrapping
//! the Interactor the Add and Edit tag Dialogs run, over the [`TagsPorts`] the Dialogs share.
//! Transport-free: the types derive `serde` and `schemars` and the descriptors are `lib-viper`'s,
//! so `lib-database` binds the read to its read snapshot and the writes to `LedgerPorts`, and
//! `lib-mcp` serves them without this crate knowing either.

use std::cell::RefCell;

use lib_core::{HexColor, TagId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{
    AssistantTool, AssistantWrite, Change, Patch, Repeat, ToolContext, Wording,
};

use crate::interactor::{AddTag, EditTag};
use crate::{Error, Result, Tag, TagDraft, TagRepository, TagsPorts, msg, sorted_by_name};

/// The key an Assistant's access to the Tags is set by (ADR-0070).
pub const DOMAIN: &str = "tags";

const LIST_TAGS: &str = "list_tags";

const LIST_TAGS_DESCRIPTION: &str = "Lists every Tag on the Ledger, A to Z by name, retired \
     (inactive) ones included. A Tag is a free-form label on a Transaction's Splits. Use a Tag's \
     id, never its name, to filter other tools by it.";

const ADD_TAG: &str = "add_tag";

const ADD_TAG_DESCRIPTION: &str = "Adds a Tag, active, with an optional colour as `#RRGGBB`. Tag \
     names are matched ignoring case, spaces and punctuation, so a name another Tag already has \
     that way is refused. Makes one change; returns the Tag as written, with `changed`.";

const EDIT_TAG: &str = "edit_tag";

const EDIT_TAG_DESCRIPTION: &str = "Renames or recolours one Tag, named by its id from \
     `list_tags`. Send only the fields to change: an omitted field stays, `color: null` clears the \
     colour. Makes one change; returns the Tag as it now stands, with `changed: false` when \
     nothing differed.";

/// The Tags' read tools, over the Tags read.
pub fn tools() -> Vec<AssistantTool<dyn TagRepository>> {
    vec![AssistantTool::read(
        LIST_TAGS,
        LIST_TAGS_DESCRIPTION,
        DOMAIN,
        list_tags,
    )]
}

/// The Tags' write tools, over the ports the Add and Edit tag Dialogs share, borrowed for the one
/// change each call makes.
pub fn write_tools() -> Vec<AssistantWrite<RefCell<dyn TagsPorts>>> {
    vec![
        AssistantWrite::new(
            ADD_TAG,
            ADD_TAG_DESCRIPTION,
            DOMAIN,
            Repeat::Changes,
            add_tag,
            refusal_text,
        ),
        AssistantWrite::new(
            EDIT_TAG,
            EDIT_TAG_DESCRIPTION,
            DOMAIN,
            Repeat::Idempotent,
            edit_tag,
            refusal_text,
        ),
    ]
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
pub fn list_tags(tags: &dyn TagRepository, _: ListTags, _: ToolContext) -> TagList {
    let rows = tags.tags();
    TagList {
        tags: sorted_by_name(&rows)
            .into_iter()
            .map(AssistantTag::from)
            .collect(),
    }
}

/// `add_tag`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTagArguments {
    /// The new Tag's name.
    pub name: String,
    /// The Tag's colour as `#RRGGBB`; none when left out.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub color: Option<HexColor>,
}

/// `edit_tag`'s arguments: the Tag, and only the fields to change.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditTagArguments {
    /// The Tag's id, from `list_tags`.
    #[schemars(with = "String")]
    pub id: TagId,
    /// The Tag's new name; left out, the name stays.
    #[serde(default)]
    pub name: Option<String>,
    /// The Tag's new colour as `#RRGGBB`, or `null` to clear it; left out, the colour stays.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub color: Patch<HexColor>,
}

/// Adds the Tag through [`AddTag`], as the Add tag Dialog does.
pub fn add_tag(
    tags: &RefCell<dyn TagsPorts>,
    arguments: AddTagArguments,
    _: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantTag>> {
    let mut tags = tags.borrow_mut();
    let tag = AddTag(TagDraft {
        name: arguments.name,
        color: arguments.color,
    })
    .run(&mut *tags)?;
    Ok(Change {
        label: Some(msg::tags_assistant_added(wording.assistant, &tag.name)),
        question: Some(msg::tags_assistant_add_question(&tag.name, wording.ledger)),
        row: AssistantTag::from(&tag),
    })
}

/// Merges the fields sent into the Tag as it stands and edits it through [`EditTag`], as the Edit
/// tag Dialog does; a merge that leaves the Tag as it was writes nothing (ADR-0072).
pub fn edit_tag(
    tags: &RefCell<dyn TagsPorts>,
    arguments: EditTagArguments,
    _: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantTag>> {
    let mut tags = tags.borrow_mut();
    let before = tags.tag(arguments.id).ok_or(Error::NotFound)?;
    let draft = TagDraft {
        name: arguments.name.unwrap_or_else(|| before.name.clone()),
        color: arguments.color.merge(before.color.clone()),
    };
    if draft.name == before.name && draft.color == before.color {
        return Ok(Change::unchanged(AssistantTag::from(&before)));
    }
    let tag = EditTag {
        id: before.id,
        draft,
    }
    .run(&mut *tags)?;
    let (label, question) = if tag == before {
        (None, None)
    } else if tag.name == before.name {
        (
            Some(msg::tags_assistant_recoloured(wording.assistant, &tag.name)),
            Some(msg::tags_assistant_recolour_question(
                &tag.name,
                wording.ledger,
            )),
        )
    } else {
        (
            Some(msg::tags_assistant_renamed(
                wording.assistant,
                &before.name,
                &tag.name,
            )),
            Some(msg::tags_assistant_rename_question(
                &before.name,
                &tag.name,
                wording.ledger,
            )),
        )
    };
    Ok(Change {
        row: AssistantTag::from(&tag),
        label,
        question,
    })
}

/// A write's refusal as the Assistant's model reads it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NameRequired => msg::tags_assistant_refusal_name_required(),
        Error::NotFound => msg::tags_assistant_refusal_not_found(),
        other @ (Error::NoLetterOrDigit | Error::DuplicateName(_)) => {
            crate::presenter::name_error_text(other)
        }
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{HexColor, TagId};
    use serde_json::json;

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: lib_core::Date::ymd(2026, 3, 15),
    };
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

        let names: Vec<(String, bool)> = list_tags(&tags, ListTags {}, DAY)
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

        let listed = list_tags(&tags, ListTags {}, DAY);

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

    fn ports(tags: Vec<Tag>) -> RefCell<crate::fake::InMemoryPorts> {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        RefCell::new(crate::fake::InMemoryPorts {
            tags: InMemoryTags { tags },
            usage: crate::fake::InMemoryTagUsage::default(),
        })
    }

    fn rows(ports: &RefCell<crate::fake::InMemoryPorts>) -> Vec<Tag> {
        ports.borrow().tags.tags.clone()
    }

    fn edit(id: u32, arguments: serde_json::Value) -> EditTagArguments {
        let mut arguments = arguments;
        arguments["id"] = json!(TagId::seed(id).to_string());
        serde_json::from_value(arguments).expect("edit_tag's arguments decode")
    }

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    const DESK: Wording<'static> = Wording {
        assistant: "Desk",
        ledger: "home.pldb",
    };

    fn red() -> HexColor {
        HexColor::from_rgb(0xec, 0x30, 0x13)
    }

    #[test]
    fn add_tag_adds_the_tag_active_and_labels_the_change_for_the_assistant() {
        let ports = ports(vec![tag(1, "gift", true)]);

        let change = add_tag(
            &ports,
            serde_json::from_value(json!({ "name": " holiday ", "color": "#EC3013" }))
                .expect("add_tag's arguments decode"),
            DAY,
            CLAUDE,
        )
        .expect("a new name");

        let added = rows(&ports).pop().expect("the Tag is written");
        assert_eq!(
            (added.name.as_str(), added.color.clone(), added.is_active),
            ("holiday", Some(red()), true)
        );
        assert_eq!(change.row, AssistantTag::from(&added));
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code added Tag holiday")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Add Tag holiday in home.pldb?")
        );
    }

    #[test]
    fn add_tag_refuses_a_name_taken_once_normalised_with_the_forms_message() {
        let ports = ports(vec![tag(1, "tax-deductible", true)]);
        let before = rows(&ports);

        let refused = add_tag(
            &ports,
            AddTagArguments {
                name: "Tax Deductible".into(),
                color: None,
            },
            DAY,
            CLAUDE,
        )
        .expect_err("the name is taken");

        assert_eq!(refused, Error::DuplicateName("tax-deductible".into()));
        assert_eq!(refusal_text(&refused), "tax-deductible already exists");
        assert_eq!(rows(&ports), before, "nothing is written");
    }

    #[test]
    fn edit_tag_keeps_an_omitted_colour_and_labels_a_rename() {
        let mut shared = tag(1, "shared", false);
        shared.color = Some(red());
        let ports = ports(vec![shared]);

        let change = edit_tag(
            &ports,
            edit(1, json!({ "name": "Shared costs" })),
            DAY,
            CLAUDE,
        )
        .expect("the Tag is there");

        let [edited] = rows(&ports).try_into().expect("one Tag");
        assert_eq!(
            (edited.name.as_str(), edited.color, edited.is_active),
            ("Shared costs", Some(red()), false),
            "the colour and Active stay"
        );
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code renamed Tag shared to Shared costs")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Rename Tag shared to Shared costs in home.pldb?")
        );
    }

    #[test]
    fn edit_tag_clears_the_colour_on_null_and_keeps_an_omitted_name() {
        let mut shared = tag(1, "shared", true);
        shared.color = Some(red());
        let ports = ports(vec![shared]);

        let change = edit_tag(&ports, edit(1, json!({ "color": null })), DAY, DESK)
            .expect("the Tag is there");

        let [edited] = rows(&ports).try_into().expect("one Tag");
        assert_eq!((edited.name.as_str(), edited.color), ("shared", None));
        assert_eq!(change.row.color, None);
        assert_eq!(change.label.as_deref(), Some("Desk recoloured Tag shared"));
        assert_eq!(
            change.question.as_deref(),
            Some("Recolour Tag shared in home.pldb?")
        );
    }

    #[test]
    fn edit_tag_that_changes_nothing_writes_nothing_and_has_no_label() {
        let ports = ports(vec![tag(1, "gift", true)]);

        let change = edit_tag(&ports, edit(1, json!({ "name": "gift" })), DAY, DESK)
            .expect("the Tag is there");

        assert_eq!(change.label, None);
        assert_eq!(change.question, None);
        assert_eq!(change.row.name, "gift");
    }

    #[test]
    fn edit_tag_refuses_a_missing_tag_and_a_taken_name_and_writes_nothing() {
        let ports = ports(vec![tag(1, "gift", true), tag(2, "shared", true)]);
        let before = rows(&ports);

        let missing =
            edit_tag(&ports, edit(9, json!({ "name": "x" })), DAY, DESK).expect_err("no Tag 9");
        let taken = edit_tag(&ports, edit(2, json!({ "name": "Gift!" })), DAY, DESK)
            .expect_err("gift is taken");

        assert_eq!(missing, Error::NotFound);
        assert_eq!(
            refusal_text(&missing),
            "No tag has this id. Call list_tags for the tags' ids."
        );
        assert_eq!(taken, Error::DuplicateName("gift".into()));
        assert_eq!(rows(&ports), before);
    }

    #[test]
    fn the_write_tools_are_add_tag_and_edit_tag_of_the_tags_domain_answering_json() {
        let ports = ports(vec![tag(1, "gift", true)]);
        let ports: &RefCell<dyn TagsPorts> = &ports;
        let tools = write_tools();

        let names: Vec<(&str, Option<bool>)> = tools
            .iter()
            .map(|tool| {
                (
                    tool.descriptor().name,
                    tool.descriptor().annotations.idempotent,
                )
            })
            .collect();
        let added = tools[0].call(
            ports,
            json!({ "name": "holiday" }),
            DAY,
            CLAUDE,
            &mut Vec::new(),
        );
        let refused = tools[0].call(ports, json!({ "name": "  " }), DAY, CLAUDE, &mut Vec::new());

        assert_eq!(names, [("add_tag", Some(false)), ("edit_tag", Some(true))]);
        assert!(tools.iter().all(|tool| tool.descriptor().domain == "tags"));
        let Ok(added) = added else {
            panic!("the add is written: {added:?}");
        };
        assert_eq!(
            (added["name"].clone(), added["changed"].clone()),
            (json!("holiday"), json!(true))
        );
        assert_eq!(
            refused,
            Err(lib_viper::assistant::ToolFailure::Refused(
                "A tag needs a name.".into()
            ))
        );
    }

    #[test]
    fn list_tags_is_one_read_tool_of_the_tags_domain() {
        let tools = tools();

        let [tool] = tools.as_slice() else {
            panic!("one tool, found {tools:?}");
        };
        assert_eq!(tool.descriptor().name, "list_tags");
        assert_eq!(tool.descriptor().domain, "tags");
        assert!(tool.descriptor().annotations.read_only);
    }

    #[test]
    fn list_tags_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let tags = InMemoryTags::sample();

        let listed = tool.call(&tags, json!({}), DAY).expect("no arguments");
        let refused = tool.call(&tags, json!({ "name": "gift" }), DAY);

        assert_eq!(
            listed["tags"].as_array().map(Vec::len),
            Some(tags.tags.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
