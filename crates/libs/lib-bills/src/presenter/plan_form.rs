//! The Add and Edit bill plan Dialog (8c): one form, Edit pre-filled from the Plan.
//!
//! - The fields, in `Tab` order: Name, Category (expense leaves only), Unit (a select on Add, locked
//!   on Edit), Account (only those in the chosen Unit that take Transactions), Payee (optional),
//!   Planned amount, Fixed/Estimated, Recurrence, First Due, Ends On (hidden for a One-shot),
//!   Attention lead, and Active (Edit only).
//! - Changing the Unit keeps the Account when it is in the new Unit, and otherwise moves it to that
//!   Unit's first Account, so the draft never pairs an Account with another Unit.
//! - The amount takes a decimal and the lead whole days; First Due and Ends On take typed dates.
//!   Each field's problem shows under it, and Save waits until there are none. A refusal from the
//!   Interactor shows under the fields until the form changes.
//!
//! It takes the Dialog keymap's commands and typed keys as [`DialogInput`]s and decides what each
//! means on the focused field. On a select, `select` and `Space` open its list or pick from it and
//! `↑`/`↓` step it or move its highlight; on Fixed/Estimated, `Space`, `←` and `→` flip it; on
//! Active `Space` flips it; on a text field typing types. `select` anywhere else confirms a valid
//! form, and `submit` confirms from any field. Leaving a select commits its list's highlight.
//!
//! The choices are read when the Dialog opens, as it is modal and nothing changes them under it.

use chrono::NaiveDate;
use lib_core::{AccountId, BillPlanId, CategoryId, Clock, DateStyle, Money, PayeeId, UnitId};
use lib_locale::format::{
    DateInputError, format_date_input, optional_date_message, parse_optional_date,
    parse_positive_amount,
};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{OpenList, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextEdit, TextField, decimal_amount, digit};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView};

use super::{cycle, recurrence_label};
use crate::interactor::{AddBillPlan, EditBillPlan};
use crate::protocols::{BillsOutcome, SharedPorts};
use crate::{AmountKind, BillPlanDraft, Error, Recurrence, msg};

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlanField {
    #[default]
    Name,
    Category,
    Unit,
    Account,
    Payee,
    Amount,
    AmountKind,
    Recurrence,
    FirstDue,
    EndsOn,
    AttentionLead,
    Active,
}

/// What the lead's text reads as: form-only state, so neither a value type nor a crate failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lead {
    Blank,
    Days(u32),
    Invalid,
}

