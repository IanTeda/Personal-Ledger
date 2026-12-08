//! The Categories' Assistant Tools (ADR-0069): `list_categories`, the Category tree over the
//! [`CategoryRepository`] read, and the write tools `add_category` and `rename_category`
//! (ADR-0072), each wrapping the Interactor the Add and Edit category Dialogs run, over the
//! [`AssistantWrites`] ports. Transport-free: the types derive `serde` and `schemars` and the
//! descriptors are `lib-viper`'s, so `lib-database` binds the read to its read snapshot and the
//! writes to `LedgerPorts`, and `lib-mcp` serves them without this crate knowing either.

use lib_core::{CategoryId, CategoryTypes};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use lib_viper::assistant::{AssistantTool, AssistantWrite, Change, Repeat, ToolContext, Wording};

use crate::interactor::{AddCategory, BudgetChange, RenameCategory};
use crate::protocols::{SharedCategories, SharedSavePorts};
use crate::{Category, CategoryRepository, Error, Result, msg};

/// The key an Assistant's access to the Categories is set by (ADR-0070).
pub const DOMAIN: &str = "categories";

const LIST_CATEGORIES: &str = "list_categories";

const LIST_CATEGORIES_DESCRIPTION: &str = "Lists every Category on the Ledger as a tree, each \
     parent before its children, with its Category Type (expense or income) and its parent's id. \
     A top-level Category has no parent. Use a Category's id, never its name, to filter other \
     tools by it.";

const ADD_CATEGORY: &str = "add_category";

const ADD_CATEGORY_DESCRIPTION: &str = "Adds a Category, named, under a parent Category's id from \
     `list_categories` or at the top level. Its `category_type` is `expense` or `income`, and \
     left out it is its parent's; a top-level Category needs one. Categories nest three levels \
     deep, a child has its parent's type, and a name another Category under the same parent has, \
     ignoring case, is refused. It sets no monthly budget. Makes one change; returns the Category \
     as written, with `changed`.";

const RENAME_CATEGORY: &str = "rename_category";

const RENAME_CATEGORY_DESCRIPTION: &str = "Renames one Category, named by its id from \
     `list_categories`. It keeps its parent and type, and a name another Category under the same \
     parent has, ignoring case, is refused; Uncategorised can't be renamed. Makes one change; \
     returns the Category as it now stands, with `changed: false` when the name was the same.";

/// What the Categories' write tools read and write: the Categories and the ports the Add and Edit
/// Dialogs save through (the usage, the Monthly budget and the handover). Two values, which the
/// Categories' ports trait doesn't hand out together, so the tools bind to this rather than to it.
pub trait AssistantWrites {
    fn categories(&self) -> SharedCategories;

    /// A value of its own over the same stores, as the Dialogs hold it, so the repository above
    /// is never borrowed while it writes.
    fn save_ports(&self) -> SharedSavePorts;
}

/// The Categories' write tools.
pub fn write_tools() -> Vec<AssistantWrite<dyn AssistantWrites>> {
    vec![
        AssistantWrite::new(
            ADD_CATEGORY,
            ADD_CATEGORY_DESCRIPTION,
            DOMAIN,
            Repeat::Changes,
            add_category,
            refusal_text,
        ),
        AssistantWrite::new(
            RENAME_CATEGORY,
            RENAME_CATEGORY_DESCRIPTION,
            DOMAIN,
            Repeat::Idempotent,
            rename_category,
            refusal_text,
        ),
    ]
}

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
pub fn list_categories(
    categories: &dyn CategoryRepository,
    _: ListCategories,
    _: ToolContext,
) -> CategoryList {
    CategoryList {
        categories: categories
            .categories()
            .iter()
            .map(AssistantCategory::from)
            .collect(),
    }
}

/// A Category's type as an Assistant names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AssistantCategoryType {
    Expense,
    Income,
}

impl From<AssistantCategoryType> for CategoryTypes {
    fn from(category_type: AssistantCategoryType) -> Self {
        match category_type {
            AssistantCategoryType::Expense => Self::Expense,
            AssistantCategoryType::Income => Self::Income,
        }
    }
}

