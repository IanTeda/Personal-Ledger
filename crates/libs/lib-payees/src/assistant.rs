//! The Payees' Assistant Tools (ADR-0069): `list_payees`, every Payee with its Payee Aliases over
//! the [`PayeeRepository`] read, and the write tools `add_payee` and `edit_payee` (ADR-0072), each
//! wrapping the Interactor the Add and Edit payee Dialogs run, over the [`PayeesPorts`] the Dialogs
//! share. Transport-free: the types derive `serde` and `schemars` and the descriptors are
//! `lib-viper`'s, so `lib-database` binds the read to its read snapshot and the writes to
//! `LedgerPorts`, and `lib-mcp` serves them without this crate knowing either.

use std::cell::RefCell;

use lib_core::{CategoryId, PayeeId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{
    AssistantTool, AssistantWrite, Change, Patch, Repeat, ToolContext, Wording,
};

use crate::interactor::{AddPayee, EditPayee};
use crate::{Error, Payee, PayeeDraft, PayeeRepository, PayeesPorts, Result, msg, sorted_by_name};

/// The key an Assistant's access to the Payees is set by (ADR-0070).
pub const DOMAIN: &str = "payees";

const LIST_PAYEES: &str = "list_payees";

const LIST_PAYEES_DESCRIPTION: &str = "Lists every Payee on the Ledger, A to Z by name, retired \
     (inactive) ones included, each with its Payee Aliases (the text a statement line is matched \
     to it by) and the id of its default Category, if it has one. Use a Payee's id, never its \
     name, to filter other tools by it.";

const ADD_PAYEE: &str = "add_payee";

const ADD_PAYEE_DESCRIPTION: &str = "Adds a Payee, active, with optional Payee Aliases (the text a \
     statement line is matched to it by) and an optional default Category, named by a leaf \
     Category's id from `list_categories`. Payee names are matched ignoring case, so a name or an \
     alias another Payee already has is refused. Makes one change; returns the Payee as written, \
     with `changed`.";

const EDIT_PAYEE: &str = "edit_payee";

const EDIT_PAYEE_DESCRIPTION: &str = "Renames a Payee, replaces its Payee Aliases or changes its \
     default Category, the Payee named by its id from `list_payees`. Send only the fields to \
     change: an omitted field stays, `default_category_id: null` clears the default. A rename keeps \
     the old name as an alias, and `aliases` replaces the whole list. Makes one change; returns the \
     Payee as it now stands, with `changed: false` when nothing differed.";

/// The Payees' tools, over the Payees read.
pub fn tools() -> Vec<AssistantTool<dyn PayeeRepository>> {
    vec![AssistantTool::read(
        LIST_PAYEES,
        LIST_PAYEES_DESCRIPTION,
        DOMAIN,
        list_payees,
    )]
}

/// The Payees' write tools, over the ports the Add and Edit payee Dialogs share, borrowed for the
/// one change each call makes.
pub fn write_tools() -> Vec<AssistantWrite<RefCell<dyn PayeesPorts>>> {
    vec![
        AssistantWrite::new(
            ADD_PAYEE,
            ADD_PAYEE_DESCRIPTION,
            DOMAIN,
            Repeat::Changes,
            add_payee,
            refusal_text,
        ),
        AssistantWrite::new(
            EDIT_PAYEE,
            EDIT_PAYEE_DESCRIPTION,
            DOMAIN,
            Repeat::Idempotent,
            edit_payee,
            refusal_text,
        ),
    ]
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
pub fn list_payees(payees: &dyn PayeeRepository, _: ListPayees, _: ToolContext) -> PayeeList {
    let rows = payees.payees();
    PayeeList {
        payees: sorted_by_name(&rows)
            .into_iter()
            .map(AssistantPayee::from)
            .collect(),
    }
}

/// `add_payee`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddPayeeArguments {
    /// The new Payee's name.
    pub name: String,
    /// The Payee's Payee Aliases; none when left out.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The id of the leaf Category new Splits to this Payee default to, from `list_categories`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub default_category_id: Option<CategoryId>,
}

/// `edit_payee`'s arguments: the Payee, and only the fields to change.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditPayeeArguments {
    /// The Payee's id, from `list_payees`.
    #[schemars(with = "String")]
    pub id: PayeeId,
    /// The Payee's new name; left out, the name stays.
    #[serde(default)]
    pub name: Option<String>,
    /// The Payee's whole new list of Payee Aliases; left out, the aliases stay.
    #[serde(default)]
    pub aliases: Option<Vec<String>>,
    /// The id of the Payee's new default Category, or `null` to clear it; left out, it stays.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub default_category_id: Patch<CategoryId>,
}