impl PlanField {
    const ORDER: [Self; 12] = [
        Self::Name,
        Self::Category,
        Self::Unit,
        Self::Account,
        Self::Payee,
        Self::Amount,
        Self::AmountKind,
        Self::Recurrence,
        Self::FirstDue,
        Self::EndsOn,
        Self::AttentionLead,
        Self::Active,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanFormEvent {
    /// A Dialog keymap command or a typed key, meaning what the focused field makes it.
    Input(DialogInput),
    Category(CategoryId),
    /// Ignored on Edit, where the Unit is locked.
    Unit(UnitId),
    Account(AccountId),
    Payee(Option<PayeeId>),
    Recurrence(Recurrence),
    /// A click on a Fixed/Estimated segment, which focuses it.
    AmountKind(AmountKind),
    /// A click on Active, which focuses it.
    ToggleActive,
    /// A click on a select (Category, Unit, Account, Payee or Recurrence): on its field, which
    /// focuses it and opens or closes its list, on a row of its open list, or outside that list.
    /// A field that is no select, or the Unit while Edit locks it, ignores it.
    Select(PlanField, SelectEvent),
    /// A click on a field, which commits an open list's highlight. A hidden field can't take
    /// focus.
    Focus(PlanField),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    pub category: SelectView<CategoryId>,
    pub unit: SelectView<UnitId>,
    /// The Unit's code, upper-cased, while Edit locks it.
    pub unit_locked: Option<String>,
    pub account: SelectView<AccountId>,
    /// Shown in place of the Account select while no Account takes the Unit.
    pub no_accounts: Option<String>,
    pub payee: SelectView<Option<PayeeId>>,
    pub amount: TextFieldView,
    pub amount_error: Option<String>,
    pub amount_kind: SelectView<AmountKind>,
    pub recurrence: SelectView<Recurrence>,
    pub first_due: TextFieldView,
    pub first_due_error: Option<String>,
    /// Hidden for a One-shot.
    pub ends_on: Option<TextFieldView>,
    pub ends_on_error: Option<String>,
    pub lead: TextFieldView,
    /// What the lead is for, beside its label.
    pub lead_explainer: String,
    pub lead_error: Option<String>,
    /// The Active checkbox, Edit only.
    pub active: Option<ActiveView>,
    /// The fields on screen, in `Tab` order.
    pub fields: Vec<PlanField>,
    /// The focused select's list: open, and its highlight.
    pub list: SelectList,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveView {
    pub label: String,
    pub checked: bool,
    pub focused: bool,
}

/// What the selects choose from, read when the Dialog opens.
struct Choices {
    categories: Vec<Choice<CategoryId>>,
    units: Vec<Choice<UnitId>>,
    /// Every Account taking Transactions, with its Unit.
    accounts: Vec<(UnitId, Choice<AccountId>)>,
    payees: Vec<Choice<Option<PayeeId>>>,
}

pub struct PlanFormPresenter {
    ports: SharedPorts,
    /// The Dialog keymap's chords, which the legend shows.
    keys: DialogKeys,
    /// The Plan an Edit saves, and its stored name, which the title keeps while Name is retyped.
    editing: Option<(BillPlanId, String)>,
    /// What the dates are judged on: `today`, and the day a save supersedes from.
    clock: Clock,
    date_style: Option<DateStyle>,
    choices: Choices,
    name: TextField,
    category: Select<CategoryId>,
    /// Locked on Edit: its list never opens.
    unit: Select<UnitId>,
    /// Offers only the Accounts in the chosen Unit.
    account: Select<AccountId>,
    payee: Select<Option<PayeeId>>,
    amount: TextField,
    amount_kind: AmountKind,
    recurrence: Select<Recurrence>,
    first_due: TextField,
    ends_on: TextField,
    lead: TextField,
    is_active: bool,
    focused: PlanField,
    refusal: Option<String>,
}

impl PlanFormPresenter {
    /// A fresh Add form: the first Unit and its first Account, Monthly, Fixed, First Due today
    /// (the word `today`), everything else empty. Dates are judged on the day `clock` reads and
    /// typed in `date_style`; `keys` are the Dialog keymap's chords, which its hints show.
    pub fn add(
        ports: SharedPorts,
        clock: Clock,
        date_style: Option<DateStyle>,
        keys: DialogKeys,
    ) -> Self {
        let choices = Self::choices(&ports, None);
        let unit = choices.units.first().map(|choice| choice.value);
        let mut form = Self {
            ports,
            keys,
            editing: None,
            clock,
            date_style,
            category: Select::new(
                choices.categories.clone(),
                choices.categories.first().map(|choice| choice.value),
            ),
            unit: Select::new(choices.units.clone(), unit),
            account: Select::new(Vec::new(), None),
            payee: Select::new(choices.payees.clone(), Some(None)),
            choices,
            name: TextField::single_line(""),
            amount: TextField::single_line("").accepting(decimal_amount),
            amount_kind: AmountKind::Fixed,
            recurrence: Select::new(recurrence_choices(), Some(Recurrence::Monthly)),
            first_due: TextField::single_line(lib_locale::msg::date_word_today()),
            ends_on: TextField::single_line(""),
            lead: lead_field(""),
            is_active: true,
            focused: PlanField::Name,
            refusal: None,
        };
        form.keep_account_in_unit();
        form
    }

    /// The Edit form pre-filled from Plan `id`, or `None` when it is gone. The Plan's Payee stays
    /// listed even if it has since been deactivated, so opening Edit never drops it.
    pub fn edit(
        ports: SharedPorts,
        id: BillPlanId,
        clock: Clock,
        date_style: Option<DateStyle>,
        keys: DialogKeys,
    ) -> Option<Self> {
        let plan = ports.borrow().bills().bill_plan(id)?;
        let choices = Self::choices(&ports, plan.payee_id);
        Some(Self {
            ports,
            keys,
            editing: Some((id, plan.name.clone())),
            clock,
            date_style,
            category: Select::new(
                choices.categories.clone(),
                choices
                    .categories
                    .iter()
                    .any(|c| c.value == plan.category_id)
                    .then_some(plan.category_id),
            ),
            unit: Select::new(choices.units.clone(), Some(plan.unit)),
            account: Select::new(
                choices
                    .accounts
                    .iter()
                    .filter(|(unit, _)| *unit == plan.unit)
                    .map(|(_, choice)| choice.clone())
                    .collect(),
                choices
                    .accounts
                    .iter()
                    .any(|(unit, c)| *unit == plan.unit && c.value == plan.account_id)
                    .then_some(plan.account_id),
            ),
            payee: Select::new(choices.payees.clone(), Some(plan.payee_id)),
            choices,
            name: TextField::single_line(plan.name),
            amount: TextField::single_line(plan.planned_amount.0.to_string())
                .accepting(decimal_amount),
            amount_kind: plan.amount_kind,
            recurrence: Select::new(recurrence_choices(), Some(plan.recurrence)),
            first_due: TextField::single_line(format_date_input(plan.first_due, date_style)),
            ends_on: TextField::single_line(
                plan.ends_on
                    .map(|date| format_date_input(date, date_style))
                    .unwrap_or_default(),
            ),
            lead: lead_field(
                plan.attention_lead
                    .map(|days| days.to_string())
                    .unwrap_or_default(),
            ),
            is_active: plan.is_active,
            focused: PlanField::Name,
            refusal: None,
        })
    }

    fn choices(ports: &SharedPorts, keep_payee: Option<PayeeId>) -> Choices {
        let ports = ports.borrow();
        let all_categories = ports.categories().bill_categories();
        let mut categories: Vec<Choice<CategoryId>> = all_categories
            .iter()
            .filter(|c| c.is_expense() && c.is_leaf)
            .map(|c| Choice {
                value: c.id,
                label: c.name.clone(),
            })
            .collect();
        categories.sort_by(|a, b| a.label.cmp(&b.label));
        let units = ports.units();
        let code = |id: UnitId| units.bill_unit_code(id).unwrap_or_default();
        let accounts: Vec<(UnitId, Choice<AccountId>)> = ports
            .accounts()
            .bill_accounts()
            .into_iter()
            .filter(|a| a.takes_transactions)
            .map(|a| {
                (
                    a.unit,
                    Choice {
                        value: a.id,
                        label: a.name,
                    },
                )
            })
            .collect();
        let mut unit_pairs: Vec<(String, UnitId)> = accounts
            .iter()
            .map(|(unit, _)| (code(*unit), *unit))
            .collect();
        unit_pairs.sort();
        unit_pairs.dedup();
        let mut payees: Vec<_> = ports
            .payees()
            .bill_payees()
            .into_iter()
            .filter(|p| p.is_active || Some(p.id) == keep_payee)
            .collect();
        payees.sort_by(|a, b| a.name.cmp(&b.name));
        Choices {
            categories,
            units: unit_pairs
                .into_iter()
                .map(|(label, value)| Choice { value, label })
                .collect(),
            accounts,
            payees: std::iter::once(Choice {
                value: None,
                label: msg::bills_plan_payee_none(),
            })
            .chain(payees.into_iter().map(|p| Choice {
                value: Some(p.id),
                label: p.name,
            }))
            .collect(),
        }
    }

    /// What `input` means on the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<BillsOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField, _) => self.move_focus(false),
            (DialogInput::PreviousField, _) => self.move_focus(true),
            (DialogInput::Submit, _) => self.confirm(router),
            (_, field) if self.is_select(field) => {
                if let Some(outcome) = self.select_mut(field).map(|select| select.input(input)) {
                    self.changed(field, outcome);
                }
            }
            (
                DialogInput::Left | DialogInput::Right | DialogInput::Text(TextEdit::Insert(' ')),
                PlanField::AmountKind,
            ) => {
                self.amount_kind = match self.amount_kind {
                    AmountKind::Fixed => AmountKind::Estimated,
                    AmountKind::Estimated => AmountKind::Fixed,
                };
            }
            (DialogInput::Text(TextEdit::Insert(' ')), PlanField::Active) => self.toggle_active(),
            (DialogInput::Select, _) => self.confirm(router),
            (input, field) => {
                if let DialogInput::Text(edit) = input
                    && let Some(text) = self.text_mut(field)
                {
                    text.edit(edit);
                }
            }
        }
    }

    /// Moves focus to the next (or, `backward`, previous) field shown, wrapping. Leaving a select
    /// commits an open list's highlight, as a click elsewhere would.
    fn move_focus(&mut self, backward: bool) {
        self.leave_focused();
        self.focused = cycle(&PlanField::ORDER, self.focused, backward, |field| {
            self.shows(field)
        });
    }

    /// Focuses `field` if it is shown, committing an open list on the select losing focus.
    fn focus(&mut self, field: PlanField) {
        if !self.shows(field) || field == self.focused {
            return;
        }
        self.leave_focused();
        self.focused = field;
    }

    fn leave_focused(&mut self) {
        let field = self.focused;
        if let Some(outcome) = self.select_mut(field).map(SelectInput::leave) {
            self.changed(field, outcome);
        }
    }

    /// Whether `field` is a select that takes list input: the Unit's is locked on Edit.
    fn is_select(&self, field: PlanField) -> bool {
        match field {
            PlanField::Category | PlanField::Account | PlanField::Payee | PlanField::Recurrence => {
                true
            }
            PlanField::Unit => self.editing.is_none(),
            _ => false,
        }
    }

    /// The text `field` types into, `None` for a select or a toggle.
    fn text_mut(&mut self, field: PlanField) -> Option<&mut TextField> {
        match field {
            PlanField::Name => Some(&mut self.name),
            PlanField::Amount => Some(&mut self.amount),
            PlanField::FirstDue => Some(&mut self.first_due),
            PlanField::EndsOn if self.shows(PlanField::EndsOn) => Some(&mut self.ends_on),
            PlanField::AttentionLead => Some(&mut self.lead),
            _ => None,
        }
    }

    /// The select `field` is, as `Input` and `Select` reach it: `None` for a text field, a toggle
    /// or the Unit while Edit locks it.
    fn select_mut(&mut self, field: PlanField) -> Option<SelectInput<'_>> {
        if !self.is_select(field) {
            return None;
        }
        match field {
            PlanField::Category => Some(SelectInput::Category(&mut self.category)),
            PlanField::Unit => Some(SelectInput::Unit(&mut self.unit)),
            PlanField::Account => Some(SelectInput::Account(&mut self.account)),
            PlanField::Payee => Some(SelectInput::Payee(&mut self.payee)),
            PlanField::Recurrence => Some(SelectInput::Recurrence(&mut self.recurrence)),
            _ => None,
        }
    }

