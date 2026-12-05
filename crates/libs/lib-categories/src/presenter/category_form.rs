//! The Add and Edit category Dialogs (`docs/ux/desktop-mockups/18-categories/README.md`'s 5b, 5c):
//! one form, Edit pre-filled from the Category.
//!
//! - The fields, in `Tab` order: Name, Parent category (none, then each Category it may go
//!   under), Type (Expense or Income) and Monthly budget.
//! - A child takes its parent's type, so the type is chosen only at top level, and on Edit only
//!   for a Category already at top level; a type chosen there cascades to its subtree on save.
//! - Add offers every Category above the depth cap as a parent; Edit leaves out the Category's own
//!   subtree and any parent that would nest it past three levels.
//! - Uncategorised is fixed: Add never offers it as a parent, and its Edit opens with Name, Parent
//!   and Type read-only and only the Monthly budget settable.
//! - Name is required and unique among its siblings, ignoring case, checked live.
//! - Monthly budget is the Category's amount this month in the one Budget the Dialogs save into.
//!   It is read-only on a parent, which shows its leaves' sum, and while that Budget is archived.
//!   Blank tracks only: an Add leaves the Budget alone, and an Edit stops the amount.
//!
//! The parents, the usage and the budget are read when the Dialog opens, as it is modal. A confirm
//! is lent the budget port, and a refusal stays in the Dialog.

use std::collections::BTreeMap;

use lib_core::{CategoryId, CategoryTypes, Clock, Date, Money};
use lib_locale::format::format_month;
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextField, decimal_amount};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView, count};

use super::{save_refusal_text, type_in_use_text};
use crate::interactor::{AddCategory, BudgetChange, EditCategory};
use crate::protocols::{
    CategoriesOutcome, CategoryChange, CategorySavePorts, Holdings, ParentStop, SharedCategories,
    SharedSavePorts, TypeChangeBlockers,
};
use crate::{
    Category, depth, descendants_inclusive, get, is_leaf, is_uncategorised, move_exceeds_depth,
    msg, path,
};

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CategoryField {
    #[default]
    Name,
    Parent,
    Type,
    Budget,
}

impl CategoryField {
    const ORDER: [Self; 4] = [Self::Name, Self::Parent, Self::Type, Self::Budget];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CategoryFormEvent {
    /// A click on the type's segmented control, closing the parent's list.
    Type(CategoryTypes),
    /// A click on the Parent category: on its field, which focuses it and opens or closes its
    /// list, on a row of its open list, or outside that list. A fixed Category's has no list.
    Select(CategoryField, SelectEvent),
    /// A click on a field, which commits an open list's highlight.
    Focus(CategoryField),
    /// A Dialog command or typed key, which the Presenter reads for the focused field.
    Input(DialogInput),
    /// Saves a valid form and closes the Dialog; a refusal stays on the form.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The name's problem, checked live.
    pub name_error: Option<String>,
    pub parent: SelectView<Option<CategoryId>>,
    /// The Parent category's list: open, and its highlight.
    pub parent_list: SelectList,
    /// The type's segmented control.
    pub category_type: SelectView<CategoryTypes>,
    /// Whether the type follows the parent, drawn dimmed and not clickable.
    pub type_locked: bool,
    /// Name is read-only: Uncategorised keeps its name.
    pub name_read_only: bool,
    /// Parent category is read-only: Uncategorised stays at top level.
    pub parent_read_only: bool,
    pub budget: BudgetField,
    /// The suffix on Parent category's and Monthly budget's labels.
    pub optional: String,
    /// The note under the fields.
    pub notice: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// Edit, rather than Add.
    pub editing: bool,
    pub focused: CategoryField,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// The Monthly budget field as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetField {
    pub field: TextFieldView,
    /// What shows in place of the input while it is read-only.
    pub read_only: Option<String>,
}

/// Why the Monthly budget can't be typed into.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BudgetLock {
    /// A parent only rolls up its children.
    Parent,
    /// The Budget it saves into, named, is archived.
    Archived(String),
}

/// The Category an Edit saves, as it opened.
struct Editing {
    id: CategoryId,
    /// The Splits in it and its subtree.
    splits: usize,
    is_parent: bool,
    top_level: bool,
    /// Uncategorised: Name, Parent and Type can't change.
    fixed: bool,
    /// The type it opened with, and what in its subtree Budgets and Bill Plans use: a type change
    /// is refused while that is anything.
    original_type: CategoryTypes,
    name_on_open: String,
    blockers: TypeChangeBlockers,
}

pub struct CategoryFormPresenter {
    categories: SharedCategories,
    /// What the form reads when it opens and the confirm writes through.
    ports: SharedSavePorts,
    keys: DialogKeys,
    /// The day each read and the confirm's save are made as of, read when they run.
    clock: Clock,
    editing: Option<Editing>,
    /// Where each offered parent is budgeted, read when the Dialog opened.
    stops: BTreeMap<CategoryId, ParentStop>,
    /// What each offered parent holds that a first child would take, read when the Dialog opened.
    holdings: BTreeMap<CategoryId, Holdings>,
    name: TextField,
    /// Over the parents offered when the Dialog opens.
    parent: Select<Option<CategoryId>>,
    category_type: CategoryTypes,
    budget: TextField,
    lock: Option<BudgetLock>,
    focused: CategoryField,
    refusal: Option<String>,
}

impl CategoryFormPresenter {
    /// The select `field` is, `None` for a text field.
    fn select(&self, field: CategoryField) -> Option<&dyn AnySelect> {
        (field == CategoryField::Parent).then_some(&self.parent as &dyn AnySelect)
    }

    /// [`Self::select`] for a write.
    fn select_mut(&mut self, field: CategoryField) -> Option<&mut dyn AnySelect> {
        (field == CategoryField::Parent).then_some(&mut self.parent as &mut dyn AnySelect)
    }

    /// A fresh Add form, at top level as an Expense or under `parent` as its type. `ports` are what
    /// it reads now and its confirm writes through; `keys` are the Dialog keymap's chords, which
    /// its hints show.
    pub fn add(
        categories: SharedCategories,
        ports: SharedSavePorts,
        parent: Option<CategoryId>,
        clock: Clock,
        keys: DialogKeys,
    ) -> Self {
        let today = clock.today();
        let guard = ports.borrow();
        let budget = &*guard;
        let rows = categories.borrow().categories();
        let parents = choices(
            &rows,
            rows.iter()
                .filter(|c| depth(&rows, c.id) < 2 && !is_uncategorised(c))
                .collect(),
        );
        let parent = parent.filter(|id| parents.iter().any(|choice| choice.value == Some(*id)));
        let category_type = parent
            .and_then(|id| get(&rows, id))
            .map_or(CategoryTypes::Expense, |p| p.category_type.clone());
        let lock = budget
            .monthly_budget(&rows, None, today)
            .archived
            .map(BudgetLock::Archived);
        let (stops, holdings) = (
            parent_stops(budget, &parents, today),
            parent_holdings(budget, &parents),
        );
        Self {
            stops,
            holdings,
            categories,
            ports: ports.clone(),
            keys,
            clock,
            editing: None,
            name: TextField::single_line(""),
            parent: Select::new(parents, Some(parent)),
            category_type,
            budget: budget_field(""),
            lock,
            focused: CategoryField::Name,
            refusal: None,
        }
    }

