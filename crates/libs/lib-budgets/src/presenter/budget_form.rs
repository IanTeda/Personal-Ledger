//! New budget (11c) and its edit mode. The rules are the Desktop Budgets Surface map's settled
//! decision (#400):
//!
//! - All four methods are drawn but only Category limits can be chosen, so the Method grid is
//!   never a focus stop.
//! - **Accounts on budget** offers the Accounts that take Transactions in the chosen Unit, all
//!   preselected; changing the Unit re-selects them.
//! - **Start from** is Empty, Copy categories from the Budget on show (offered while that Budget
//!   is in the chosen Unit) or Last 3 months' spending. Each writes Onward from the current month.
//! - Edit mode locks Unit and Method and has no Start from: it is the one place to rename a
//!   Budget or change its Accounts.
//!
//! A confirm raises its own Toast and closes; a create hands the page the new Budget to show.

use lib_core::{AccountId, BudgetId, Clock, UnitId};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView};

use super::dialog_error_text;
use crate::interactor::{CreateBudget, EditBudget};
use crate::protocols::{BudgetAccounts, BudgetsOutcome, SharedPorts};
use crate::{Budget, NewBudget, StartFrom, msg};

/// The form's focus stops, in `Tab` order. Edit mode skips Unit and Start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetField {
    Name,
    Unit,
    Accounts,
    StartFrom,
}

/// Start from's three cells, in the control's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartChoice {
    #[default]
    Empty,
    Copy,
    LastThreeMonths,
}

const START_CHOICES: [StartChoice; 3] = [
    StartChoice::Empty,
    StartChoice::Copy,
    StartChoice::LastThreeMonths,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetFormEvent {
    /// A Dialog keymap command or a typed key, meaning what the focused field makes it: `select`
    /// commits an open Unit list and otherwise confirms a valid form; `submit` confirms from any
    /// field; the arrows and `Space` drive the Unit select, `Space` toggles the Account chip under
    /// the cursor, and `←`/`→` walk the chips and Start from. Name takes text; the other fields
    /// swallow it.
    Input(DialogInput),
    /// A click on the Unit field (which focuses it), on a row of its open list, or outside that
    /// list. Edit's is locked.
    Select(BudgetField, SelectEvent),
    /// A click on an Account chip.
    ToggleAccount(AccountId),
    /// `space` on the Accounts: toggles the chip under the cursor.
    ToggleCursorAccount,
    /// A click on a Start from cell; Copy is ignored while it doesn't apply.
    StartFrom(StartChoice),
    /// A click on a field.
    Focus(BudgetField),
    /// `Tab`/`Shift-Tab`, wrapping.
    NextField,
    PrevField,
    /// `left`/`right` on the Account chips or Start from, stopping at either end.
    StepBack,
    StepForward,
    /// `submit`, `select` where it confirms, and the submit button.
    Confirm,
    Cancel,
}

/// A method card: its title, tag and description, and whether it can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodCard {
    pub title: String,
    pub tag: String,
    pub detail: String,
    pub enabled: bool,
}

/// An Account chip: solid with a `✓` while selected, the accent border on the keyboard cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountChip {
    pub id: AccountId,
    pub name: String,
    pub selected: bool,
    pub cursor: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The Unit's codes, to choose from on create.
    pub unit: SelectView<UnitId>,
    /// The Unit's list: open, and its highlight.
    pub unit_list: SelectList,
    /// Edit's read-only Unit code, in place of the select.
    pub unit_fixed: Option<String>,
    pub method_label: String,
    /// The four methods, in two rows of two.
    pub methods: Vec<MethodCard>,
    pub method_later: String,
    pub accounts_label: String,
    pub accounts: Vec<AccountChip>,
    pub accounts_focused: bool,
    pub accounts_help: String,
    /// Start from's cells, on create only.
    pub start: Option<SelectView<StartChoice>>,
    pub start_help: String,
    /// A refused save, shown until the next change.
    pub error: Option<String>,
    pub editing: bool,
    pub focused: BudgetField,
    /// The status line's hints, in the Dialog keymap's chords.
    pub hints: Vec<Hint>,
}

/// An Account that takes Transactions, as the form needs it.
#[derive(Debug, Clone)]
struct Candidate {
    id: AccountId,
    name: String,
    unit: UnitId,
}