    /// The focused select's list, drawn beside its field; closed on anything else.
    fn focused_list(&self) -> SelectList {
        match self.focused {
            PlanField::Category => self.category.list(),
            PlanField::Unit => self.unit.list(),
            PlanField::Account => self.account.list(),
            PlanField::Payee => self.payee.list(),
            PlanField::Recurrence => self.recurrence.list(),
            _ => SelectList::default(),
        }
    }

    /// A click on `field`'s select. One on its field moves focus there first, committing the
    /// select losing it.
    fn select_event(&mut self, field: PlanField, event: SelectEvent) {
        if !self.is_select(field) {
            return;
        }
        if event == SelectEvent::Toggle {
            self.focus(field);
        }
        if let Some(outcome) = self.select_mut(field).map(|select| select.event(event)) {
            self.changed(field, outcome);
        }
    }

    /// The side effects of `field`'s select changing: a new Unit moves the Account into it, and a
    /// Recurrence that can't end hides Ends On.
    fn changed(&mut self, field: PlanField, outcome: SelectOutcome) {
        if outcome != SelectOutcome::Changed {
            return;
        }
        match field {
            PlanField::Unit => self.keep_account_in_unit(),
            PlanField::Recurrence if !self.shows(self.focused) => {
                self.focused = PlanField::Recurrence;
            }
            _ => {}
        }
    }

    fn recurrence(&self) -> Recurrence {
        self.recurrence
            .chosen()
            .copied()
            .unwrap_or(Recurrence::Monthly)
    }

    /// Flips Active, which Edit alone has, and focuses it.
    fn toggle_active(&mut self) {
        if self.editing.is_some() {
            self.focus(PlanField::Active);
            self.is_active = !self.is_active;
        }
    }

    fn accounts_in_unit(&self) -> impl Iterator<Item = &Choice<AccountId>> {
        let unit = self.unit.chosen().copied();
        self.choices
            .accounts
            .iter()
            .filter(move |(account_unit, _)| Some(*account_unit) == unit)
            .map(|(_, choice)| choice)
    }

    /// Offers the Accounts in the Unit now chosen, keeping the Account when it is one of them and
    /// otherwise choosing that Unit's first.
    fn keep_account_in_unit(&mut self) {
        let options: Vec<Choice<AccountId>> = self.accounts_in_unit().cloned().collect();
        let first = options.first().map(|choice| choice.value);
        self.account.set_options(options);
        if self.account.chosen().is_none()
            && let Some(first) = first
        {
            self.account.choose_value(&first);
        }
    }

    /// Whether `field` is on the form: Ends On only when recurring, Active only on Edit.
    fn shows(&self, field: PlanField) -> bool {
        match field {
            PlanField::EndsOn => self.recurrence() != Recurrence::OneShot,
            PlanField::Active => self.editing.is_some(),
            _ => true,
        }
    }

    fn parse(&self, text: &str) -> Result<Option<NaiveDate>, DateInputError> {
        parse_optional_date(text, self.clock.today(), self.date_style)
    }

    /// The Message for a date that doesn't parse.
    fn date_message(&self, error: &DateInputError) -> String {
        optional_date_message(error, self.clock.today(), self.date_style)
    }

    fn amount_money(&self) -> Option<Money> {
        parse_positive_amount(self.amount.text())
    }

    fn lead_days(&self) -> Lead {
        match self.lead.text().trim() {
            "" => Lead::Blank,
            text => text.parse().map_or(Lead::Invalid, Lead::Days),
        }
    }