    /// The Edit form pre-filled from Category `id`, or `None` when it is gone. Its Monthly budget
    /// shows this month's amount, a parent's being its leaves' sum.
    pub fn edit(
        categories: SharedCategories,
        ports: SharedSavePorts,
        id: CategoryId,
        clock: Clock,
        keys: DialogKeys,
    ) -> Option<Self> {
        let today = clock.today();
        let guard = ports.borrow();
        let budget = &*guard;
        let usage = budget;
        let rows = categories.borrow().categories();
        let category = get(&rows, id)?.clone();
        let subtree = descendants_inclusive(&rows, id);
        let offered = rows
            .iter()
            .filter(|c| {
                !subtree.contains(&c.id)
                    && !move_exceeds_depth(&rows, id, c.id)
                    && !is_uncategorised(c)
            })
            .collect();
        let monthly = budget.monthly_budget(&rows, Some(id), today);
        let is_parent = !is_leaf(&rows, id);
        let lock = if is_parent {
            Some(BudgetLock::Parent)
        } else {
            monthly.archived.map(BudgetLock::Archived)
        };
        let parents = choices(&rows, offered);
        let (stops, holdings) = (
            parent_stops(budget, &parents, today),
            parent_holdings(budget, &parents),
        );
        Some(Self {
            stops,
            holdings,
            ports: ports.clone(),
            keys,
            clock,
            editing: Some(Editing {
                id,
                splits: subtree
                    .iter()
                    .map(|below| usage.category_usage(*below).splits)
                    .sum(),
                is_parent,
                top_level: category.parent.is_none(),
                fixed: is_uncategorised(&category),
                original_type: category.category_type.clone(),
                name_on_open: category.name.clone(),
                blockers: usage.type_change_blockers(&subtree, today),
            }),
            categories,
            name: TextField::single_line(category.name),
            parent: Select::new(parents, Some(category.parent)),
            category_type: category.category_type,
            budget: budget_field(
                monthly
                    .amount
                    .map(|amount| amount.0.to_string())
                    .unwrap_or_default(),
            ),
            lock,
            focused: CategoryField::Name,
            refusal: None,
        })
    }
}

impl Presenter for CategoryFormPresenter {
    type Event = CategoryFormEvent;
    type ViewModel = CategoryFormViewModel;
    type Router<'r> = dyn DialogRouter<CategoriesOutcome> + 'r;

    fn handle(&mut self, event: CategoryFormEvent, router: &mut Self::Router<'_>) {
        match event {
            CategoryFormEvent::Input(input) => self.input(input, router),
            CategoryFormEvent::Confirm => self.save(router),
            CategoryFormEvent::Type(category_type) => {
                self.parent.close();
                self.pick_type(category_type);
            }
            CategoryFormEvent::Select(CategoryField::Parent, event) => {
                if event == SelectEvent::Toggle {
                    self.focus(CategoryField::Parent);
                }
                if !self.fixed() {
                    let outcome = self.parent.event(event);
                    self.parent_changed(outcome);
                }
            }
            CategoryFormEvent::Select(..) => {}
            CategoryFormEvent::Focus(field) => self.focus(field),
            CategoryFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> CategoryFormViewModel {
        self.build_view_model()
    }
}

impl DialogPresenter for CategoryFormPresenter {
    type Outcome = CategoriesOutcome;

    fn input_event(input: DialogInput) -> CategoryFormEvent {
        CategoryFormEvent::Input(input)
    }

    fn confirm_event() -> CategoryFormEvent {
        CategoryFormEvent::Confirm
    }

    fn cancel_event() -> CategoryFormEvent {
        CategoryFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        !self.name.text().trim().is_empty() && !self.name_taken()
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        self.select(self.focused)
    }

    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        self.select_mut(self.focused)
    }

    /// The focused field, when it is a text field that takes typing: a fixed Category's name and
    /// a locked budget are read-only.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            CategoryField::Name => (!self.fixed()).then(|| self.name_view()),
            CategoryField::Budget => self.lock.is_none().then(|| self.budget_view()),
            CategoryField::Parent | CategoryField::Type => None,
        }
    }
}

/// The Monthly budget box holding `text`, taking only an amount's characters, typed or pasted.
fn budget_field(text: impl Into<String>) -> TextField {
    TextField::single_line(text).accepting(decimal_amount)
}