/// Refuses a default Category the Dialogs' select wouldn't offer.
fn check_default(
    ports: &dyn PayeesPorts,
    category: Option<CategoryId>,
    before: Option<CategoryId>,
) -> Result<()> {
    match category {
        Some(id)
            if Some(id) != before
                && !ports
                    .categories()
                    .payee_categories()
                    .iter()
                    .any(|leaf| leaf.id == id) =>
        {
            Err(Error::DefaultCategoryNotALeaf)
        }
        _ => Ok(()),
    }
}

/// Adds the Payee through [`AddPayee`], as the Add payee Dialog does.
pub fn add_payee(
    payees: &RefCell<dyn PayeesPorts>,
    arguments: AddPayeeArguments,
    _: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantPayee>> {
    let mut ports = payees.borrow_mut();
    check_default(&*ports, arguments.default_category_id, None)?;
    let payee = AddPayee(PayeeDraft {
        name: arguments.name,
        default_category: arguments.default_category_id,
        aliases: arguments.aliases,
    })
    .run(ports.split_mut().payees)?;
    Ok(Change {
        label: Some(msg::payees_assistant_added(wording.assistant, &payee.name)),
        question: Some(msg::payees_assistant_add_question(
            &payee.name,
            wording.ledger,
        )),
        row: AssistantPayee::from(&payee),
    })
}

/// Merges the fields sent into the Payee as it stands and edits it through [`EditPayee`], as the
/// Edit payee Dialog does; a merge that leaves the Payee as it was has no label (ADR-0072).
pub fn edit_payee(
    payees: &RefCell<dyn PayeesPorts>,
    arguments: EditPayeeArguments,
    _: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantPayee>> {
    let mut ports = payees.borrow_mut();
    let before = ports.payees().payee(arguments.id).ok_or(Error::NotFound)?;
    let default_category = arguments.default_category_id.merge(before.default_category);
    check_default(&*ports, default_category, before.default_category)?;
    let draft = PayeeDraft {
        name: arguments.name.unwrap_or_else(|| before.name.clone()),
        default_category,
        aliases: arguments.aliases.unwrap_or_else(|| before.aliases.clone()),
    };
    if draft.name == before.name
        && draft.default_category == before.default_category
        && draft.aliases == before.aliases
    {
        return Ok(Change::unchanged(AssistantPayee::from(&before)));
    }
    let payee = EditPayee {
        id: before.id,
        draft,
    }
    .run(ports.split_mut().payees)?;
    let (label, question) = if payee == before {
        (None, None)
    } else if payee.name == before.name {
        (
            Some(msg::payees_assistant_edited(wording.assistant, &payee.name)),
            Some(msg::payees_assistant_edit_question(
                &payee.name,
                wording.ledger,
            )),
        )
    } else {
        (
            Some(msg::payees_assistant_renamed(
                wording.assistant,
                &before.name,
                &payee.name,
            )),
            Some(msg::payees_assistant_rename_question(
                &before.name,
                &payee.name,
                wording.ledger,
            )),
        )
    };
    Ok(Change {
        row: AssistantPayee::from(&payee),
        label,
        question,
    })
}

/// A write's refusal as the Assistant's model reads it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NameRequired => msg::payees_assistant_refusal_name_required(),
        Error::NotFound => msg::payees_assistant_refusal_not_found(),
        Error::DefaultCategoryNotALeaf => msg::payees_assistant_refusal_not_a_leaf(),
        Error::InUse(_) => msg::payees_refusal_gone(),
        other @ (Error::DuplicateName(_) | Error::AliasTaken { .. }) => {
            crate::presenter::refusal_text(other)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: lib_core::Date::ymd(2026, 3, 15),
    };
    use crate::fake::InMemoryPayees;

    fn ports() -> RefCell<crate::fake::InMemoryPorts> {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        RefCell::new(crate::fake::InMemoryPorts::sample())
    }

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    const DESK: Wording<'static> = Wording {
        assistant: "Desk",
        ledger: "home.pldb",
    };

    fn rows(ports: &RefCell<crate::fake::InMemoryPorts>) -> Vec<Payee> {
        ports.borrow().payees.payees()
    }

    fn named(ports: &RefCell<crate::fake::InMemoryPorts>, name: &str) -> Payee {
        rows(ports)
            .into_iter()
            .find(|payee| payee.name == name)
            .expect("a sample Payee")
    }

    fn edit(id: PayeeId, arguments: serde_json::Value) -> EditPayeeArguments {
        let mut arguments = arguments;
        arguments["id"] = json!(id.to_string());
        serde_json::from_value(arguments).expect("edit_payee's arguments decode")
    }

    #[test]
    fn add_payee_adds_the_payee_active_and_labels_the_change_for_the_assistant() {
        let ports = ports();

        let change = add_payee(
            &ports,
            serde_json::from_value(json!({ "name": " Corner Shop ", "aliases": ["corner"] }))
                .expect("add_payee's arguments decode"),
            DAY,
            CLAUDE,
        )
        .expect("a free name");

        let added = named(&ports, "Corner Shop");
        assert_eq!(
            (added.aliases.clone(), added.is_active),
            (vec!["CORNER".to_string()], true)
        );
        assert_eq!(change.row, AssistantPayee::from(&added));
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code added Payee Corner Shop")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Add Payee Corner Shop in home.pldb?")
        );
    }

    #[test]
    fn add_payee_refuses_a_taken_name_a_taken_alias_and_a_default_that_is_not_a_leaf() {
        let ports = ports();
        let before = rows(&ports);

        let name = add_payee(
            &ports,
            serde_json::from_value(json!({ "name": "coles" })).expect("decodes"),
            DAY,
            DESK,
        )
        .expect_err("the name is taken");
        let alias = add_payee(
            &ports,
            serde_json::from_value(json!({ "name": "Corner Shop", "aliases": ["woolies"] }))
                .expect("decodes"),
            DAY,
            DESK,
        )
        .expect_err("the alias is taken");
        let category = add_payee(
            &ports,
            serde_json::from_value(
                json!({ "name": "Corner Shop", "default_category_id": CategoryId::new().to_string() }),
            )
            .expect("decodes"),
            DAY, DESK,
        )
        .expect_err("no such Category");

        assert_eq!(name, Error::DuplicateName("Coles".into()));
        assert_eq!(refusal_text(&name), "Coles already exists");
        assert!(matches!(alias, Error::AliasTaken { .. }));
        assert_eq!(category, Error::DefaultCategoryNotALeaf);
        assert_eq!(rows(&ports), before, "nothing is written");
    }

    #[test]
    fn edit_payee_keeps_what_is_omitted_and_a_rename_keeps_the_old_name_as_an_alias() {
        let ports = ports();
        let coles = named(&ports, "Coles");

        let change = edit(coles.id, json!({ "name": "Coles Central" }));
        let change = edit_payee(&ports, change, DAY, CLAUDE).expect("a free name");

        let edited = rows(&ports)
            .into_iter()
            .find(|payee| payee.id == coles.id)
            .expect("still there");
        assert_eq!(edited.name, "Coles Central");
        assert_eq!(edited.default_category, coles.default_category);
        assert!(edited.aliases.contains(&"COLES".to_string()));
        assert_eq!(change.row, AssistantPayee::from(&edited));
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code renamed Payee Coles to Coles Central")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Rename Payee Coles to Coles Central in home.pldb?")
        );
    }

    #[test]
    fn edit_payee_clears_the_default_category_on_null_and_replaces_the_aliases() {
        let ports = ports();
        let payee = rows(&ports)
            .into_iter()
            .find(|payee| payee.default_category.is_some())
            .expect("a sample Payee with a default");

        let change = edit_payee(
            &ports,
            edit(
                payee.id,
                json!({ "default_category_id": null, "aliases": ["zzz"] }),
            ),
            DAY,
            DESK,
        )
        .expect("the Payee is there");

        assert_eq!(change.row.default_category_id, None);
        assert_eq!(change.row.aliases, ["ZZZ"]);
        assert_eq!(change.row.name, payee.name);
        assert_eq!(
            change.label,
            Some(format!("Desk edited Payee {}", payee.name))
        );
        assert_eq!(
            change.question,
            Some(format!("Edit Payee {} in home.pldb?", payee.name))
        );
    }

    #[test]
    fn edit_payee_that_changes_nothing_writes_nothing_and_has_no_label() {
        let ports = ports();
        let coles = named(&ports, "Coles");
        let before = rows(&ports);

        let change = edit_payee(
            &ports,
            edit(coles.id, json!({ "name": "Coles" })),
            DAY,
            DESK,
        )
        .expect("the Payee is there");

        assert_eq!(change.label, None);
        assert_eq!(change.question, None);
        assert_eq!(rows(&ports), before);
    }

    #[test]
    fn edit_payee_refuses_a_missing_payee_and_a_taken_name_and_writes_nothing() {
        let ports = ports();
        let coles = named(&ports, "Coles");
        let before = rows(&ports);

        let missing = edit_payee(
            &ports,
            edit(PayeeId::new(), json!({ "name": "x" })),
            DAY,
            DESK,
        )
        .expect_err("no such Payee");
        let taken = edit_payee(
            &ports,
            edit(coles.id, json!({ "name": "woolworths" })),
            DAY,
            DESK,
        )
        .expect_err("taken");

        assert_eq!(missing, Error::NotFound);
        assert_eq!(
            refusal_text(&missing),
            "No payee has this id. Call list_payees for the payees' ids."
        );
        assert!(matches!(taken, Error::DuplicateName(_)));
        assert_eq!(rows(&ports), before);
    }

    #[test]
    fn the_write_tools_are_add_payee_and_edit_payee_of_the_payees_domain_answering_json() {
        let ports = ports();
        let ports: &RefCell<dyn PayeesPorts> = &ports;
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
            json!({ "name": "Corner Shop" }),
            DAY,
            CLAUDE,
            &mut Vec::new(),
        );
        let refused = tools[0].call(ports, json!({ "name": "  " }), DAY, CLAUDE, &mut Vec::new());

        assert_eq!(
            names,
            [("add_payee", Some(false)), ("edit_payee", Some(true))]
        );
        assert!(
            tools
                .iter()
                .all(|tool| tool.descriptor().domain == "payees")
        );
        let Ok(added) = added else {
            panic!("the add is written: {added:?}");
        };
        assert_eq!(
            (added["name"].clone(), added["changed"].clone()),
            (json!("Corner Shop"), json!(true))
        );
        assert_eq!(
            refused,
            Err(lib_viper::assistant::ToolFailure::Refused(
                "A payee needs a name.".into()
            ))
        );
    }

    #[test]
    fn list_payees_lists_every_payee_a_to_z_with_its_aliases() {
        let payees = InMemoryPayees {
            payees: crate::sample_payees(),
        };

        let listed = list_payees(&payees, ListPayees {}, DAY);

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

        let listed = list_payees(&payees, ListPayees {}, DAY);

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
        assert_eq!(tool.descriptor().name, "list_payees");
        assert_eq!(tool.descriptor().domain, "payees");
        assert!(tool.descriptor().annotations.read_only);
    }

    #[test]
    fn list_payees_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let payees = InMemoryPayees {
            payees: crate::sample_payees(),
        };

        let listed = tool.call(&payees, json!({}), DAY).expect("no arguments");
        let refused = tool.call(&payees, json!({ "name": "Woolworths" }), DAY);

        assert_eq!(
            listed["payees"].as_array().map(Vec::len),
            Some(payees.payees.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