    /// Each field's problem: the amount's, First Due's, Ends On's and the lead's. An empty amount
    /// only waits, unreported.
    fn errors(&self) -> FieldErrors {
        let first_due = self.parse(self.first_due.text());
        let ends_on = if self.shows(PlanField::EndsOn) {
            self.parse(self.ends_on.text())
        } else {
            Ok(None)
        };
        let ends_before_first_due = matches!(
            (&first_due, &ends_on),
            (Ok(Some(first)), Ok(Some(ends))) if ends < first
        );
        FieldErrors {
            amount: (!self.amount.text().trim().is_empty() && self.amount_money().is_none())
                .then(msg::bills_plan_error_amount),
            first_due: first_due.err().map(|e| self.date_message(&e)),
            ends_on: ends_on.err().map(|e| self.date_message(&e)).or_else(|| {
                ends_before_first_due.then(msg::bills_plan_error_ends_before_first_due)
            }),
            lead: (self.lead_days() == Lead::Invalid).then(msg::bills_plan_error_lead),
        }
    }

    /// What Save submits, or `None` while a field is empty or has a problem. An empty First Due
    /// counts as missing.
    fn draft(&self) -> Option<BillPlanDraft> {
        if self.name.text().trim().is_empty() || !self.errors().is_empty() {
            return None;
        }
        Some(BillPlanDraft {
            name: self.name.text().to_string(),
            category_id: *self.category.chosen()?,
            unit: *self.unit.chosen()?,
            account_id: *self.account.chosen()?,
            payee_id: self.payee.chosen().copied().flatten(),
            planned_amount: self.amount_money()?,
            amount_kind: self.amount_kind,
            recurrence: self.recurrence(),
            first_due: self.parse(self.first_due.text()).ok()??,
            ends_on: if self.shows(PlanField::EndsOn) {
                self.parse(self.ends_on.text()).ok()?
            } else {
                None
            },
            attention_lead: match self.lead_days() {
                Lead::Blank => None,
                Lead::Days(days) => Some(days),
                Lead::Invalid => return None,
            },
        })
    }

    fn confirm(&mut self, router: &mut dyn DialogRouter<BillsOutcome>) {
        let Some(draft) = self.draft() else {
            return;
        };
        let saved = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            match self.editing {
                None => AddBillPlan {
                    draft,
                    today: self.clock.today(),
                }
                .run(ports.bills, ports.accounts, ports.categories),
                Some((id, _)) => EditBillPlan {
                    id,
                    draft,
                    is_active: self.is_active,
                    today: self.clock.today(),
                }
                .run(ports.bills, ports.accounts, ports.categories)
                .map(|()| id),
            }
        };
        match saved {
            Ok(id) => router.close(Some(BillsOutcome::PlanSaved(id))),
            Err(refusal) => self.refusal = Some(refusal_text(&refusal)),
        }
    }
}

/// The Recurrences the select offers, in the order `Recurrence::ALL` lists them.
fn recurrence_choices() -> Vec<Choice<Recurrence>> {
    Recurrence::ALL
        .into_iter()
        .map(|value| Choice {
            value,
            label: recurrence_label(value),
        })
        .collect()
}