pub struct BudgetFormPresenter {
    ports: SharedPorts,
    clock: Clock,
    /// The Budget being edited; `None` while creating one.
    editing: Option<BudgetId>,
    /// The Budget the title (edit) or Copy (create) names.
    source_name: String,
    name: TextField,
    unit: Select<UnitId>,
    /// The on-budget Accounts, in no particular order.
    account_ids: Vec<AccountId>,
    /// The keyboard cursor among the Account chips.
    account_cursor: usize,
    start_from: StartChoice,
    /// The Budget "Copy categories from" names, with its Unit.
    copy_source: Option<(BudgetId, UnitId)>,
    /// The Accounts that take Transactions, copied in as the Dialog opens.
    candidates: Vec<Candidate>,
    /// Every Unit some such Account is kept in, by code.
    units: Vec<(UnitId, String)>,
    focused: BudgetField,
    error: Option<String>,
    /// The Dialog keymap's chords, which its hints show.
    keys: DialogKeys,
}

impl BudgetFormPresenter {
    /// The select `field` is, `None` for a text field.
    fn select(&self, field: BudgetField) -> Option<&dyn AnySelect> {
        (field == BudgetField::Unit).then_some(&self.unit as &dyn AnySelect)
    }

    /// [`Self::select`] for a write.
    fn select_mut(&mut self, field: BudgetField) -> Option<&mut dyn AnySelect> {
        (field == BudgetField::Unit).then_some(&mut self.unit as &mut dyn AnySelect)
    }

    /// A new Budget in the Unit of Budget `current` (or the first Unit on offer), every Account
    /// preselected; `current` is the Budget Copy categories names.
    pub fn new_budget(
        ports: &SharedPorts,
        clock: Clock,
        current: BudgetId,
        keys: DialogKeys,
    ) -> Self {
        let source = ports.borrow().budgets().budget(current);
        let (candidates, units) = Self::offers(ports);
        let unit = source
            .as_ref()
            .map(|budget| budget.unit)
            .filter(|unit| units.iter().any(|(id, _)| id == unit))
            .or_else(|| units.first().map(|(id, _)| *id));
        let mut form = Self {
            ports: ports.clone(),
            clock,
            editing: None,
            source_name: source
                .as_ref()
                .map(|budget| budget.name.clone())
                .unwrap_or_default(),
            name: TextField::single_line(""),
            unit: Select::new(Self::unit_options(&units), unit),
            account_ids: Vec::new(),
            account_cursor: 0,
            start_from: StartChoice::Empty,
            copy_source: source.map(|budget| (budget.id, budget.unit)),
            candidates,
            units,
            focused: BudgetField::Name,
            error: None,
            keys,
        };
        form.account_ids = form.offered_ids();
        form
    }

    /// Edit mode on Budget `id`, prefilled from it, or `None` when it is gone or archived.
    pub fn edit(ports: &SharedPorts, clock: Clock, id: BudgetId, keys: DialogKeys) -> Option<Self> {
        let budget = ports
            .borrow()
            .budgets()
            .budget(id)
            .filter(|budget| !budget.is_archived())?;
        let (candidates, units) = Self::offers(ports);
        Some(Self::editing_from(
            ports, clock, &budget, candidates, units, keys,
        ))
    }

    fn editing_from(
        ports: &SharedPorts,
        clock: Clock,
        budget: &Budget,
        candidates: Vec<Candidate>,
        units: Vec<(UnitId, String)>,
        keys: DialogKeys,
    ) -> Self {
        Self {
            ports: ports.clone(),
            clock,
            editing: Some(budget.id),
            source_name: budget.name.clone(),
            name: TextField::single_line(budget.name.clone()),
            unit: Select::new(Self::unit_options(&units), Some(budget.unit)),
            account_ids: budget.account_ids.clone(),
            account_cursor: 0,
            start_from: StartChoice::Empty,
            copy_source: None,
            candidates,
            units,
            focused: BudgetField::Name,
            error: None,
            keys,
        }
    }

    /// The Accounts that take Transactions and the Units they are kept in, by code.
    fn offers(ports: &SharedPorts) -> (Vec<Candidate>, Vec<(UnitId, String)>) {
        let ports = ports.borrow();
        let reads = ports.reads();
        let candidates: Vec<Candidate> = reads
            .budget_accounts()
            .into_iter()
            .filter(|account| account.takes_transactions)
            .map(|account| Candidate {
                id: account.id,
                name: account.name,
                unit: account.unit,
            })
            .collect();
        let mut units: Vec<(UnitId, String)> = Vec::new();
        for candidate in &candidates {
            if !units.iter().any(|(id, _)| *id == candidate.unit) {
                units.push((
                    candidate.unit,
                    reads.budget_unit_code(candidate.unit).unwrap_or_default(),
                ));
            }
        }
        units.sort_by(|a, b| a.1.cmp(&b.1));
        (candidates, units)
    }