impl CategoryFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::categories_name_placeholder(),
            self.focused == CategoryField::Name,
        )
    }

    fn budget_view(&self) -> TextFieldView {
        self.budget.view(
            msg::categories_field_monthly_budget(),
            msg::categories_budget_placeholder(),
            self.focused == CategoryField::Budget,
        )
    }

    /// Reads a Dialog command or typed key for the focused field: `select` and `submit` confirm a
    /// valid form through its ports, except that `select` on the Parent category opens its list and
    /// picks from it; typing edits Name and Monthly budget and goes nowhere on the select or Type;
    /// the arrows step the select and switch Type; the field keys move focus, wrapping and
    /// committing an open list's highlight.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<CategoriesOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField | DialogInput::PreviousField, _) => {
                self.leave_field();
                let order = CategoryField::ORDER;
                let at = order.iter().position(|f| *f == self.focused).unwrap_or(0);
                let next = if input == DialogInput::PreviousField {
                    at + order.len() - 1
                } else {
                    at + 1
                };
                self.focused = order[next % order.len()];
            }
            (DialogInput::Submit, _) => self.save(router),
            (_, CategoryField::Parent) if self.fixed() => {}
            (_, CategoryField::Parent) => {
                // A select swallows typing, so it never reaches the Shell.
                let outcome = self.parent.input(input);
                self.parent_changed(outcome);
            }
            (DialogInput::Select, _) => self.save(router),
            (DialogInput::SelectNext | DialogInput::SelectPrevious, CategoryField::Type) => {
                let other = match self.category_type {
                    CategoryTypes::Expense => CategoryTypes::Income,
                    CategoryTypes::Income => CategoryTypes::Expense,
                };
                self.pick_type(other);
            }
            (input, CategoryField::Name) => {
                if let DialogInput::Text(edit) = input
                    && !self.fixed()
                {
                    self.name.edit(edit);
                    self.refusal = None;
                }
            }
            (input, CategoryField::Budget) => {
                if let DialogInput::Text(edit) = input
                    && self.lock.is_none()
                {
                    self.budget.edit(edit);
                }
            }
            _ => {}
        }
    }

    /// The parent chosen, `None` at top level.
    fn parent(&self) -> Option<CategoryId> {
        self.parent.chosen().copied().flatten()
    }

    /// A new parent brings its type with it.
    fn parent_changed(&mut self, outcome: SelectOutcome) {
        if outcome != SelectOutcome::Changed {
            return;
        }
        if let Some(parent) = self.parent().and_then(|id| self.category(id)) {
            self.category_type = parent.category_type;
        }
    }

    /// Focus moves to `field`, committing the select losing it.
    fn focus(&mut self, field: CategoryField) {
        if field != self.focused {
            self.leave_field();
        }
        self.focused = field;
    }

    fn leave_field(&mut self) {
        if self.focused == CategoryField::Parent && !self.fixed() {
            let outcome = self.leave_focused();
            self.parent_changed(outcome);
        }
    }

    fn pick_type(&mut self, category_type: CategoryTypes) {
        if !self.type_locked() {
            self.category_type = category_type;
        }
    }

    /// Saves the form through the Interactor, the budget written through its ports, and closes the
    /// Dialog; a refusal stays on the form. A form that can't confirm does nothing.
    fn save(&mut self, router: &mut dyn DialogRouter<CategoriesOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let mut ports = self.ports.borrow_mut();
        let budget = &mut *ports;
        let name = self.name.text().trim().to_string();
        let monthly = self.budget_change();
        let today = self.clock.today();
        let saved = {
            let mut categories = self.categories.borrow_mut();
            match &self.editing {
                Some(editing) => EditCategory {
                    id: editing.id,
                    name,
                    parent_id: self.parent(),
                    category_type: Some(self.category_type.clone()),
                    monthly,
                    today,
                }
                .run(&mut *categories, budget),
                None => AddCategory {
                    name,
                    parent_id: self.parent(),
                    category_type: self.category_type.clone(),
                    monthly,
                    today,
                }
                .run(&mut *categories, budget),
            }
        };
        match saved {
            Ok(category) => {
                router.notify(Notice::Changed(if self.editing.is_some() {
                    msg::categories_changed_edited(&category.name)
                } else {
                    msg::categories_changed_added(&category.name)
                }));
                router.close(Some(CategoriesOutcome {
                    change: CategoryChange::Saved,
                    id: category.id,
                    name: category.name,
                }));
            }
            Err(refusal) => self.refusal = Some(save_refusal_text(&refusal)),
        }
    }

    fn build_view_model(&self) -> CategoryFormViewModel {
        let (title, submit) = if self.editing.is_some() {
            (msg::categories_edit_title(), msg::categories_edit_submit())
        } else {
            (msg::categories_add_title(), msg::categories_add_submit())
        };
        CategoryFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            name_error: self.name_taken().then(msg::categories_name_taken),
            parent: self.parent.view(
                msg::categories_field_parent(),
                self.focused == CategoryField::Parent,
            ),
            parent_list: self.parent.list(),
            category_type: SelectView {
                label: lib_locale::msg::column_type(),
                options: [CategoryTypes::Expense, CategoryTypes::Income]
                    .into_iter()
                    .map(|value| Choice {
                        label: type_label(&value),
                        value,
                    })
                    .collect(),
                chosen: Some(self.category_type.clone()),
                focused: self.focused == CategoryField::Type,
            },
            type_locked: self.type_locked(),
            name_read_only: self.fixed(),
            parent_read_only: self.fixed(),
            budget: BudgetField {
                field: self.budget_view(),
                read_only: self.read_only_budget(),
            },
            optional: msg::categories_field_optional(),
            notice: self.notice(),
            refusal: self.refusal.clone(),
            editing: self.editing.is_some(),
            focused: self.focused,
            hints: self.hints(),
        }
    }

    /// Cancel, confirm and the next field, from the Dialog keys.
    fn hints(&self) -> Vec<Hint> {
        vec![
            self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
            self.keys
                .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
            self.keys
                .hint(NEXT_FIELD, lib_locale::msg::dialog_hint_next_field()),
        ]
    }

    fn category(&self, id: CategoryId) -> Option<Category> {
        self.categories.borrow().category(id)
    }

    /// A child's type is its parent's, and on Edit only a Category already at top level changes
    /// type.
    fn type_locked(&self) -> bool {
        self.parent().is_some()
            || self.fixed()
            || self
                .editing
                .as_ref()
                .is_some_and(|editing| !editing.top_level)
    }

    /// Editing Uncategorised, whose Name, Parent and Type are fixed.
    fn fixed(&self) -> bool {
        self.editing.as_ref().is_some_and(|editing| editing.fixed)
    }

    /// Another Category under the same parent has this name, ignoring case.
    fn name_taken(&self) -> bool {
        let name = self.name.text().trim();
        let own = self.editing.as_ref().map(|editing| editing.id);
        !name.is_empty()
            && self.categories.borrow().categories().iter().any(|c| {
                Some(c.id) != own && c.parent == self.parent() && c.name.eq_ignore_ascii_case(name)
            })
    }

    /// What the save does to the Monthly budget. Text that isn't an amount leaves it alone.
    fn budget_change(&self) -> BudgetChange {
        if self.lock.is_some() {
            return BudgetChange::Keep;
        }
        if self.budget.text().trim().is_empty() {
            return if self.editing.is_some() {
                BudgetChange::Stop
            } else {
                BudgetChange::Keep
            };
        }
        self.budget
            .text()
            .trim()
            .parse::<Money>()
            .map_or(BudgetChange::Keep, BudgetChange::Set)
    }

    fn read_only_budget(&self) -> Option<String> {
        let amount = (!self.budget.is_empty()).then_some(self.budget.text());
        match self.lock.as_ref()? {
            BudgetLock::Parent => Some(match amount {
                Some(amount) => msg::categories_parent_budget_rollup_sum(amount),
                None => msg::categories_parent_budget_rollup(),
            }),
            BudgetLock::Archived(budget) => Some(msg::categories_budget_archived(
                &amount.map_or_else(msg::categories_budget_none, str::to_string),
                budget,
            )),
        }
    }

    /// Where the chosen parent is budgeted, when this save would give it its first child.
    fn parent_stop(&self) -> Option<(Category, ParentStop)> {
        let parent = self.category(self.parent()?)?;
        let rows = self.categories.borrow().categories();
        let stop = *self.stops.get(&parent.id)?;
        is_leaf(&rows, parent.id).then_some((parent, stop))
    }

    /// What the chosen parent hands to this Category, when the save would give it its first child.
    fn handover_notice(&self) -> Option<String> {
        let parent = self.category(self.parent()?)?;
        let rows = self.categories.borrow().categories();
        let held = *self.holdings.get(&parent.id)?;
        if !is_leaf(&rows, parent.id) {
            return None;
        }
        let mut parts = Vec::new();
        if held.splits > 0 {
            parts.push(msg::categories_handover_splits(count(held.splits)));
        }
        if held.bill_plans > 0 {
            parts.push(msg::categories_handover_bill_plans(count(held.bill_plans)));
        }
        if held.payee_defaults > 0 {
            parts.push(msg::categories_handover_payee_defaults(count(
                held.payee_defaults,
            )));
        }
        let rows = match parts.as_slice() {
            [one] => one.clone(),
            [first, second] => msg::categories_handover_two(first, second),
            [first, second, third] => msg::categories_handover_three(first, second, third),
            _ => return None,
        };
        let name = self.name.text().trim();
        let child = if name.is_empty() {
            msg::categories_handover_this_category()
        } else {
            name.to_string()
        };
        Some(msg::categories_notice_handover(&parent.name, &rows, &child))
    }

    /// Why the picked type is refused, as soon as it is picked.
    fn type_in_use_notice(&self) -> Option<String> {
        let editing = self.editing.as_ref()?;
        (editing.top_level
            && self.category_type != editing.original_type
            && !editing.blockers.is_empty())
        .then(|| type_in_use_text(&editing.name_on_open, &self.category_type, editing.blockers))
    }

    fn notice(&self) -> String {
        if let Some(notice) = self.type_in_use_notice() {
            return notice;
        }
        let stop = self.parent_stop().map(|(parent, stop)| {
            msg::categories_notice_parent_stop(
                &parent.name,
                &format_month(stop.month),
                count(stop.budgets),
            )
        });
        match (stop, self.handover_notice()) {
            (Some(stop), Some(handover)) => return format!("{stop} {handover}"),
            (Some(notice), None) | (None, Some(notice)) => return notice,
            (None, None) => {}
        }
        let nested = self
            .parent()
            .and_then(|id| self.category(id))
            .map(|parent| {
                msg::categories_notice_nested(&parent.name, &type_label(&parent.category_type))
            });
        match &self.editing {
            Some(editing) if editing.fixed => msg::categories_edit_uncategorised_notice(),
            Some(editing) if editing.splits > 0 => {
                msg::categories_edit_usage_notice(count(editing.splits))
            }
            Some(editing) => nested.unwrap_or_else(|| {
                if editing.is_parent {
                    msg::categories_edit_parent_notice()
                } else {
                    msg::categories_edit_notice()
                }
            }),
            None => nested.unwrap_or_else(msg::categories_notice_default),
        }
    }
}