/// `add_category`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCategoryArguments {
    /// The new Category's name.
    pub name: String,
    /// The id of the Category it goes under, from `list_categories`; top level when left out.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub parent_id: Option<CategoryId>,
    /// `expense` or `income`; its parent's when left out.
    #[serde(default)]
    pub category_type: Option<AssistantCategoryType>,
}

/// `rename_category`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameCategoryArguments {
    /// The Category's id, from `list_categories`.
    #[schemars(with = "String")]
    pub id: CategoryId,
    /// The Category's new name.
    pub name: String,
}

/// The name as the form saves it, refused when blank or when a sibling has it, ignoring case.
fn clean_name(
    rows: &[Category],
    own: Option<CategoryId>,
    parent: Option<CategoryId>,
    name: &str,
) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::NameRequired);
    }
    let taken = rows.iter().any(|category| {
        Some(category.id) != own
            && category.parent == parent
            && category.name.eq_ignore_ascii_case(name)
    });
    if taken {
        return Err(Error::NameTaken);
    }
    Ok(name.to_string())
}

/// Adds the Category through [`AddCategory`], as the Add category Dialog does, with
/// [`BudgetChange::Keep`] so it writes Categories only.
pub fn add_category(
    ports: &dyn AssistantWrites,
    arguments: AddCategoryArguments,
    context: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantCategory>> {
    let categories = ports.categories();
    let rows = categories.borrow().categories();
    let category_type = match (arguments.category_type, arguments.parent_id) {
        (Some(category_type), _) => category_type.into(),
        (None, Some(parent)) => rows
            .iter()
            .find(|category| category.id == parent)
            .map(|parent| parent.category_type.clone())
            .ok_or(Error::ParentNotFound)?,
        (None, None) => return Err(Error::TypeRequired),
    };
    let name = clean_name(&rows, None, arguments.parent_id, &arguments.name)?;
    let save = ports.save_ports();
    let category = AddCategory {
        name,
        parent_id: arguments.parent_id,
        category_type,
        monthly: BudgetChange::Keep,
        today: context.today,
    }
    .run(&mut *categories.borrow_mut(), &mut *save.borrow_mut())?;
    Ok(Change {
        label: Some(msg::categories_assistant_added(
            wording.assistant,
            &category.name,
        )),
        question: Some(msg::categories_assistant_add_question(
            &category.name,
            wording.ledger,
        )),
        row: AssistantCategory::from(&category),
    })
}

/// Renames the Category through [`RenameCategory`], as the Edit category Dialog does; the same name
/// writes nothing (ADR-0072).
pub fn rename_category(
    ports: &dyn AssistantWrites,
    arguments: RenameCategoryArguments,
    _: ToolContext,
    wording: Wording<'_>,
) -> Result<Change<AssistantCategory>> {
    let categories = ports.categories();
    let rows = categories.borrow().categories();
    let before = rows
        .iter()
        .find(|category| category.id == arguments.id)
        .cloned()
        .ok_or(Error::NotFound)?;
    let name = clean_name(&rows, Some(before.id), before.parent, &arguments.name)?;
    if name == before.name {
        return Ok(Change::unchanged(AssistantCategory::from(&before)));
    }
    let category = RenameCategory {
        id: before.id,
        name,
    }
    .run(&mut *categories.borrow_mut())?;
    Ok(Change {
        label: Some(msg::categories_assistant_renamed(
            wording.assistant,
            &before.name,
            &category.name,
        )),
        question: Some(msg::categories_assistant_rename_question(
            &before.name,
            &category.name,
            wording.ledger,
        )),
        row: AssistantCategory::from(&category),
    })
}

/// A write's refusal as the Assistant's model reads it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::NotFound => msg::categories_assistant_refusal_not_found(),
        error => crate::presenter::save_refusal_text(error),
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{CategoryTypes, Date};
    use serde_json::json;

    use super::*;

    const DAY: ToolContext = ToolContext {
        today: Date::ymd(2026, 11, 14),
    };
    use crate::fake::InMemoryCategories;
    use crate::tree_order;

    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::fake::InMemoryCategoryBudget;

    /// The Sample Ledger's Categories and a budget, read back through the handles a test keeps.
    struct Writes {
        categories: Rc<RefCell<InMemoryCategories>>,
        budget: Rc<RefCell<InMemoryCategoryBudget>>,
    }

    impl AssistantWrites for Writes {
        fn categories(&self) -> SharedCategories {
            self.categories.clone()
        }

        fn save_ports(&self) -> SharedSavePorts {
            self.budget.clone()
        }
    }

    const CLAUDE: Wording<'static> = Wording {
        assistant: "Claude Code",
        ledger: "home.pldb",
    };

    const DESK: Wording<'static> = Wording {
        assistant: "Desk",
        ledger: "home.pldb",
    };

    fn writes() -> Writes {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        Writes {
            categories: Rc::new(RefCell::new(InMemoryCategories::sample())),
            budget: Rc::new(RefCell::new(InMemoryCategoryBudget::default())),
        }
    }

    fn rows(writes: &Writes) -> Vec<Category> {
        writes.categories.borrow().categories.clone()
    }

    fn named(writes: &Writes, name: &str) -> Category {
        rows(writes)
            .into_iter()
            .find(|category| category.name == name)
            .expect("a sample Category")
    }

    fn decoded(arguments: serde_json::Value) -> AddCategoryArguments {
        serde_json::from_value(arguments).expect("add_category's arguments decode")
    }

    fn add(writes: &Writes, arguments: serde_json::Value) -> Result<Change<AssistantCategory>> {
        add_category(writes, decoded(arguments), DAY, CLAUDE)
    }

    #[test]
    fn add_category_adds_a_child_with_its_parents_type_and_labels_the_change() {
        let writes = writes();
        let food = named(&writes, "Food");

        let change = add(
            &writes,
            json!({ "name": " Takeaway ", "parent_id": food.id.to_string() }),
        )
        .expect("Food takes children");

        let added = named(&writes, "Takeaway");
        assert_eq!(
            (added.parent, added.category_type.clone()),
            (Some(food.id), food.category_type)
        );
        assert_eq!(change.row, AssistantCategory::from(&added));
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code added Category Takeaway")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Add Category Takeaway in home.pldb?")
        );
        assert!(
            writes.budget.borrow().written_on.is_empty(),
            "no monthly budget is written"
        );
    }

    #[test]
    fn add_category_adds_a_top_level_one_of_the_type_asked_for() {
        let writes = writes();

        let change = add(
            &writes,
            json!({ "name": "Side income", "category_type": "income" }),
        )
        .expect("a free name");

        assert_eq!(
            (change.row.parent_id, change.row.category_type.as_str()),
            (None, "income")
        );
    }

    #[test]
    fn add_category_refuses_what_the_form_refuses_and_writes_nothing() {
        let writes = writes();
        let food = named(&writes, "Food");
        let before = rows(&writes);
        let child = |name: &str| json!({ "name": name, "parent_id": food.id.to_string() });

        let taken = add(&writes, child("groceries")).expect_err("a sibling has it");
        let blank = add(&writes, child("  ")).expect_err("blank");
        let typeless = add(&writes, json!({ "name": "Gifts" })).expect_err("no type");
        let mismatch = add(
            &writes,
            json!({ "name": "Gifts", "parent_id": food.id.to_string(), "category_type": "income" }),
        )
        .expect_err("the parent is an expense");
        let orphan = add(
            &writes,
            json!({ "name": "Gifts", "parent_id": CategoryId::new().to_string() }),
        )
        .expect_err("no such parent");

        assert_eq!(taken, Error::NameTaken);
        assert_eq!(
            refusal_text(&taken),
            "Another category under that parent already has this name."
        );
        assert_eq!(blank, Error::NameRequired);
        assert_eq!(typeless, Error::TypeRequired);
        assert_eq!(mismatch, Error::TypeMismatch);
        assert_eq!(orphan, Error::ParentNotFound);
        assert_eq!(rows(&writes), before);
    }

    #[test]
    fn rename_category_renames_it_keeping_its_parent_and_type() {
        let writes = writes();
        let dining = named(&writes, "Dining");

        let change = rename_category(
            &writes,
            RenameCategoryArguments {
                id: dining.id,
                name: " Eating out ".into(),
            },
            DAY,
            CLAUDE,
        )
        .expect("a free name");

        let renamed = named(&writes, "Eating out");
        assert_eq!(
            (renamed.id, renamed.parent, renamed.category_type.clone()),
            (dining.id, dining.parent, dining.category_type)
        );
        assert_eq!(change.row, AssistantCategory::from(&renamed));
        assert_eq!(
            change.label.as_deref(),
            Some("Claude Code renamed Category Dining to Eating out")
        );
        assert_eq!(
            change.question.as_deref(),
            Some("Rename Category Dining to Eating out in home.pldb?")
        );
    }

    #[test]
    fn rename_category_to_the_same_name_writes_nothing_and_has_no_label() {
        let writes = writes();
        let dining = named(&writes, "Dining");
        let before = rows(&writes);

        let change = rename_category(
            &writes,
            RenameCategoryArguments {
                id: dining.id,
                name: "Dining".into(),
            },
            DAY,
            DESK,
        )
        .expect("the Category is there");

        assert_eq!(change.label, None);
        assert_eq!(change.question, None);
        assert_eq!(change.row.name, "Dining");
        assert_eq!(rows(&writes), before);
    }

    #[test]
    fn rename_category_refuses_a_missing_one_a_taken_name_and_uncategorised() {
        let writes = writes();
        let dining = named(&writes, "Dining");
        let uncategorised = crate::get_or_create_uncategorised(
            &mut writes.categories.borrow_mut().categories,
            CategoryTypes::Expense,
        );
        let before = rows(&writes);
        let rename = |id, name: &str| {
            rename_category(
                &writes,
                RenameCategoryArguments {
                    id,
                    name: name.into(),
                },
                DAY,
                DESK,
            )
        };

        let missing = rename(CategoryId::new(), "x").expect_err("no such Category");
        let taken = rename(dining.id, "Groceries").expect_err("a sibling has it");
        let fixed = rename(uncategorised, "Misc").expect_err("fixed");

        assert_eq!(missing, Error::NotFound);
        assert_eq!(
            refusal_text(&missing),
            "No category has this id. Call list_categories for the categories' ids."
        );
        assert_eq!(taken, Error::NameTaken);
        assert_eq!(fixed, Error::UncategorisedFixed);
        assert_eq!(rows(&writes), before);
    }

    #[test]
    fn the_write_tools_are_add_category_and_rename_category_answering_json() {
        let writes = writes();
        let writes: &dyn AssistantWrites = &writes;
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
            writes,
            json!({ "name": "Side income", "category_type": "income" }),
            DAY,
            CLAUDE,
            &mut Vec::new(),
        );
        let refused = tools[0].call(
            writes,
            json!({ "name": " " , "category_type": "income" }),
            DAY,
            DESK,
            &mut Vec::new(),
        );

        assert_eq!(
            names,
            [
                ("add_category", Some(false)),
                ("rename_category", Some(true))
            ]
        );
        assert!(
            tools
                .iter()
                .all(|tool| tool.descriptor().domain == "categories")
        );
        let Ok(added) = added else {
            panic!("the add is written: {added:?}");
        };
        assert_eq!(
            (added["name"].clone(), added["changed"].clone()),
            (json!("Side income"), json!(true))
        );
        assert_eq!(
            refused,
            Err(lib_viper::assistant::ToolFailure::Refused(
                "A category needs a name.".into()
            ))
        );
    }

    #[test]
    fn list_categories_lists_the_tree_in_the_pages_order() {
        let categories = InMemoryCategories::sample();

        let listed = list_categories(&categories, ListCategories {}, DAY);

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

        let listed = list_categories(&categories, ListCategories {}, DAY);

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
        assert_eq!(tool.descriptor().name, "list_categories");
        assert_eq!(tool.descriptor().domain, "categories");
        assert!(tool.descriptor().annotations.read_only);
    }

    #[test]
    fn list_categories_answers_json_with_no_arguments_and_refuses_unknown_ones() {
        let tool = tools().remove(0);
        let categories = InMemoryCategories::sample();

        let listed = tool
            .call(&categories, json!({}), DAY)
            .expect("no arguments");
        let refused = tool.call(&categories, json!({ "name": "Food" }), DAY);

        assert_eq!(
            listed["categories"].as_array().map(Vec::len),
            Some(categories.categories.len())
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