    fn is_edit(&self) -> bool {
        self.editing.is_some()
    }

    /// The Accounts taking Transactions in the form's Unit.
    fn offered(&self) -> Vec<&Candidate> {
        self.candidates
            .iter()
            .filter(|candidate| Some(candidate.unit) == self.unit_id())
            .collect()
    }

    fn offered_ids(&self) -> Vec<AccountId> {
        self.offered()
            .iter()
            .map(|candidate| candidate.id)
            .collect()
    }

    /// Whether Copy can be chosen: there is a source Budget and it is in the form's Unit.
    fn can_copy(&self) -> bool {
        self.copy_source
            .is_some_and(|(_, unit)| Some(unit) == self.unit_id())
    }

    fn stops(&self) -> Vec<BudgetField> {
        if self.is_edit() {
            vec![BudgetField::Name, BudgetField::Accounts]
        } else {
            vec![
                BudgetField::Name,
                BudgetField::Unit,
                BudgetField::Accounts,
                BudgetField::StartFrom,
            ]
        }
    }

    pub fn focused(&self) -> BudgetField {
        self.focused
    }

    /// What `input` means on the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<BudgetsOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField, _) => self.cycle(false),
            (DialogInput::PreviousField, _) => self.cycle(true),
            (DialogInput::Submit, _) => self.submit(router),
            // `select` confirms except where it commits the Unit's open list.
            (DialogInput::Select, field)
                if !(field == BudgetField::Unit && self.unit.is_open()) =>
            {
                self.submit(router);
            }
            (_, BudgetField::Unit) => {
                let outcome = self.unit.input(input);
                self.changed(outcome);
            }
            (DialogInput::Text(TextEdit::Insert(' ')), BudgetField::Accounts) => {
                self.handle(BudgetFormEvent::ToggleCursorAccount, router);
            }
            (DialogInput::Left, BudgetField::Accounts | BudgetField::StartFrom) => {
                self.step(false);
            }
            (DialogInput::Right, BudgetField::Accounts | BudgetField::StartFrom) => {
                self.step(true);
            }
            (DialogInput::Text(edit), BudgetField::Name) => {
                self.name.edit(edit);
                self.error = None;
            }
            _ => {}
        }
    }

    /// The Unit chosen, if any.
    fn unit_id(&self) -> Option<UnitId> {
        self.unit.chosen().copied()
    }

    /// The Units the select offers, by code.
    fn unit_options(units: &[(UnitId, String)]) -> Vec<Choice<UnitId>> {
        units
            .iter()
            .map(|(id, code)| Choice {
                value: *id,
                label: code.clone(),
            })
            .collect()
    }

    /// A different Unit clears the form's refusal and re-syncs the Accounts.
    fn changed(&mut self, outcome: SelectOutcome) {
        if outcome == SelectOutcome::Changed {
            self.error = None;
            self.sync_unit();
        }
    }

    /// A click on the Unit select. One on its field moves focus there first. Edit's is locked.
    fn select_event(&mut self, field: BudgetField, event: SelectEvent) {
        if field != BudgetField::Unit || self.is_edit() {
            return;
        }
        if event == SelectEvent::Toggle {
            self.focused = BudgetField::Unit;
        }
        let outcome = self.unit.event(event);
        self.changed(outcome);
    }

    /// Focus leaves the Unit, committing its open list's highlight.
    fn leave_focused(&mut self) {
        if self.focused == BudgetField::Unit {
            let outcome = self.unit.leave();
            self.changed(outcome);
        }
    }

    /// `Tab` / `Shift+Tab`, wrapping. Leaving the Unit closes its list, as a click elsewhere would.
    fn cycle(&mut self, back: bool) {
        self.leave_focused();
        let stops = self.stops();
        let at = stops.iter().position(|f| *f == self.focused).unwrap_or(0);
        let next = if back {
            (at + stops.len() - 1) % stops.len()
        } else {
            (at + 1) % stops.len()
        };
        self.focused = stops[next];
    }

    /// After a Unit change: when the selection holds an Account outside the Unit's list, every
    /// Account in the Unit is selected again, and Copy falls back to Empty once it no longer
    /// applies.
    fn sync_unit(&mut self) {
        let offered = self.offered_ids();
        if self.account_ids.iter().any(|id| !offered.contains(id)) {
            self.account_ids = offered;
            self.account_cursor = 0;
        }
        if self.start_from == StartChoice::Copy && !self.can_copy() {
            self.start_from = StartChoice::Empty;
        }
    }

    fn step(&mut self, forward: bool) {
        match self.focused {
            BudgetField::Accounts => {
                let last = self.offered().len().saturating_sub(1);
                self.account_cursor = if forward {
                    (self.account_cursor + 1).min(last)
                } else {
                    self.account_cursor.min(last).saturating_sub(1)
                };
            }
            BudgetField::StartFrom => {
                if self.is_edit() {
                    return;
                }
                let choices = self.start_choices();
                let at = choices
                    .iter()
                    .position(|choice| *choice == self.start_from)
                    .unwrap_or(0);
                let next = if forward {
                    (at + 1).min(choices.len() - 1)
                } else {
                    at.saturating_sub(1)
                };
                self.start_from = choices[next];
                self.error = None;
            }
            _ => {}
        }
    }

    /// The Start from cells on offer: Copy only while it applies.
    fn start_choices(&self) -> Vec<StartChoice> {
        START_CHOICES
            .into_iter()
            .filter(|choice| *choice != StartChoice::Copy || self.can_copy())
            .collect()
    }

    fn toggle_account(&mut self, id: AccountId) {
        self.leave_focused();
        self.focused = BudgetField::Accounts;
        if let Some(at) = self.offered().iter().position(|each| each.id == id) {
            self.account_cursor = at;
        }
        if let Some(at) = self.account_ids.iter().position(|each| *each == id) {
            self.account_ids.remove(at);
        } else {
            self.account_ids.push(id);
        }
        self.error = None;
    }

    /// Saves the form through the Interactors, raises the Toast and closes the Dialog; a refusal
    /// stays on the form. A form that can't confirm does nothing.
    fn submit(&mut self, router: &mut dyn DialogRouter<BudgetsOutcome>) {
        if !DialogPresenter::can_confirm(self) {
            return;
        }
        let name = self.name.text().trim().to_string();
        let today = self.clock.today();
        let done = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            match (self.editing, self.unit_id()) {
                (Some(id), _) => {
                    let accounts: &dyn BudgetAccounts = ports.reads;
                    EditBudget {
                        id,
                        name: name.clone(),
                        account_ids: self.account_ids.clone(),
                    }
                    .run(accounts, ports.budgets)
                    .map(|()| {
                        (
                            msg::budgets_toast_saved(&name),
                            msg::budgets_changed_edited(&name),
                            None,
                        )
                    })
                }
                (None, Some(unit)) => CreateBudget {
                    new: NewBudget {
                        name: name.clone(),
                        unit,
                        account_ids: self.account_ids.clone(),
                        start_from: match (self.start_from, self.copy_source) {
                            (StartChoice::Copy, Some((source, _))) if self.can_copy() => {
                                StartFrom::Copy(source)
                            }
                            (StartChoice::LastThreeMonths, _) => StartFrom::LastThreeMonths,
                            _ => StartFrom::Empty,
                        },
                    },
                    today,
                }
                .run(ports.reads, ports.budgets)
                .map(|id| {
                    (
                        msg::budgets_toast_created(&name),
                        msg::budgets_changed_created(&name),
                        Some(id),
                    )
                }),
                (None, None) => return,
            }
        };
        match done {
            Ok((toast, changed, created)) => {
                router.notify(Notice::Changed(changed));
                router.notify(Notice::Toast(ToastKind::Success, toast));
                router.close(created.map(BudgetsOutcome::Show));
            }
            Err(refusal) => self.error = Some(dialog_error_text(&refusal)),
        }
    }

    /// The status line's hints, in the Dialog keymap's chords it was handed at open.
    fn hints(&self) -> Vec<Hint> {
        vec![
            Hint::new(self.keys.chord(NEXT_FIELD), msg::budgets_hint_next_field()),
            Hint::new("\u{2190}/\u{2192}", msg::budgets_hint_choose()),
            Hint::new(self.keys.chord(SELECT), msg::budgets_hint_save()),
            Hint::new(self.keys.chord(BACK), msg::budgets_hint_cancel()),
        ]
    }
}