/// Where each parent on offer is budgeted this month.
fn parent_stops(
    budget: &dyn CategorySavePorts,
    parents: &[Choice<Option<CategoryId>>],
    today: Date,
) -> BTreeMap<CategoryId, ParentStop> {
    parents
        .iter()
        .filter_map(|choice| choice.value)
        .filter_map(|id| Some((id, budget.parent_stop(id, today)?)))
        .collect()
}

/// What each parent on offer holds, left out when it holds nothing.
fn parent_holdings(
    ports: &dyn CategorySavePorts,
    parents: &[Choice<Option<CategoryId>>],
) -> BTreeMap<CategoryId, Holdings> {
    parents
        .iter()
        .filter_map(|choice| choice.value)
        .map(|id| (id, ports.holdings(id)))
        .filter(|(_, held)| !held.is_empty())
        .collect()
}

/// None, then each of `offered` by its path, in tree order.
fn choices(rows: &[Category], offered: Vec<&Category>) -> Vec<Choice<Option<CategoryId>>> {
    std::iter::once(Choice {
        value: None,
        label: msg::categories_parent_none(),
    })
    .chain(offered.into_iter().map(|category| Choice {
        value: Some(category.id),
        label: path(rows, category.id).unwrap_or_else(|| category.name.clone()),
    }))
    .collect()
}