/// One of the form's selects, by its value type, so `Input` and `Select` reach whichever is
/// focused through one match.
enum SelectInput<'a> {
    Category(&'a mut Select<CategoryId>),
    Unit(&'a mut Select<UnitId>),
    Account(&'a mut Select<AccountId>),
    Payee(&'a mut Select<Option<PayeeId>>),
    Recurrence(&'a mut Select<Recurrence>),
}

impl SelectInput<'_> {
    fn input(self, input: DialogInput) -> SelectOutcome {
        match self {
            Self::Category(select) => select.input(input),
            Self::Unit(select) => select.input(input),
            Self::Account(select) => select.input(input),
            Self::Payee(select) => select.input(input),
            Self::Recurrence(select) => select.input(input),
        }
    }

    fn event(self, event: SelectEvent) -> SelectOutcome {
        match self {
            Self::Category(select) => select.event(event),
            Self::Unit(select) => select.event(event),
            Self::Account(select) => select.event(event),
            Self::Payee(select) => select.event(event),
            Self::Recurrence(select) => select.event(event),
        }
    }

    fn leave(self) -> SelectOutcome {
        match self {
            Self::Category(select) => select.leave(),
            Self::Unit(select) => select.leave(),
            Self::Account(select) => select.leave(),
            Self::Payee(select) => select.leave(),
            Self::Recurrence(select) => select.leave(),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct FieldErrors {
    amount: Option<String>,
    first_due: Option<String>,
    ends_on: Option<String>,
    lead: Option<String>,
}

impl FieldErrors {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The attention lead's box holding `text`, which takes digits only, typed or pasted.
fn lead_field(text: impl Into<String>) -> TextField {
    TextField::single_line(text).accepting(digit)
}

/// A refused Save. The form's own checks catch most of these first; what's left is a choice the
/// selects couldn't fill (no expense Category, no Account in the Unit) or a Plan gone under it.
fn refusal_text(refusal: &Error) -> String {
    match refusal {
        Error::NameRequired => msg::bills_plan_error_name(),
        Error::CategoryNotExpenseLeaf => msg::bills_plan_error_category(),
        Error::AccountRequired | Error::UnitMismatch => msg::bills_plan_error_account(),
        Error::AmountNotPositive => msg::bills_plan_error_amount(),
        Error::EndsBeforeFirstDue => msg::bills_plan_error_ends_before_first_due(),
        Error::PlanNotFound => msg::bills_plan_error_gone(),
        // Not reachable from the form: One-shot hides Ends On, Edit locks the Unit, and the rest
        // come from settlement.
        Error::UnitLocked(_)
        | Error::EndsOnForOneShot
        | Error::EntryNotFound
        | Error::EntryNotOpen
        | Error::NotACandidate
        | Error::NotPaid
        | Error::NotSkipped => msg::bills_plan_error_other(),
    }
}

impl Presenter for PlanFormPresenter {
    type Event = PlanFormEvent;
    type ViewModel = PlanFormViewModel;
    type Router<'r> = dyn DialogRouter<BillsOutcome> + 'r;

    fn handle(&mut self, event: PlanFormEvent, router: &mut Self::Router<'_>) {
        if event != PlanFormEvent::Confirm {
            self.refusal = None;
        }
        match event {
            PlanFormEvent::Input(input) => self.input(input, router),
            PlanFormEvent::Category(id) => {
                self.category.choose_value(&id);
            }
            PlanFormEvent::Unit(id) => {
                if self.editing.is_none() {
                    let outcome = self.unit.choose_value(&id);
                    self.changed(PlanField::Unit, outcome);
                }
            }
            PlanFormEvent::Account(id) => {
                self.account.choose_value(&id);
            }
            PlanFormEvent::Payee(id) => {
                self.payee.choose_value(&id);
            }
            PlanFormEvent::Recurrence(recurrence) => {
                let outcome = self.recurrence.choose_value(&recurrence);
                self.changed(PlanField::Recurrence, outcome);
            }
            PlanFormEvent::AmountKind(kind) => {
                self.focus(PlanField::AmountKind);
                self.amount_kind = kind;
            }
            PlanFormEvent::ToggleActive => self.toggle_active(),
            PlanFormEvent::Select(field, event) => self.select_event(field, event),
            PlanFormEvent::Focus(field) => self.focus(field),
            PlanFormEvent::Confirm => self.confirm(router),
            PlanFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> PlanFormViewModel {
        let select = |field| self.focused == field;
        let errors = self.errors();
        let (title, submit) = match &self.editing {
            Some((_, name)) => (
                msg::bills_plan_edit_title(name),
                msg::bills_plan_edit_submit(),
            ),
            None => (msg::bills_plan_add_title(), msg::bills_plan_add_submit()),
        };
        let no_accounts = self.account.options().is_empty();
        PlanFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.draft().is_some(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            category: self.category.view(
                msg::bills_plan_field_category(),
                select(PlanField::Category),
            ),
            unit: self
                .unit
                .view(lib_locale::msg::column_unit(), select(PlanField::Unit)),
            unit_locked: self.editing.as_ref().map(|_| {
                self.choices
                    .units
                    .iter()
                    .find(|c| Some(&c.value) == self.unit.chosen())
                    .map(|c| c.label.to_uppercase())
                    .unwrap_or_default()
            }),
            no_accounts: no_accounts.then(msg::bills_plan_no_accounts),
            account: self
                .account
                .view(msg::bills_column_account(), select(PlanField::Account)),
            payee: self
                .payee
                .view(msg::bills_plan_field_payee(), select(PlanField::Payee)),
            amount: self.amount_view(),
            amount_error: errors.amount,
            amount_kind: SelectView {
                label: msg::bills_plan_field_amount_kind(),
                options: [AmountKind::Fixed, AmountKind::Estimated]
                    .into_iter()
                    .map(|value| Choice {
                        value,
                        label: match value {
                            AmountKind::Fixed => msg::bills_amount_fixed(),
                            AmountKind::Estimated => msg::bills_amount_estimated(),
                        },
                    })
                    .collect(),
                chosen: Some(self.amount_kind),
                focused: select(PlanField::AmountKind),
            },
            recurrence: self.recurrence.view(
                msg::bills_plan_field_recurrence(),
                select(PlanField::Recurrence),
            ),
            first_due: self.first_due_view(),
            first_due_error: errors.first_due,
            ends_on: self.ends_on_view(),
            ends_on_error: errors.ends_on,
            lead: self.lead_view(),
            lead_explainer: msg::bills_plan_lead_explainer(),
            lead_error: errors.lead,
            active: self.editing.as_ref().map(|_| ActiveView {
                label: msg::bills_plan_active(),
                checked: self.is_active,
                focused: self.focused == PlanField::Active,
            }),
            fields: PlanField::ORDER
                .into_iter()
                .filter(|field| self.shows(*field))
                .collect(),
            list: self.focused_list(),
            refusal: self.refusal.clone(),
            hints: vec![
                self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
                self.keys
                    .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
                self.keys
                    .hint(NEXT_FIELD, lib_locale::msg::dialog_hint_next_field()),
            ],
        }
    }
}

impl DialogPresenter for PlanFormPresenter {
    type Outcome = BillsOutcome;

    fn input_event(input: DialogInput) -> PlanFormEvent {
        PlanFormEvent::Input(input)
    }

    fn confirm_event() -> PlanFormEvent {
        PlanFormEvent::Confirm
    }

    fn cancel_event() -> PlanFormEvent {
        PlanFormEvent::Cancel
    }

    /// Every field filled and none with a problem.
    fn can_confirm(&self) -> bool {
        self.draft().is_some()
    }

    fn selects(&mut self) -> Vec<&mut dyn OpenList> {
        vec![
            &mut self.category,
            &mut self.unit,
            &mut self.account,
            &mut self.payee,
            &mut self.recurrence,
        ]
    }

    fn selects_ref(&self) -> Vec<&dyn OpenList> {
        vec![
            &self.category,
            &self.unit,
            &self.account,
            &self.payee,
            &self.recurrence,
        ]
    }

    /// The focused field, when it is a text field the form shows.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            PlanField::Name => Some(self.name_view()),
            PlanField::Amount => Some(self.amount_view()),
            PlanField::FirstDue => Some(self.first_due_view()),
            PlanField::EndsOn => self.ends_on_view(),
            PlanField::AttentionLead => Some(self.lead_view()),
            PlanField::Category
            | PlanField::Unit
            | PlanField::Account
            | PlanField::Payee
            | PlanField::AmountKind
            | PlanField::Recurrence
            | PlanField::Active => None,
        }
    }
}

impl PlanFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::bills_plan_name_placeholder(),
            self.focused == PlanField::Name,
        )
    }

    fn amount_view(&self) -> TextFieldView {
        self.amount.view(
            msg::bills_plan_field_amount(),
            msg::bills_plan_amount_placeholder(),
            self.focused == PlanField::Amount,
        )
    }

    fn first_due_view(&self) -> TextFieldView {
        self.first_due.view(
            msg::bills_plan_field_first_due(),
            lib_locale::msg::date_word_today(),
            self.focused == PlanField::FirstDue,
        )
    }

    /// Ends On, shown only for a Recurrence that can end.
    fn ends_on_view(&self) -> Option<TextFieldView> {
        self.shows(PlanField::EndsOn).then(|| {
            self.ends_on.view(
                msg::bills_plan_field_ends_on(),
                msg::bills_plan_ends_on_placeholder(),
                self.focused == PlanField::EndsOn,
            )
        })
    }

    fn lead_view(&self) -> TextFieldView {
        self.lead.view(
            msg::bills_plan_field_lead(),
            msg::bills_plan_lead_placeholder(),
            self.focused == PlanField::AttentionLead,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::fake::{InMemoryPorts, RecordingRouter, Routed};
    use crate::presenter::test_support::{sample, today};

    const TAB: PlanFormEvent = PlanFormEvent::Input(DialogInput::NextField);
    const SHIFT_TAB: PlanFormEvent = PlanFormEvent::Input(DialogInput::PreviousField);
    const SELECT: PlanFormEvent = PlanFormEvent::Input(DialogInput::Select);
    const SUBMIT: PlanFormEvent = PlanFormEvent::Input(DialogInput::Submit);
    const DOWN: PlanFormEvent = PlanFormEvent::Input(DialogInput::SelectNext);
    const UP: PlanFormEvent = PlanFormEvent::Input(DialogInput::SelectPrevious);
    const SPACE: PlanFormEvent = PlanFormEvent::Input(DialogInput::Text(TextEdit::Insert(' ')));
    const BACKSPACE: PlanFormEvent = PlanFormEvent::Input(DialogInput::Text(TextEdit::Backspace));

    fn typing(text: &str) -> Vec<PlanFormEvent> {
        text.chars()
            .map(|ch| PlanFormEvent::Input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect()
    }

    struct Form {
        ports: Rc<RefCell<InMemoryPorts>>,
        presenter: PlanFormPresenter,
        router: RecordingRouter,
    }

    impl Form {
        fn add() -> Self {
            let (ports, shared) = sample();
            Self {
                ports,
                presenter: PlanFormPresenter::add(
                    shared,
                    Clock::fixed(today()),
                    None,
                    DialogKeys::default(),
                ),
                router: RecordingRouter::default(),
            }
        }

        fn edit(name: &str) -> Self {
            let (ports, shared) = sample();
            let id = ports
                .borrow()
                .bills
                .plans
                .iter()
                .find(|plan| plan.name == name)
                .map(|plan| plan.id)
                .expect("a sample Plan");
            Self {
                ports,
                presenter: PlanFormPresenter::edit(
                    shared,
                    id,
                    Clock::fixed(today()),
                    None,
                    DialogKeys::default(),
                )
                .expect("the Plan is there"),
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: PlanFormEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
        fn type_in(&mut self, field: PlanField, text: &str) {
            self.send(PlanFormEvent::Focus(field));
            for edit in lib_viper::retyped(text) {
                self.send(PlanFormEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn send_all(&mut self, events: impl IntoIterator<Item = PlanFormEvent>) {
            for event in events {
                self.send(event);
            }
        }

        fn view(&self) -> PlanFormViewModel {
            self.presenter.view_model()
        }
    }

    #[test]
    fn its_text_field_follows_the_focus_and_ends_on_only_while_it_shows() {
        let mut form = Form::add();
        let label = |form: &Form| form.presenter.text_field().map(|field| field.label);
        assert_eq!(label(&form).as_deref(), Some("Name"));
        form.send(PlanFormEvent::Focus(PlanField::Category));
        assert_eq!(label(&form), None, "the Category is a select");
        form.send(PlanFormEvent::Focus(PlanField::Amount));
        form.type_in(PlanField::Amount, "80");
        let field = form.presenter.text_field().expect("the amount is focused");
        assert_eq!(
            (field.label.as_str(), field.text.as_str()),
            ("Planned amount", "80")
        );
        assert!(field.focused);
        form.send(PlanFormEvent::Focus(PlanField::AttentionLead));
        assert_eq!(label(&form).as_deref(), Some("Attention lead"));

        form.send(PlanFormEvent::Focus(PlanField::EndsOn));
        assert_eq!(label(&form).as_deref(), Some("Ends on"));
        form.send(PlanFormEvent::Recurrence(Recurrence::OneShot));
        form.send(PlanFormEvent::Focus(PlanField::EndsOn));
        assert_eq!(label(&form), None, "a one-shot Plan never ends");
    }

    #[test]
    fn a_new_form_starts_monthly_fixed_due_today_in_the_first_unit() {
        let form = Form::add();
        let view = form.view();
        assert_eq!(view.frame.title, "Add bill plan");
        assert_eq!(view.unit.chosen, view.unit.options.first().map(|c| c.value));
        assert_eq!(
            view.account.chosen,
            view.account.options.first().map(|c| c.value)
        );
        assert_eq!(view.recurrence.chosen, Some(Recurrence::Monthly));
        assert_eq!(view.amount_kind.chosen, Some(AmountKind::Fixed));
        assert_eq!(view.payee.chosen, Some(None));
        assert_eq!(view.first_due.text, "today");
        assert!(view.active.is_none(), "Active is Edit only");
        assert!(!view.frame.can_confirm, "no name or amount yet");
    }

    #[test]
    fn the_category_select_lists_only_expense_leaves() {
        let form = Form::add();
        let categories = form.ports.borrow().reads.categories.clone();
        let options = form.view().category.options;
        assert!(!options.is_empty());
        for choice in options {
            let category = categories
                .iter()
                .find(|c| c.id == choice.value)
                .expect("listed");
            assert!(category.is_expense() && category.is_leaf);
        }
    }

    #[test]
    fn a_filled_add_form_saves_the_plan_and_its_schedule() {
        let mut form = Form::add();
        form.type_in(PlanField::Name, "Water");
        form.type_in(PlanField::Amount, "90.50");
        form.type_in(PlanField::AttentionLead, "3");
        assert!(form.view().frame.can_confirm);

        form.send(PlanFormEvent::Confirm);

        let ports = form.ports.borrow();
        let plan = ports
            .bills
            .plans
            .iter()
            .find(|plan| plan.name == "Water")
            .expect("saved");
        assert_eq!(plan.first_due, today());
        assert_eq!(plan.attention_lead, Some(3));
        assert_eq!(plan.payee_id, None);
        assert!(ports.bills.entries.iter().any(|e| e.plan_id == plan.id));
        assert_eq!(
            form.router.routed,
            [Routed::Closed(Some(BillsOutcome::PlanSaved(plan.id)))]
        );
    }

    #[test]
    fn the_amount_takes_a_decimal_and_the_lead_digits_only() {
        let mut form = Form::add();
        form.type_in(PlanField::Amount, "1a2.3.4-");
        form.type_in(PlanField::AttentionLead, "x5.");
        let view = form.view();
        assert_eq!(view.amount.text, "12.34");
        assert_eq!(view.lead.text, "5");
    }

    #[test]
    fn field_problems_show_under_their_fields_and_hold_save() {
        let mut form = Form::add();
        form.type_in(PlanField::Name, "Water");
        form.type_in(PlanField::Amount, "0");
        assert_eq!(
            form.view().amount_error.as_deref(),
            Some("Enter an amount greater than zero.")
        );
        form.type_in(PlanField::Amount, "12");
        form.type_in(PlanField::FirstDue, "2026-10-01");
        form.type_in(PlanField::EndsOn, "2026-09-01");
        assert_eq!(
            form.view().ends_on_error.as_deref(),
            Some("Ends on can't be before first due.")
        );
        assert!(!form.view().frame.can_confirm);
        form.type_in(PlanField::EndsOn, "not a date");
        assert!(form.view().ends_on_error.is_some());
        form.type_in(PlanField::EndsOn, "");
        assert!(form.view().frame.can_confirm);
    }

    #[test]
    fn a_one_shot_hides_ends_on_from_the_form_and_tab() {
        let mut form = Form::add();
        form.send(PlanFormEvent::Focus(PlanField::EndsOn));
        form.send(PlanFormEvent::Recurrence(Recurrence::OneShot));

        let view = form.view();
        assert!(view.ends_on.is_none());
        assert!(!view.fields.contains(&PlanField::EndsOn));
        assert!(view.recurrence.focused, "focus leaves the hidden field");
        form.send(PlanFormEvent::Focus(PlanField::FirstDue));
        form.send(TAB);
        assert!(form.view().lead.focused);
        form.send(TAB);
        assert!(form.view().name.focused, "Active is Edit only");
    }

    #[test]
    fn changing_the_unit_moves_the_account_into_it() {
        let mut form = Form::add();
        let view = form.view();
        let Some(other) = view
            .unit
            .options
            .iter()
            .find(|c| Some(c.value) != view.unit.chosen)
        else {
            return;
        };

        form.send(PlanFormEvent::Unit(other.value));

        let view = form.view();
        assert_eq!(view.unit.chosen, Some(other.value));
        assert_eq!(
            view.account.chosen,
            view.account.options.first().map(|c| c.value)
        );
    }

    #[test]
    fn edit_prefills_locks_the_unit_and_saves_the_activation() {
        let mut form = Form::edit("Telstra Internet");
        let view = form.view();
        assert_eq!(view.frame.title, "Edit bill plan \u{2014} Telstra Internet");
        assert_eq!(view.frame.submit, "Save");
        assert_eq!(view.unit_locked.as_deref(), Some("AUD"));
        assert_eq!(view.name.text, "Telstra Internet");
        assert!(view.frame.can_confirm, "a stored Plan is a valid draft");
        let unit = view.unit.chosen;
        if let Some(other) = view.unit.options.iter().find(|c| Some(c.value) != unit) {
            form.send(PlanFormEvent::Unit(other.value));
            assert_eq!(form.view().unit.chosen, unit, "the Unit is locked");
        }

        form.type_in(PlanField::Name, "Telstra NBN");
        form.send(PlanFormEvent::ToggleActive);
        assert_eq!(
            form.view().frame.title,
            "Edit bill plan \u{2014} Telstra Internet",
            "the title keeps the stored name"
        );
        form.send(PlanFormEvent::Confirm);

        let ports = form.ports.borrow();
        let plan = ports
            .bills
            .plans
            .iter()
            .find(|plan| plan.name == "Telstra NBN")
            .expect("saved");
        assert!(!plan.is_active);
    }

    #[test]
    fn a_plan_gone_under_the_form_is_refused_with_its_reason() {
        let mut form = Form::edit("Telstra Internet");
        form.ports
            .borrow_mut()
            .bills
            .plans
            .retain(|plan| plan.name != "Telstra Internet");

        form.send(PlanFormEvent::Confirm);

        assert_eq!(
            form.view().refusal.as_deref(),
            Some("This bill plan no longer exists.")
        );
        assert!(form.router.routed.is_empty(), "it stays open");
        form.type_in(PlanField::Name, "Telstra");
        assert_eq!(form.view().refusal, None, "a change clears it");
    }

    #[test]
    fn cancel_closes_with_nothing_written() {
        let mut form = Form::add();
        let before = form.ports.borrow().bills.clone();
        form.type_in(PlanField::Name, "Water");

        form.send(PlanFormEvent::Cancel);

        assert_eq!(form.router.routed, [Routed::Closed(None)]);
        assert_eq!(form.ports.borrow().bills, before);
    }

    #[test]
    fn tab_and_shift_tab_move_focus_skipping_hidden_fields_and_wrapping() {
        let mut form = Form::add();
        form.send(SHIFT_TAB);
        assert!(
            form.view().lead.focused,
            "Active is Edit only, so back wraps to the lead"
        );
        form.send(TAB);
        assert!(form.view().name.focused);
        form.send(TAB);
        assert!(form.view().category.focused);

        let mut edit = Form::edit("Telstra Internet");
        edit.send(SHIFT_TAB);
        assert!(edit.view().active.is_some_and(|active| active.focused));
    }

    #[test]
    fn typing_fills_the_focused_text_field_and_backspace_takes_a_character_back() {
        let mut form = Form::add();
        form.send_all(typing("Water"));
        form.send(BACKSPACE);
        assert_eq!(form.view().name.text, "Wate");

        form.send_all([TAB, TAB, TAB, TAB, TAB]);
        assert!(form.view().amount.focused);
        form.send_all(typing("1a2.3.4-"));
        assert_eq!(
            form.view().amount.text,
            "12.34",
            "only a decimal's characters"
        );

        form.send(SHIFT_TAB);
        form.send(SHIFT_TAB);
        assert!(form.view().account.focused);
        form.send_all(typing("zz"));
        assert!(
            form.view().account.chosen.is_some(),
            "a select takes no text"
        );
        assert_eq!(form.view().name.text, "Wate");
    }

    #[test]
    fn a_paste_and_a_selection_replace_edit_the_text_fields_and_keep_their_typing_rules() {
        use lib_viper::text_field::TextEdit;

        let mut form = Form::add();
        let text = |edit| PlanFormEvent::Input(DialogInput::Text(edit));

        form.send(text(TextEdit::Paste("Water\n".into())));
        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste(" Gas ".into())));
        assert_eq!(form.view().name.text, "Gas");

        form.send(PlanFormEvent::Focus(PlanField::Amount));
        form.send(text(TextEdit::Paste("1a2.3.4-".into())));
        assert_eq!(
            form.view().amount.text,
            "12.34",
            "a decimal's characters, one point"
        );
        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste("45".into())));
        assert_eq!(form.view().amount.text, "45", "the selection replaced");
        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste("1.2.3".into())));
        let amount = form.view().amount;
        assert_eq!(amount.text, "1.23", "a second point dropped, the rest kept");
        assert_eq!(
            (amount.caret, amount.anchor),
            (4, 4),
            "the caret after the paste"
        );

        form.send(PlanFormEvent::Focus(PlanField::AttentionLead));
        form.send(text(TextEdit::Paste("3 days".into())));
        assert_eq!(form.view().lead.text, "3", "digits only on a paste");
    }

    #[test]
    fn select_opens_a_list_the_arrows_move_and_select_picks() {
        let mut form = Form::add();
        form.send(TAB);
        assert!(form.view().category.focused);
        let first = form.view().category.chosen;
        let options = form.view().category.options.clone();
        assert!(options.len() > 2, "the sample has several expense leaves");

        form.send(SELECT);
        assert_eq!(form.view().list.highlight(), Some(0));
        form.send(DOWN);
        assert_eq!(form.view().list.highlight(), Some(1));
        assert_eq!(form.view().category.chosen, first, "moving only highlights");
        form.send(SELECT);
        assert!(!form.view().list.is_open());
        assert_eq!(form.view().category.chosen, Some(options[1].value));
        assert!(form.router.routed.is_empty(), "picking is not confirming");
    }

    #[test]
    fn the_arrows_step_a_closed_select_and_space_opens_it() {
        let mut form = Form::add();
        form.send(TAB);
        let options = form.view().category.options.clone();

        form.send(UP);
        assert_eq!(
            form.view().category.chosen,
            options.last().map(|c| c.value),
            "up from the first wraps to the last"
        );
        form.send(SPACE);
        assert!(form.view().list.is_open());
    }

    #[test]
    fn tab_commits_an_open_lists_highlight_and_moves_on() {
        let mut form = Form::add();
        form.send_all([TAB, SELECT, DOWN]);
        let target = form.view().category.options[1].value;

        form.send(TAB);

        let view = form.view();
        assert_eq!(view.category.chosen, Some(target));
        assert!(!view.list.is_open());
        assert!(view.unit.focused);
    }

    #[test]
    fn close_list_leaves_the_highlight_unchosen() {
        let mut form = Form::add();
        form.send_all([TAB, SELECT, DOWN]);
        let chosen = form.view().category.chosen;

        form.send(PlanFormEvent::Select(
            PlanField::Category,
            SelectEvent::Dismiss,
        ));

        assert!(!form.view().list.is_open());
        assert_eq!(form.view().category.chosen, chosen);
    }

    #[test]
    fn space_left_and_right_flip_fixed_and_estimated() {
        let mut form = Form::add();
        form.send(PlanFormEvent::Focus(PlanField::AmountKind));
        form.send(SPACE);
        assert_eq!(form.view().amount_kind.chosen, Some(AmountKind::Estimated));
        form.send(PlanFormEvent::Input(DialogInput::Left));
        assert_eq!(form.view().amount_kind.chosen, Some(AmountKind::Fixed));
        form.send(PlanFormEvent::Input(DialogInput::Right));
        assert_eq!(form.view().amount_kind.chosen, Some(AmountKind::Estimated));
    }

    #[test]
    fn space_flips_active_on_edit() {
        let mut form = Form::edit("Telstra Internet");
        form.send(SHIFT_TAB);
        let before = form.view().active.expect("Edit has Active").checked;

        form.send(SPACE);

        assert_eq!(
            form.view().active.map(|active| active.checked),
            Some(!before)
        );
    }

    #[test]
    fn select_on_a_text_field_confirms_only_a_valid_form_and_submit_confirms_from_a_select() {
        let mut form = Form::add();
        form.send(SELECT);
        assert!(form.router.routed.is_empty(), "no name or amount yet");

        form.send_all(typing("Water"));
        form.type_in(PlanField::Amount, "90");
        form.send(TAB);
        form.send(SUBMIT);

        assert!(
            matches!(
                form.router.routed.as_slice(),
                [Routed::Closed(Some(BillsOutcome::PlanSaved(_)))]
            ),
            "{:?}",
            form.router.routed
        );
    }

    #[test]
    fn select_on_a_valid_text_field_confirms() {
        let mut form = Form::add();
        form.type_in(PlanField::Name, "Water");
        form.type_in(PlanField::Amount, "90");

        form.send(SELECT);

        assert!(matches!(
            form.router.routed.as_slice(),
            [Routed::Closed(Some(BillsOutcome::PlanSaved(_)))]
        ));
    }

    #[test]
    fn a_click_toggles_one_selects_list_and_a_second_click_closes_it() {
        let mut form = Form::add();
        form.send(PlanFormEvent::Select(PlanField::Payee, SelectEvent::Toggle));
        assert!(form.view().payee.focused);
        assert!(form.view().list.is_open());

        form.send(PlanFormEvent::Select(
            PlanField::Recurrence,
            SelectEvent::Toggle,
        ));
        assert!(form.view().recurrence.focused);
        assert!(
            form.view().list.is_open(),
            "the other list opened in its place"
        );

        form.send(PlanFormEvent::Select(
            PlanField::Recurrence,
            SelectEvent::Toggle,
        ));
        assert!(!form.view().list.is_open());

        form.send(PlanFormEvent::Select(PlanField::Name, SelectEvent::Toggle));
        assert!(form.view().recurrence.focused, "a text field has no list");
    }

    #[test]
    fn a_locked_unit_takes_no_list() {
        let mut form = Form::edit("Telstra Internet");
        form.send(PlanFormEvent::Select(PlanField::Unit, SelectEvent::Toggle));
        assert!(!form.view().list.is_open());
    }
}