impl Presenter for BudgetFormPresenter {
    type Event = BudgetFormEvent;
    type ViewModel = BudgetFormViewModel;
    type Router<'r> = dyn DialogRouter<BudgetsOutcome> + 'r;

    fn handle(&mut self, event: BudgetFormEvent, router: &mut Self::Router<'_>) {
        match event {
            BudgetFormEvent::Input(input) => self.input(input, router),
            BudgetFormEvent::Select(field, event) => self.select_event(field, event),
            BudgetFormEvent::ToggleAccount(id) => self.toggle_account(id),
            BudgetFormEvent::ToggleCursorAccount => {
                if let Some(candidate) = self.offered().get(self.account_cursor) {
                    let id = candidate.id;
                    self.toggle_account(id);
                }
            }
            BudgetFormEvent::StartFrom(choice) => {
                self.leave_focused();
                if self.is_edit() || (choice == StartChoice::Copy && !self.can_copy()) {
                    return;
                }
                self.focused = BudgetField::StartFrom;
                self.start_from = choice;
                self.error = None;
            }
            BudgetFormEvent::Focus(field) => {
                self.leave_focused();
                if self.stops().contains(&field) {
                    self.focused = field;
                }
            }
            BudgetFormEvent::NextField => self.cycle(false),
            BudgetFormEvent::PrevField => self.cycle(true),
            BudgetFormEvent::StepBack => self.step(false),
            BudgetFormEvent::StepForward => self.step(true),
            BudgetFormEvent::Confirm => self.submit(router),
            BudgetFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> BudgetFormViewModel {
        let edit = self.is_edit();
        let (title, submit) = if edit {
            (
                msg::budgets_new_title_edit(&self.source_name),
                msg::budgets_new_submit_edit(),
            )
        } else {
            (msg::budgets_new_title(), msg::budgets_new_submit())
        };
        let offered = self.offered();
        let focused = self.focused;
        let unit_code = self
            .units
            .iter()
            .find(|(id, _)| Some(*id) == self.unit_id())
            .map(|(_, code)| code.clone())
            .or_else(|| {
                self.unit_id()
                    .and_then(|unit| self.ports.borrow().reads().budget_unit_code(unit))
            })
            .unwrap_or_default();
        let card = |title: String, tag: String, detail: String, enabled: bool| MethodCard {
            title,
            tag,
            detail,
            enabled,
        };
        BudgetFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            unit: self
                .unit
                .view(lib_locale::msg::column_unit(), focused == BudgetField::Unit),
            unit_list: self.unit.list(),
            // Locked after creation, like a Bill Plan's.
            unit_fixed: edit.then_some(unit_code),
            method_label: msg::budgets_new_field_method(),
            methods: vec![
                card(
                    msg::budgets_new_method_envelope(),
                    msg::budgets_new_method_envelope_tag(),
                    msg::budgets_new_method_envelope_detail(),
                    false,
                ),
                card(
                    msg::budgets_new_method_limits(),
                    msg::budgets_new_method_limits_tag(),
                    msg::budgets_new_method_limits_detail(),
                    true,
                ),
                card(
                    msg::budgets_new_method_split(),
                    msg::budgets_new_method_split_tag(),
                    msg::budgets_new_method_split_detail(),
                    false,
                ),
                card(
                    msg::budgets_new_method_project(),
                    msg::budgets_new_method_project_tag(),
                    msg::budgets_new_method_project_detail(),
                    false,
                ),
            ],
            method_later: msg::budgets_new_method_later(),
            accounts_label: msg::budgets_new_field_accounts(),
            accounts: offered
                .iter()
                .enumerate()
                .map(|(index, candidate)| AccountChip {
                    id: candidate.id,
                    name: candidate.name.clone(),
                    selected: self.account_ids.contains(&candidate.id),
                    cursor: focused == BudgetField::Accounts && index == self.account_cursor,
                })
                .collect(),
            accounts_focused: focused == BudgetField::Accounts,
            accounts_help: if offered.is_empty() {
                msg::budgets_new_accounts_none()
            } else {
                msg::budgets_new_accounts_help()
            },
            start: (!edit).then(|| SelectView {
                label: msg::budgets_new_field_start(),
                options: self
                    .start_choices()
                    .into_iter()
                    .map(|choice| Choice {
                        value: choice,
                        label: match choice {
                            StartChoice::Empty => msg::budgets_new_start_empty(),
                            StartChoice::Copy => msg::budgets_new_start_copy(&self.source_name),
                            StartChoice::LastThreeMonths => msg::budgets_new_start_average(),
                        },
                    })
                    .collect(),
                chosen: Some(self.start_from),
                focused: focused == BudgetField::StartFrom,
            }),
            start_help: msg::budgets_new_start_help(),
            error: self.error.clone(),
            editing: edit,
            focused,
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for BudgetFormPresenter {
    type Outcome = BudgetsOutcome;

    fn input_event(input: DialogInput) -> Self::Event {
        BudgetFormEvent::Input(input)
    }

    fn confirm_event() -> Self::Event {
        BudgetFormEvent::Confirm
    }

    fn cancel_event() -> Self::Event {
        BudgetFormEvent::Cancel
    }

    /// A Budget needs a name, a Unit and at least one on-budget Account.
    fn can_confirm(&self) -> bool {
        !self.name.text().trim().is_empty()
            && self.unit_id().is_some()
            && !self.account_ids.is_empty()
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        self.select(self.focused)
    }

    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        self.select_mut(self.focused)
    }

    /// The name, its only text field, while it is focused.
    fn text_field(&self) -> Option<TextFieldView> {
        Some(self.name_view()).filter(|field| field.focused)
    }
}

impl BudgetFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            msg::budgets_new_field_name(),
            msg::budgets_new_name_placeholder(),
            self.focused == BudgetField::Name,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PERSONAL_SPENDING_ID;
    use crate::fake::{RecordingRouter, Routed};
    use crate::presenter::test_support::{sample, today};
    use lib_viper::text_field::TextEdit;

    struct Form {
        ports: std::rc::Rc<std::cell::RefCell<crate::fake::InMemoryPorts>>,
        presenter: BudgetFormPresenter,
        router: RecordingRouter,
    }

    impl Form {
        fn new() -> Self {
            let (ports, shared) = sample();
            Self {
                presenter: BudgetFormPresenter::new_budget(
                    &shared,
                    Clock::fixed(today()),
                    PERSONAL_SPENDING_ID,
                    DialogKeys::default(),
                ),
                ports,
                router: RecordingRouter::default(),
            }
        }

        fn edit() -> Self {
            let (ports, shared) = sample();
            Self {
                presenter: BudgetFormPresenter::edit(
                    &shared,
                    Clock::fixed(today()),
                    PERSONAL_SPENDING_ID,
                    DialogKeys::default(),
                )
                .expect("the default takes edits"),
                ports,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: BudgetFormEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
        fn type_in(&mut self, field: BudgetField, text: &str) {
            self.send(BudgetFormEvent::Focus(field));
            for edit in lib_viper::retyped(text) {
                self.send(BudgetFormEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn view(&self) -> BudgetFormViewModel {
            self.presenter.view_model()
        }

        fn budgets(&self) -> Vec<Budget> {
            self.ports.borrow().budgets.budgets.clone()
        }
    }

    #[test]
    fn its_text_field_is_the_name_while_the_name_is_focused() {
        let mut form = Form::new();
        let field = form.presenter.text_field().expect("the name opens focused");
        assert_eq!(field.label, "Name");
        form.type_in(BudgetField::Name, "Holiday");
        assert_eq!(
            form.presenter
                .text_field()
                .map(|field| field.text)
                .as_deref(),
            Some("Holiday")
        );

        form.send(BudgetFormEvent::Focus(BudgetField::Unit));
        assert_eq!(form.presenter.text_field(), None);
        form.send(BudgetFormEvent::Focus(BudgetField::Name));
        assert!(
            form.presenter
                .text_field()
                .is_some_and(|field| field.focused)
        );
    }

    #[test]
    fn a_new_form_takes_the_source_unit_and_preselects_its_accounts() {
        let form = Form::new();
        let view = form.view();

        assert_eq!(view.frame.title, "New budget");
        assert!(!view.accounts.is_empty());
        assert!(view.accounts.iter().all(|chip| chip.selected));
        assert!(!view.frame.can_confirm, "a Budget needs a name");
        assert!(view.unit.chosen.is_some());
        assert_eq!(view.methods.iter().filter(|card| card.enabled).count(), 1);
        let start = view.start.expect("a create has Start from");
        assert_eq!(
            start
                .options
                .iter()
                .map(|each| each.value)
                .collect::<Vec<_>>(),
            [
                StartChoice::Empty,
                StartChoice::Copy,
                StartChoice::LastThreeMonths
            ]
        );
    }

    #[test]
    fn the_form_confirms_with_a_name_a_unit_and_an_account() {
        let mut form = Form::new();
        form.type_in(BudgetField::Name, "  ");
        assert!(!form.view().frame.can_confirm);

        form.type_in(BudgetField::Name, "Trip");
        assert!(form.view().frame.can_confirm);

        let accounts: Vec<_> = form.view().accounts.iter().map(|chip| chip.id).collect();
        for id in &accounts {
            form.send(BudgetFormEvent::ToggleAccount(*id));
        }
        assert!(!form.view().frame.can_confirm, "no Account is on budget");
    }

    #[test]
    fn tab_and_the_arrows_walk_the_stops_and_the_chips() {
        let mut form = Form::new();
        let mut seen = vec![form.view().focused];
        for _ in 0..4 {
            form.send(BudgetFormEvent::NextField);
            seen.push(form.view().focused);
        }
        assert_eq!(
            seen,
            [
                BudgetField::Name,
                BudgetField::Unit,
                BudgetField::Accounts,
                BudgetField::StartFrom,
                BudgetField::Name,
            ]
        );

        form.send(BudgetFormEvent::Focus(BudgetField::StartFrom));
        form.send(BudgetFormEvent::StepForward);
        assert_eq!(
            form.view().start.expect("create").chosen,
            Some(StartChoice::Copy)
        );
        form.send(BudgetFormEvent::StepBack);
        form.send(BudgetFormEvent::StepBack);
        assert_eq!(
            form.view().start.expect("create").chosen,
            Some(StartChoice::Empty)
        );
    }

    #[test]
    fn space_toggles_the_chip_under_the_cursor() {
        let mut form = Form::new();
        form.send(BudgetFormEvent::Focus(BudgetField::Accounts));
        let before = form.view().accounts[0].selected;

        form.send(BudgetFormEvent::ToggleCursorAccount);

        assert_eq!(form.view().accounts[0].selected, !before);
        assert!(form.view().accounts[0].cursor);
    }

    #[test]
    fn creating_writes_the_budget_raises_the_toast_then_closes_on_it() {
        let mut form = Form::new();
        let stored = form.budgets().len();
        form.type_in(BudgetField::Name, "Trip");

        form.presenter
            .handle(BudgetFormEvent::Confirm, &mut form.router);

        let budgets = form.budgets();
        assert_eq!(budgets.len(), stored + 1);
        let created = budgets.last().expect("the new Budget");
        assert_eq!(created.name, "Trip");
        assert_eq!(
            form.router.routed,
            [
                Routed::Notice(Notice::Changed("Create budget Trip".into())),
                Routed::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Created the budget Trip".into()
                )),
                Routed::Closed(Some(BudgetsOutcome::Show(created.id))),
            ]
        );
    }

    #[test]
    fn a_taken_name_is_refused_on_the_form_and_writes_nothing() {
        let mut form = Form::new();
        let taken = form.budgets()[0].name.clone();
        let stored = form.budgets();
        form.type_in(BudgetField::Name, &taken);

        form.presenter
            .handle(BudgetFormEvent::Confirm, &mut form.router);

        assert_eq!(form.router.routed, []);
        assert_eq!(
            form.view().error.as_deref(),
            Some("Another budget already has that name.")
        );
        assert_eq!(form.budgets(), stored);
        form.type_in(BudgetField::Name, "Fresh");
        assert_eq!(form.view().error, None, "a change clears a stale error");
    }

    #[test]
    fn edit_mode_locks_the_unit_has_no_start_from_and_saves_the_rename_without_a_show() {
        let mut form = Form::edit();
        let view = form.view();
        assert!(view.editing);
        assert!(view.unit_fixed.is_some());
        assert!(view.start.is_none());
        assert_eq!(view.frame.submit, "Save");

        form.type_in(BudgetField::Name, "Household");
        form.presenter
            .handle(BudgetFormEvent::Confirm, &mut form.router);

        assert_eq!(
            form.router.routed,
            [
                Routed::Notice(Notice::Changed("Edit budget Household".into())),
                Routed::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Saved the budget Household".into()
                )),
                Routed::Closed(None),
            ]
        );
        assert!(
            form.budgets()
                .iter()
                .any(|budget| budget.name == "Household")
        );
    }

    #[test]
    fn cancelling_closes_having_written_nothing() {
        let mut form = Form::new();
        let stored = form.budgets();

        form.send(BudgetFormEvent::Cancel);

        assert_eq!(form.router.routed, [Routed::Closed(None)]);
        assert_eq!(form.budgets(), stored);
    }

    fn type_into(form: &mut Form, text: &str) {
        for ch in text.chars() {
            form.send(BudgetFormEvent::Input(DialogInput::Text(TextEdit::Insert(
                ch,
            ))));
        }
    }

    #[test]
    fn typing_edits_the_name_and_the_other_fields_swallow_it() {
        let mut form = Form::new();
        type_into(&mut form, "Trip");
        form.send(BudgetFormEvent::Input(DialogInput::Text(
            TextEdit::Backspace,
        )));
        assert_eq!(form.view().name.text, "Tri");

        form.send(BudgetFormEvent::Input(DialogInput::NextField));
        assert_eq!(form.view().focused, BudgetField::Unit);
        type_into(&mut form, "zz");
        form.send(BudgetFormEvent::Input(DialogInput::Text(
            TextEdit::Backspace,
        )));
        assert_eq!(form.view().name.text, "Tri");
        form.send(BudgetFormEvent::Input(DialogInput::PreviousField));
        assert_eq!(form.view().focused, BudgetField::Name);
    }

    #[test]
    fn select_confirms_a_valid_form_and_submit_confirms_from_any_field() {
        let mut form = Form::new();
        form.send(BudgetFormEvent::Input(DialogInput::Select));
        assert!(form.router.routed.is_empty(), "no name yet");

        type_into(&mut form, "Trip");
        form.send(BudgetFormEvent::Input(DialogInput::NextField));
        form.send(BudgetFormEvent::Input(DialogInput::Submit));

        assert!(
            form.router
                .routed
                .iter()
                .any(|routed| matches!(routed, Routed::Closed(Some(BudgetsOutcome::Show(_))))),
            "{:?}",
            form.router.routed
        );
    }

    #[test]
    fn the_unit_select_opens_on_space_the_arrows_move_and_select_commits() {
        let mut form = Form::new();
        form.send(BudgetFormEvent::Focus(BudgetField::Unit));
        let units = form.view().unit.options.clone();
        let chosen = form.view().unit.chosen;

        form.send(BudgetFormEvent::Input(DialogInput::Text(TextEdit::Insert(
            ' ',
        ))));
        assert!(form.view().unit_list.is_open());
        if units.len() > 1 {
            form.send(BudgetFormEvent::Input(DialogInput::SelectNext));
            assert_eq!(form.view().unit.chosen, chosen, "moving only highlights");
        }
        form.send(BudgetFormEvent::Input(DialogInput::Select));

        assert!(!form.view().unit_list.is_open());
        assert!(
            form.router.routed.is_empty(),
            "committing a list is not confirming"
        );
        if units.len() > 1 {
            assert_ne!(form.view().unit.chosen, chosen);
        }
    }

    #[test]
    fn tab_closes_the_unit_list_and_close_list_leaves_the_unit() {
        let mut form = Form::new();
        form.send(BudgetFormEvent::Focus(BudgetField::Unit));
        let chosen = form.view().unit.chosen;
        form.send(BudgetFormEvent::Input(DialogInput::Text(TextEdit::Insert(
            ' ',
        ))));
        form.send(BudgetFormEvent::Select(
            BudgetField::Unit,
            SelectEvent::Dismiss,
        ));
        assert!(!form.view().unit_list.is_open());
        assert_eq!(form.view().unit.chosen, chosen);

        form.send(BudgetFormEvent::Select(
            BudgetField::Unit,
            SelectEvent::Toggle,
        ));
        assert!(form.view().unit_list.is_open());
        form.send(BudgetFormEvent::Input(DialogInput::NextField));
        assert!(!form.view().unit_list.is_open());
        assert_eq!(form.view().focused, BudgetField::Accounts);
    }

    #[test]
    fn space_and_the_arrows_work_the_chips_and_start_from() {
        let mut form = Form::new();
        form.send(BudgetFormEvent::Focus(BudgetField::Accounts));
        let before = form.view().accounts[0].selected;
        form.send(BudgetFormEvent::Input(DialogInput::Text(TextEdit::Insert(
            ' ',
        ))));
        assert_eq!(form.view().accounts[0].selected, !before);
        form.send(BudgetFormEvent::Input(DialogInput::Right));
        assert!(
            form.view().accounts.iter().skip(1).any(|chip| chip.cursor)
                || form.view().accounts.len() == 1
        );

        form.send(BudgetFormEvent::Focus(BudgetField::StartFrom));
        form.send(BudgetFormEvent::Input(DialogInput::Right));
        assert_ne!(
            form.view().start.expect("create").chosen,
            Some(StartChoice::Empty)
        );
        form.send(BudgetFormEvent::Input(DialogInput::Left));
        assert_eq!(
            form.view().start.expect("create").chosen,
            Some(StartChoice::Empty)
        );
    }

    #[test]
    fn a_paste_and_a_selection_replace_edit_the_name_through_text_edits() {
        let mut form = Form::new();
        let text = |edit| BudgetFormEvent::Input(DialogInput::Text(edit));

        form.send(text(TextEdit::Paste("  Trip to Perth\n".into())));
        assert_eq!(form.view().name.text, "Trip to Perth");

        form.send(text(TextEdit::WordLeft { extend: true }));
        form.send(text(TextEdit::Paste("Hobart".into())));
        let name = form.view().name;
        assert_eq!(name.text, "Trip to Hobart");
        assert_eq!(name.caret, 14);

        form.send(BudgetFormEvent::Input(DialogInput::NextField));
        form.send(text(TextEdit::Paste("zz".into())));
        assert_eq!(
            form.view().name.text,
            "Trip to Hobart",
            "another field swallows a paste"
        );
    }
}