fn type_label(category_type: &CategoryTypes) -> String {
    match category_type {
        CategoryTypes::Expense => msg::categories_type_expense(),
        CategoryTypes::Income => msg::categories_type_income(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::super::test_support::sample;
    use super::*;

    /// A Clock on a day inside a month a Budget Amount can start in.
    fn clock() -> Clock {
        Clock::fixed(Date::ymd(2026, 11, 14))
    }

    /// One event or several, so a typed field and plain events share one list.
    trait Steps {
        fn steps(self) -> Vec<CategoryFormEvent>;
    }

    impl Steps for CategoryFormEvent {
        fn steps(self) -> Vec<CategoryFormEvent> {
            vec![self]
        }
    }

    impl Steps for Vec<CategoryFormEvent> {
        fn steps(self) -> Vec<CategoryFormEvent> {
            self
        }
    }

    macro_rules! events {
        ($($step:expr),* $(,)?) => {{
            let mut all = Vec::new();
            $(all.extend(Steps::steps($step));)*
            all
        }};
    }
    use crate::CategoryRepository as _;
    use crate::Error;
    use crate::fake::{InMemoryCategoryBudget, RecordingRouter, RouterCall};
    use crate::protocols::{CategoryBudget, CategoryHandover, CategoryUsage, CategoryUse};
    use lib_viper::text_field::TextEdit;

    const HOUSING: CategoryId = CategoryId::seed(1);
    const UTILITIES: CategoryId = CategoryId::seed(3);
    const FOOD: CategoryId = CategoryId::seed(6);
    const GROCERIES: CategoryId = CategoryId::seed(7);
    const TRANSPORT: CategoryId = CategoryId::seed(9);
    const SALARY: CategoryId = CategoryId::seed(11);

    fn money(text: &str) -> Money {
        text.parse().expect("an amount")
    }

    fn send(form: &mut CategoryFormPresenter, events: Vec<CategoryFormEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    /// Picks `parent` through a click on its row among the options the form offers, or on a row
    /// past them when it isn't offered.
    fn pick_parent(form: &mut CategoryFormPresenter, parent: Option<CategoryId>) {
        let row = form
            .parent
            .row_of(&parent)
            .unwrap_or(form.parent.options().len());
        send(
            form,
            events![CategoryFormEvent::Select(
                CategoryField::Parent,
                SelectEvent::Choose(row)
            )],
        );
    }

    /// The ports a form is handed, with the handle the test reads and sets them through.
    type Ports = Rc<RefCell<InMemoryCategoryBudget>>;

    fn ports(budget: InMemoryCategoryBudget) -> Ports {
        Rc::new(RefCell::new(budget))
    }

    fn confirm(form: &mut CategoryFormPresenter) -> Vec<RouterCall> {
        send(form, events![CategoryFormEvent::Confirm])
    }

    fn press(form: &mut CategoryFormPresenter, inputs: &[DialogInput]) -> Vec<RouterCall> {
        send(
            form,
            inputs
                .iter()
                .map(|i| CategoryFormEvent::Input(i.clone()))
                .collect(),
        )
    }

    fn keys(text: &str) -> Vec<DialogInput> {
        text.chars()
            .map(|c| DialogInput::Text(TextEdit::Insert(c)))
            .collect()
    }

    /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
    fn typed_in(field: CategoryField, text: &str) -> Vec<CategoryFormEvent> {
        std::iter::once(CategoryFormEvent::Focus(field))
            .chain(
                lib_viper::retyped(text)
                    .map(|edit| CategoryFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    fn name(text: &str) -> Vec<CategoryFormEvent> {
        typed_in(CategoryField::Name, text)
    }

    fn budget_text(text: &str) -> Vec<CategoryFormEvent> {
        typed_in(CategoryField::Budget, text)
    }

    fn labels(view: &SelectView<Option<CategoryId>>) -> Vec<String> {
        view.options
            .iter()
            .map(|choice| choice.label.clone())
            .collect()
    }

    #[test]
    fn add_needs_a_name_unique_among_its_siblings_then_saves_and_closes() {
        let (categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            Some(FOOD),
            clock(),
            DialogKeys::default(),
        );
        assert!(!form.view_model().frame.can_confirm);

        send(&mut form, events![name("groceries")]);
        let view = form.view_model();
        assert!(!view.frame.can_confirm);
        assert_eq!(
            view.name_error.as_deref(),
            Some("Another category under that parent already has this name.")
        );
        assert_eq!(confirm(&mut form), []);

        send(&mut form, events![name("Takeaway")]);
        let calls = confirm(&mut form);

        let added = categories
            .borrow()
            .categories()
            .into_iter()
            .find(|c| c.name == "Takeaway")
            .expect("added");
        assert_eq!(added.parent, Some(FOOD));
        assert_eq!(
            calls,
            [
                RouterCall::Notice(Notice::Changed("Add category Takeaway".into())),
                RouterCall::CloseDialog(Some(CategoriesOutcome {
                    change: CategoryChange::Saved,
                    id: added.id,
                    name: "Takeaway".into(),
                }))
            ]
        );
    }

    #[test]
    fn a_parent_sets_and_locks_the_type_and_says_so() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        let view = form.view_model();
        assert!(!view.type_locked);
        assert_eq!(
            view.notice,
            "Picking a parent will lock the type control to the parent's type."
        );
        // Electricity sits at the depth cap, so it takes no children and isn't offered.
        assert!(
            !labels(&view.parent)
                .iter()
                .any(|label| label.ends_with("Electricity"))
        );
        assert!(labels(&view.parent).contains(&"Housing \u{203a} Utilities".to_string()));

        pick_parent(&mut form, Some(SALARY));
        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Expense)],
        );
        let view = form.view_model();
        assert!(view.type_locked);
        assert_eq!(view.category_type.chosen, Some(CategoryTypes::Income));
        assert_eq!(
            view.notice,
            "Nesting under Salary inherits its type (income) \u{2014} the type control locks once a parent is picked."
        );
    }

    #[test]
    fn tab_walks_the_fields_and_the_budget_keeps_only_an_amonts_characters() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );

        press(&mut form, &[DialogInput::NextField]);
        assert_eq!(form.view_model().focused, CategoryField::Parent);
        press(
            &mut form,
            &[DialogInput::PreviousField, DialogInput::PreviousField],
        );
        assert_eq!(form.view_model().focused, CategoryField::Budget);
        send(&mut form, events![budget_text("1a2.5")]);
        assert_eq!(form.view_model().budget.field.text, "12.5");
        assert_eq!(
            send(&mut form, events![CategoryFormEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
    }

    #[test]
    fn the_monthly_budget_takes_the_shared_decimal_rule() {
        use lib_viper::text_field::TextEdit;

        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        for _ in 0..3 {
            press(&mut form, &[DialogInput::NextField]);
        }
        press(
            &mut form,
            &[DialogInput::Text(TextEdit::Paste("1.2.3".into()))],
        );
        assert_eq!(form.view_model().budget.field.text, "1.23");

        press(
            &mut form,
            &[DialogInput::Text(TextEdit::Paste("\u{663}".into()))],
        );
        assert_eq!(form.view_model().budget.field.text, "1.23");

        send(&mut form, events![budget_text("1.2.3x")]);
        assert_eq!(form.view_model().budget.field.text, "1.23");
    }

    #[test]
    fn a_paste_and_a_selection_replace_edit_name_and_budget_through_its_rule() {
        use lib_viper::text_field::TextEdit;

        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        let text = |edit| DialogInput::Text(edit);

        press(&mut form, &[text(TextEdit::Paste("Pets\n".into()))]);
        press(
            &mut form,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste(" Cats ".into())),
            ],
        );
        assert_eq!(form.view_model().name.text, "Cats");

        for _ in 0..3 {
            press(&mut form, &[DialogInput::NextField]);
        }
        press(&mut form, &[text(TextEdit::Paste("4x0.5\n".into()))]);
        assert_eq!(
            form.view_model().budget.field.text,
            "40.5",
            "the rule on a paste"
        );
        press(
            &mut form,
            &[
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Insert('9')),
            ],
        );
        assert_eq!(form.view_model().budget.field.text, "40.9");
    }

    #[test]
    fn typing_edits_name_and_budget_and_goes_nowhere_on_parent_or_type() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );

        press(&mut form, &keys("Petx"));
        press(&mut form, &[DialogInput::Text(TextEdit::Backspace)]);
        press(&mut form, &keys("s"));
        assert_eq!(form.view_model().name.text, "Pets");
        press(&mut form, &[DialogInput::NextField]);
        press(&mut form, &keys("ab"));
        press(&mut form, &[DialogInput::NextField]);
        press(&mut form, &keys("cd"));
        press(&mut form, &[DialogInput::Text(TextEdit::Backspace)]);
        press(&mut form, &[DialogInput::NextField]);
        press(&mut form, &keys("4x0.59"));
        press(&mut form, &[DialogInput::Text(TextEdit::Backspace)]);

        let view = form.view_model();
        assert_eq!(view.name.text, "Pets");
        assert_eq!(view.parent.chosen, Some(None));
        assert_eq!(view.budget.field.text, "40.5");
    }

    #[test]
    fn the_arrows_switch_an_unlocked_type_and_leave_a_locked_one() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared.clone(),
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        form.handle(
            CategoryFormEvent::Focus(CategoryField::Type),
            &mut RecordingRouter::default(),
        );

        press(&mut form, &[DialogInput::SelectNext]);
        assert_eq!(
            form.view_model().category_type.chosen,
            Some(CategoryTypes::Income)
        );
        press(&mut form, &[DialogInput::SelectPrevious]);
        assert_eq!(
            form.view_model().category_type.chosen,
            Some(CategoryTypes::Expense)
        );

        let mut child = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            Some(SALARY),
            clock(),
            DialogKeys::default(),
        );
        child.handle(
            CategoryFormEvent::Focus(CategoryField::Type),
            &mut RecordingRouter::default(),
        );
        press(&mut child, &[DialogInput::SelectNext]);
        assert_eq!(
            child.view_model().category_type.chosen,
            Some(CategoryTypes::Income)
        );
    }

    #[test]
    fn the_parent_select_opens_moves_and_picks_and_leaving_it_commits_the_highlight() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        press(&mut form, &[DialogInput::NextField]);

        assert_eq!(press(&mut form, &[DialogInput::Select]), []);
        assert_eq!(
            form.view_model().parent_list.highlight(),
            Some(0),
            "on None"
        );
        press(&mut form, &[DialogInput::SelectNext]);
        assert_eq!(
            form.view_model().parent.chosen,
            Some(None),
            "not yet picked"
        );
        press(&mut form, &[DialogInput::Select]);
        let view = form.view_model();
        assert!(!view.parent_list.is_open());
        let picked = view.parent.options[1].value;
        assert_eq!(view.parent.chosen, Some(picked));

        press(
            &mut form,
            &[
                DialogInput::Text(TextEdit::Insert(' ')),
                DialogInput::SelectNext,
                DialogInput::NextField,
            ],
        );
        let view = form.view_model();
        assert!(!view.parent_list.is_open());
        assert_eq!(view.focused, CategoryField::Type);
        assert_eq!(view.parent.chosen, Some(view.parent.options[2].value));
    }

    #[test]
    fn a_click_toggles_the_parent_list_and_back_or_a_focus_click_closes_it() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );

        send(
            &mut form,
            events![CategoryFormEvent::Select(
                CategoryField::Parent,
                SelectEvent::Toggle
            )],
        );
        assert!(form.view_model().parent_list.is_open());
        assert_eq!(form.view_model().focused, CategoryField::Parent);
        send(
            &mut form,
            events![CategoryFormEvent::Select(
                CategoryField::Parent,
                SelectEvent::Dismiss
            )],
        );
        assert!(!form.view_model().parent_list.is_open());
        send(
            &mut form,
            events![
                CategoryFormEvent::Select(CategoryField::Parent, SelectEvent::Toggle),
                CategoryFormEvent::Focus(CategoryField::Name),
            ],
        );
        assert!(!form.view_model().parent_list.is_open());
        send(
            &mut form,
            events![CategoryFormEvent::Select(
                CategoryField::Parent,
                SelectEvent::Toggle
            )],
        );
        pick_parent(&mut form, Some(FOOD));
        assert!(!form.view_model().parent_list.is_open());
        assert_eq!(form.view_model().parent.chosen, Some(Some(FOOD)));
    }

    #[test]
    fn select_confirms_off_the_select_and_submit_confirms_from_it() {
        let (categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        assert_eq!(press(&mut form, &[DialogInput::Select]), [], "no name");

        press(&mut form, &keys("Pets"));
        press(&mut form, &[DialogInput::NextField]);
        let calls = press(&mut form, &[DialogInput::Submit]);

        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(outcome))] if outcome.name == "Pets"
        ));
        assert!(
            categories
                .borrow()
                .categories()
                .iter()
                .any(|c| c.name == "Pets")
        );

        let (_, shared) = sample();
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        press(&mut form, &keys("Gifts"));
        let calls = press(&mut form, &[DialogInput::Select]);
        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(_))]
        ));
    }

    #[test]
    fn edit_offers_no_parent_in_its_subtree_or_past_the_depth_cap() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());

        let housing = CategoryFormPresenter::edit(
            shared.clone(),
            budget.clone(),
            HOUSING,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        let offered = labels(&housing.view_model().parent);
        assert!(
            !offered.contains(&"Transport".to_string()),
            "Housing is two levels tall"
        );
        assert!(!offered.iter().any(|label| label.starts_with("Housing")));

        let utilities = CategoryFormPresenter::edit(
            shared.clone(),
            budget.clone(),
            UTILITIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        assert!(labels(&utilities.view_model().parent).contains(&"Transport".to_string()));
        assert!(
            CategoryFormPresenter::edit(
                shared,
                budget.clone(),
                CategoryId::new(),
                clock(),
                DialogKeys::default()
            )
            .is_none()
        );
    }

    #[test]
    fn edit_quotes_the_subtrees_transactions_and_its_type_change_cascades_on_save() {
        let (categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().uses.insert(
            GROCERIES,
            CategoryUse {
                splits: 3,
                budgets: 0,
            },
        );
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        assert_eq!(
            form.view_model().notice,
            "This category has 3 transactions. Changing its type will affect these transactions."
        );

        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Income)],
        );
        assert_eq!(
            categories
                .borrow()
                .category(GROCERIES)
                .map(|c| c.category_type),
            Some(CategoryTypes::Expense),
            "nothing is written until the save"
        );
        confirm(&mut form);
        assert_eq!(
            categories
                .borrow()
                .category(GROCERIES)
                .map(|c| c.category_type),
            Some(CategoryTypes::Income)
        );
    }

    #[test]
    fn a_type_blocked_by_one_use_reads_in_the_singular() {
        let (_categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().blockers.insert(
            GROCERIES,
            TypeChangeBlockers {
                budgets: 0,
                bill_plans: 1,
            },
        );
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Income)],
        );

        assert_eq!(
            form.view_model().notice,
            "Food can't become Income: 1 Bill Plan uses its Categories."
        );
    }

    #[test]
    fn a_blocked_type_shows_its_notice_on_pick_and_the_save_is_refused_with_the_same_text() {
        let (categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let used = TypeChangeBlockers {
            budgets: 2,
            bill_plans: 1,
        };
        // The form reads the notice through `usage` and the save refuses through `budget`; a
        // Client lends one set of ports as both, so both hold the same blockers.
        budget.borrow_mut().blockers.insert(GROCERIES, used);
        budget.borrow_mut().blockers.insert(GROCERIES, used);
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        assert!(!form.view_model().notice.contains("can't become"));

        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Income)],
        );
        let said = "Food can't become Income: 2 Budgets and 1 Bill Plan use its Categories.";
        assert_eq!(form.view_model().notice, said);

        let calls = confirm(&mut form);
        assert!(calls.is_empty(), "the Dialog stays open");
        assert_eq!(form.view_model().refusal.as_deref(), Some(said));
        assert_eq!(
            categories.borrow().category(FOOD).map(|c| c.category_type),
            Some(CategoryTypes::Expense)
        );

        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Expense)],
        );
        assert!(!form.view_model().notice.contains("can't become"));
    }

    #[test]
    fn an_unused_subtree_shows_no_type_notice() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        send(
            &mut form,
            events![CategoryFormEvent::Type(CategoryTypes::Income)],
        );

        assert!(!form.view_model().notice.contains("can't become"));
    }

    #[test]
    fn a_childs_type_is_locked_on_edit() {
        let (_, shared) = sample();
        let mut form = CategoryFormPresenter::edit(
            shared,
            ports(InMemoryCategoryBudget::default()),
            GROCERIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        pick_parent(&mut form, None);
        assert!(form.view_model().type_locked, "it opened under Food");
    }

    #[test]
    fn the_monthly_budget_opens_with_this_months_amount_and_a_parent_shows_its_rollup() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().amounts.insert(GROCERIES, money("600"));
        budget
            .borrow_mut()
            .amounts
            .insert(CategoryId::seed(8), money("150"));

        let groceries = CategoryFormPresenter::edit(
            shared.clone(),
            budget.clone(),
            GROCERIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        let view = groceries.view_model();
        assert_eq!(view.budget.field.text, "600");
        assert_eq!(view.budget.read_only, None);

        let food = CategoryFormPresenter::edit(
            shared.clone(),
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        assert_eq!(
            food.view_model().budget.read_only.as_deref(),
            Some("750 \u{b7} rollup of children's budgets")
        );
        let transport = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            TRANSPORT,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        assert_eq!(transport.view_model().budget.read_only, None);
    }

    #[test]
    fn an_archived_budget_is_read_only_and_a_save_leaves_it() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget {
            archived: Some("Personal spending".into()),
            ..Default::default()
        });
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        assert_eq!(
            form.view_model().budget.read_only.as_deref(),
            Some("\u{2014} \u{b7} Personal spending is archived, so its amounts are read-only")
        );

        send(&mut form, events![name("Pets"), budget_text("40")]);
        assert_eq!(form.view_model().budget.field.text, "");
        let calls = confirm(&mut form);
        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(_))]
        ));
    }

    #[test]
    fn a_budget_on_an_income_category_is_refused_and_writes_nothing() {
        let (categories, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let before = categories.borrow().clone();
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );

        send(
            &mut form,
            events![
                name("Bonus"),
                CategoryFormEvent::Type(CategoryTypes::Income),
                budget_text("40"),
            ],
        );
        assert_eq!(confirm(&mut form), []);

        assert_eq!(
            form.view_model().refusal.as_deref(),
            Some("Only an expense category with no subcategories can have a monthly budget.")
        );
        assert_eq!(*categories.borrow(), before);
        assert_eq!(
            budget
                .borrow()
                .check_monthly_budget(&[], SALARY, Some(&money("1")), clock().today()),
            Err(Error::NotAnExpenseLeaf)
        );
    }

    #[test]
    fn a_blank_budget_on_edit_stops_the_amount() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().amounts.insert(GROCERIES, money("600"));
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            GROCERIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        send(&mut form, events![budget_text("")]);
        confirm(&mut form);

        assert!(budget.borrow_mut().amounts.is_empty());
    }

    #[test]
    fn a_budgeted_parent_chosen_warns_its_budget_stops() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget {
            other_budgets: 1,
            ..Default::default()
        });
        budget.borrow_mut().amounts.insert(TRANSPORT, money("600"));
        budget.borrow_mut().amounts.insert(FOOD, money("1"));
        let mut form = CategoryFormPresenter::add(
            shared.clone(),
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        assert_eq!(
            form.view_model().notice,
            "Picking a parent will lock the type control to the parent's type."
        );

        pick_parent(&mut form, Some(TRANSPORT));
        let notice = form.view_model().notice;
        assert!(
            notice.starts_with("Transport' budget stops from Nov in 2 budgets"),
            "{notice}"
        );

        // Food already has children, so it is a parent that only rolls up.
        pick_parent(&mut form, Some(FOOD));
        assert!(!form.view_model().notice.contains("stops from"));

        pick_parent(&mut form, Some(UTILITIES));
        assert!(
            !form.view_model().notice.contains("stops from"),
            "unbudgeted"
        );
    }

    #[test]
    fn the_stop_notice_shows_on_edit_when_moving_under_a_budgeted_leaf() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().amounts.insert(TRANSPORT, money("600"));
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            GROCERIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        pick_parent(&mut form, Some(TRANSPORT));

        assert!(
            form.view_model()
                .notice
                .contains("stops from Nov in 1 budget")
        );
    }

    fn held(splits: usize, bill_plans: usize, payee_defaults: usize) -> Holdings {
        Holdings {
            splits,
            bill_plans,
            payee_defaults,
        }
    }

    #[test]
    fn the_handover_notice_names_what_a_leaf_parent_holds_and_the_child() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().held.insert(TRANSPORT, held(42, 1, 0));
        let mut form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            Some(TRANSPORT),
            clock(),
            DialogKeys::default(),
        );
        send(&mut form, events![name("Fuel")]);

        assert_eq!(
            form.view_model().notice,
            "Transport' 42 Splits and 1 Bill Plan move to Fuel."
        );
    }

    #[test]
    fn the_handover_notice_lists_all_three_and_shows_beside_the_stop_notice() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().held.insert(TRANSPORT, held(2, 3, 1));
        budget.borrow_mut().amounts.insert(TRANSPORT, money("600"));
        let form = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            Some(TRANSPORT),
            clock(),
            DialogKeys::default(),
        );

        let notice = form.view_model().notice;

        assert!(notice.contains("stops from Nov in 1 budget"), "{notice}");
        assert!(
            notice.contains("2 Splits, 3 Bill Plans and 1 Payee default move to this category."),
            "{notice}"
        );
    }

    #[test]
    fn no_handover_notice_for_an_empty_leaf_a_parent_with_children_or_a_top_level_add() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().held.insert(FOOD, held(9, 0, 0));
        let empty = CategoryFormPresenter::add(
            shared.clone(),
            budget.clone(),
            Some(TRANSPORT),
            clock(),
            DialogKeys::default(),
        );
        let parent = CategoryFormPresenter::add(
            shared.clone(),
            budget.clone(),
            Some(FOOD),
            clock(),
            DialogKeys::default(),
        );
        let top = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );

        for form in [empty, parent, top] {
            assert!(!form.view_model().notice.contains("move to"));
        }
    }

    #[test]
    fn the_handover_notice_shows_on_edit_when_moving_under_a_leaf_holding_rows() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().held.insert(TRANSPORT, held(0, 0, 2));
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            GROCERIES,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        pick_parent(&mut form, Some(TRANSPORT));

        assert_eq!(
            form.view_model().notice,
            "Transport' 2 Payee defaults move to Groceries."
        );
    }

    /// The sample tree with an Expense Uncategorised added, and its id.
    fn sample_with_uncategorised() -> (CategoryId, SharedCategories) {
        let (categories, shared) = sample();
        let id = crate::get_or_create_uncategorised(
            &mut categories.borrow_mut().categories,
            CategoryTypes::Expense,
        );
        (id, shared)
    }

    #[test]
    fn add_never_offers_uncategorised_as_a_parent() {
        let (uncategorised, shared) = sample_with_uncategorised();
        let budget = ports(InMemoryCategoryBudget::default());

        let form = CategoryFormPresenter::add(
            shared.clone(),
            budget.clone(),
            None,
            clock(),
            DialogKeys::default(),
        );
        assert!(
            !labels(&form.view_model().parent).contains(&"Uncategorised".to_string()),
            "not in Parent"
        );

        let asked_under_it = CategoryFormPresenter::add(
            shared,
            budget.clone(),
            Some(uncategorised),
            clock(),
            DialogKeys::default(),
        );
        assert_eq!(asked_under_it.view_model().parent.chosen, Some(None));
    }

    #[test]
    fn edit_never_offers_uncategorised_as_a_parent() {
        let (_, shared) = sample_with_uncategorised();
        let budget = ports(InMemoryCategoryBudget::default());

        let form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            TRANSPORT,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");

        assert!(!labels(&form.view_model().parent).contains(&"Uncategorised".to_string()));
    }

    #[test]
    fn its_text_field_follows_the_focus_and_skips_a_read_only_name_or_budget() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::add(
            shared.clone(),
            budget,
            None,
            clock(),
            DialogKeys::default(),
        );
        let label = |form: &CategoryFormPresenter| form.text_field().map(|field| field.label);
        send(&mut form, events![name("Pets")]);
        assert_eq!(label(&form).as_deref(), Some("Name"));
        assert_eq!(
            form.text_field().map(|field| field.text).as_deref(),
            Some("Pets")
        );
        send(
            &mut form,
            events![CategoryFormEvent::Focus(CategoryField::Parent)],
        );
        assert_eq!(label(&form), None, "the parent is a select");
        send(
            &mut form,
            events![CategoryFormEvent::Focus(CategoryField::Budget)],
        );
        let field = form.text_field().expect("the budget is focused");
        assert_eq!(field.label, "Monthly budget");
        assert!(field.focused);

        let archived = ports(InMemoryCategoryBudget {
            archived: Some("Personal spending".into()),
            ..Default::default()
        });
        let mut locked =
            CategoryFormPresenter::add(shared, archived, None, clock(), DialogKeys::default());
        send(
            &mut locked,
            events![CategoryFormEvent::Focus(CategoryField::Budget)],
        );
        assert_eq!(label(&locked), None, "an archived budget is read-only");

        let (uncategorised, shared) = sample_with_uncategorised();
        let fixed = CategoryFormPresenter::edit(
            shared,
            ports(InMemoryCategoryBudget::default()),
            uncategorised,
            clock(),
            DialogKeys::default(),
        )
        .expect("added");
        assert_eq!(label(&fixed), None, "Uncategorised's name is fixed");
    }

    #[test]
    fn uncategorised_opens_with_name_parent_and_type_read_only_and_the_budget_settable() {
        let (uncategorised, shared) = sample_with_uncategorised();
        let budget = ports(InMemoryCategoryBudget::default());
        let mut form = CategoryFormPresenter::edit(
            shared.clone(),
            budget.clone(),
            uncategorised,
            clock(),
            DialogKeys::default(),
        )
        .expect("added");

        let view = form.view_model();
        assert!(view.name_read_only && view.parent_read_only && view.type_locked);
        assert_eq!(
            view.notice,
            "Uncategorised is fixed \u{2014} only its monthly budget can change."
        );
        assert!(view.budget.read_only.is_none(), "the budget is settable");

        // Nothing the user does changes the fixed fields.
        send(&mut form, events![name("Misc")]);
        pick_parent(&mut form, Some(FOOD));
        send(
            &mut form,
            events![
                CategoryFormEvent::Type(CategoryTypes::Income),
                CategoryFormEvent::Select(CategoryField::Parent, SelectEvent::Toggle),
            ],
        );
        press(&mut form, &[DialogInput::SelectNext]);
        let view = form.view_model();
        assert_eq!(view.name.text, "Uncategorised");
        assert_eq!(view.parent.chosen, Some(None));
        assert_eq!(view.category_type.chosen, Some(CategoryTypes::Expense));
        assert!(!view.parent_list.is_open());

        // The Monthly budget saves, and the Category stays as it was.
        send(&mut form, events![budget_text("25")]);
        let calls = confirm(&mut form);
        assert_eq!(calls.len(), 2, "changed, then closed: {calls:?}");
        assert_eq!(
            budget.borrow_mut().amounts.get(&uncategorised),
            Some(&money("25"))
        );
        assert_eq!(
            shared.borrow().category(uncategorised).map(|c| c.name),
            Some("Uncategorised".into())
        );
    }

    #[test]
    fn a_save_that_moves_a_parent_under_a_leaf_with_rows_says_so_and_stays_open() {
        let (_, shared) = sample();
        let budget = ports(InMemoryCategoryBudget::default());
        budget.borrow_mut().held.insert(TRANSPORT, held(2, 1, 0));
        let mut form = CategoryFormPresenter::edit(
            shared,
            budget.clone(),
            FOOD,
            clock(),
            DialogKeys::default(),
        )
        .expect("seeded");
        pick_parent(&mut form, Some(TRANSPORT));

        let calls = confirm(&mut form);

        assert_eq!(calls, []);
        assert_eq!(
            form.view_model().refusal.as_deref(),
            Some("Transport has Splits and Bill Plans; add a Category under it first.")
        );
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        use lib_viper::dialog::dialog_keymap;
        use lib_viper::keymap::KeyBindingConfig;
        let keys = DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()));
        let (_, shared) = sample();
        let form = CategoryFormPresenter::add(
            shared,
            ports(InMemoryCategoryBudget::default()),
            None,
            clock(),
            keys,
        );

        let legend: Vec<String> = form
            .view_model()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["esc cancel", "enter confirm", "tab next field"]);
    }

    #[test]
    fn uncategorised_fixed_has_its_own_refusal_text() {
        sample();
        assert_eq!(
            save_refusal_text(&Error::UncategorisedFixed),
            "Uncategorised is fixed: it can't be renamed, moved, retyped or given subcategories."
        );
    }
    /// The fake budget, noting the day each Monthly budget write was made as of.
    #[derive(Default)]
    struct Dated {
        inner: InMemoryCategoryBudget,
        written_on: Vec<Date>,
    }

    impl CategoryUsage for Dated {
        fn category_usage(&self, id: CategoryId) -> CategoryUse {
            self.inner.category_usage(id)
        }

        fn type_change_blockers(&self, subtree: &[CategoryId], today: Date) -> TypeChangeBlockers {
            self.inner.type_change_blockers(subtree, today)
        }
    }

    impl CategoryHandover for Dated {
        fn holdings(&self, category: CategoryId) -> Holdings {
            self.inner.holdings(category)
        }

        fn hand_over(&mut self, from: CategoryId, to: CategoryId) {
            self.inner.hand_over(from, to);
        }
    }

    impl CategoryBudget for Dated {
        fn monthly_budget(
            &self,
            categories: &[Category],
            category: Option<CategoryId>,
            today: Date,
        ) -> crate::MonthlyBudget {
            self.inner.monthly_budget(categories, category, today)
        }

        fn check_monthly_budget(
            &self,
            categories: &[Category],
            category: CategoryId,
            amount: Option<&Money>,
            today: Date,
        ) -> crate::Result<()> {
            self.inner
                .check_monthly_budget(categories, category, amount, today)
        }

        fn set_monthly_budget(
            &mut self,
            category: CategoryId,
            amount: Option<Money>,
            today: Date,
        ) -> crate::Result<()> {
            self.written_on.push(today);
            self.inner.set_monthly_budget(category, amount, today)
        }

        fn parent_stop(&self, category: CategoryId, today: Date) -> Option<ParentStop> {
            self.inner.parent_stop(category, today)
        }

        fn stop_new_parent(&mut self, parent: CategoryId, today: Date) {
            self.inner.stop_new_parent(parent, today);
        }
    }

    #[test]
    fn a_confirm_after_a_month_turn_saves_as_of_the_new_day() {
        let (_, shared) = sample();
        let dated = Rc::new(RefCell::new(Dated::default()));
        let (clock, day) = Clock::settable(Date::ymd(2026, 11, 30));
        let mut form = CategoryFormPresenter::edit(
            shared,
            dated.clone(),
            GROCERIES,
            clock,
            DialogKeys::default(),
        )
        .expect("seeded");
        send(&mut form, typed_in(CategoryField::Budget, "700"));

        day.set(Date::ymd(2026, 12, 1));
        confirm(&mut form);

        assert_eq!(dated.borrow().written_on, [Date::ymd(2026, 12, 1)]);
    }
}
