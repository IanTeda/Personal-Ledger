//! Edit budget (9e): one Budget Amount record starting in the chosen month, **Onward** or
//! **Month-only**, with the Rollover on it.
//!
//! - Opened on a budgeted Category the Category is fixed and the fields are prefilled from the
//!   amount the starting month resolves to. Opened from **+ Budget a category** (or `set` on an
//!   unbudgeted row) a picker offers the leaf Expense Categories with no Budget Amount in the
//!   current month, defaulting to the current month, Onward and no Rollover.
//! - Starting offers the current month and the two after it; closed months are never offered.
//! - The summary under the fields is the save run on a copy, so it shows exactly what a save
//!   would write; none while the form is incomplete or the save would be refused.
//! - A confirm raises its own Toast and closes. **Stop budgeting…** hands the page Stop on the same
//!   Category and month.

use bigdecimal::{BigDecimal, RoundingMode, Signed};
use lib_core::{BudgetId, CategoryId, Clock, Money, Period};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextField, decimal_amount};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView};

use super::{EMPTY_CELL, dialog_error_text, money, month_label, period_label};
use crate::interactor::SetAmount;
use crate::protocols::{BudgetCategories, BudgetsOutcome, SharedPorts};
use crate::{
    Budget, PERSONAL_SPENDING_ID, Rollover, Span, applied, msg, total_budgeted, unbudgeted_leaves,
};

/// How many months Starting offers, the current one first.
const START_MONTHS: usize = 3;

const SPANS: [Span; 2] = [Span::MonthOnly, Span::Onward];
const ROLLOVERS: [Rollover; 3] = [Rollover::None, Rollover::CarryUnspent, Rollover::CarryBoth];

/// The fields, in `Tab` order. Category is skipped while it is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitField {
    Category,
    Amount,
    Starting,
    Span,
    Rollover,
}

impl LimitField {
    const ORDER: [LimitField; 5] = [
        Self::Category,
        Self::Amount,
        Self::Starting,
        Self::Span,
        Self::Rollover,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitFormEvent {
    /// A Dialog keymap command or a typed key, meaning what the focused field makes it: `select`
    /// commits an open list and otherwise confirms a valid form; `submit` confirms from any field;
    /// the arrows and `Space` drive the Category and Starting selects, `←`/`→` step Applies to and
    /// Rollover, and the Amount takes digits and one decimal point. The rest swallow text.
    Input(DialogInput),
    /// A click on the Category's or Starting's field (which focuses it), on a row of its open
    /// list, or outside that list. Any other field has no list.
    Select(LimitField, SelectEvent),
    Span(Span),
    Rollover(Rollover),
    /// A click on a field.
    Focus(LimitField),
    /// `Tab`/`Shift-Tab`, wrapping.
    NextField,
    PrevField,
    /// `left`/`right` on a focused segmented control, stopping at either end.
    StepBack,
    StepForward,
    /// `Stop budgeting…`.
    StopBudgeting,
    /// `submit`, `select` where it confirms, and the submit button.
    Confirm,
    Cancel,
}

/// One line of the before/after summary: what it is, the figures and whether they are strong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitPreviewView {
    pub what: String,
    pub figures: String,
    pub strong: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitFormViewModel {
    pub frame: DialogFrame,
    /// The Category picker; `None` while the Category is fixed.
    pub category: Option<SelectView<CategoryId>>,
    /// Shown in place of the picker when every Category is already budgeted.
    pub no_categories: Option<String>,
    pub amount: TextFieldView,
    /// `Enter an amount of 0.00 or more.`, once something unreadable is typed.
    pub amount_error: Option<String>,
    pub starting: SelectView<Period>,
    /// The focused Category or Starting select's list: open, and its highlight.
    pub list: SelectList,
    pub span: SelectView<Span>,
    pub rollover: SelectView<Rollover>,
    pub preview: Vec<LimitPreviewView>,
    pub note: String,
    /// A refused save, shown until the next change.
    pub error: Option<String>,
    /// `Stop budgeting…`, offered while editing a budgeted Category.
    pub stop: Option<String>,
    pub focused: LimitField,
    /// The status line's hints, in the Dialog keymap's chords.
    pub hints: Vec<Hint>,
}

pub struct LimitFormPresenter {
    ports: SharedPorts,
    clock: Clock,
    budget: BudgetId,
    /// The Category being edited; `None` while the picker chooses it.
    fixed: Option<CategoryId>,
    category: Select<CategoryId>,
    /// The unbudgeted leaf Expense Categories by path in tree order, as the Dialog opened.
    categories: Vec<(CategoryId, String)>,
    amount: TextField,
    starting: Select<Period>,
    span: Span,
    rollover: Rollover,
    focused: LimitField,
    error: Option<String>,
    /// The Dialog keymap's chords, which its hints show.
    keys: DialogKeys,
}

/// What a save writes.
struct Draft {
    category: CategoryId,
    month: Period,
    amount: Money,
}

impl LimitFormPresenter {
    /// Edit budget on Category `category` of Budget `budget`, starting in `month` when that is
    /// offered. A Category with no amount this month gets the picker with it preselected (9a's
    /// `set`). `None` when the Budget is archived, or the Category is a parent or can't be
    /// budgeted.
    pub fn edit(
        ports: &SharedPorts,
        clock: Clock,
        budget: BudgetId,
        category: CategoryId,
        month: Period,
        keys: DialogKeys,
    ) -> Option<Self> {
        let found = Self::editable(ports, budget)?;
        let current = Period::of(clock.today().into());
        let mut form = Self::open(ports, clock, &found, keys);
        if applied(found.chain(category), current).is_some() {
            let is_leaf = ports
                .borrow()
                .reads()
                .budget_categories()
                .iter()
                .any(|each| each.id == category && each.is_leaf);
            if !is_leaf {
                return None;
            }
            form.fixed = Some(category);
            form.starting.choose_value(&month);
            let found = applied(found.chain(category), form.month());
            form.amount.set_text(
                found
                    .as_ref()
                    .map(|found| found.amount.0.to_string())
                    .unwrap_or_default(),
            );
            form.rollover = found.map(|found| found.rollover).unwrap_or_default();
            form.focused = LimitField::Amount;
        } else if form.categories.iter().any(|(id, _)| *id == category) {
            form.category.choose_value(&category);
            form.focused = LimitField::Amount;
        } else {
            return None;
        }
        Some(form)
    }

    /// The form with `amount` typed into its amount field as the palette had it, for the form's
    /// own validation to judge: an unreadable one blocks confirm and shows its error.
    #[must_use]
    pub fn with_amount(mut self, amount: &str) -> Self {
        self.amount.set_text(amount);
        self
    }

    /// **+ Budget a category**: Edit budget with its Category picker.
    pub fn picker(
        ports: &SharedPorts,
        clock: Clock,
        budget: BudgetId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let found = Self::editable(ports, budget)?;
        Some(Self::open(ports, clock, &found, keys))
    }

    fn editable(ports: &SharedPorts, budget: BudgetId) -> Option<Budget> {
        ports
            .borrow()
            .budgets()
            .budget(budget)
            .filter(|budget| !budget.is_archived())
    }

    /// The picker's defaults: the current month, Onward and no Rollover.
    fn open(ports: &SharedPorts, clock: Clock, budget: &Budget, keys: DialogKeys) -> Self {
        let current = Period::of(clock.today().into());
        let unbudgeted = unbudgeted_leaves(budget, ports.borrow().reads(), current);
        let categories: Vec<(CategoryId, String)> = ports
            .borrow()
            .reads()
            .budget_categories()
            .into_iter()
            .filter(|category| unbudgeted.contains(&category.id))
            .map(|category| (category.id, category.path))
            .collect();
        let category_options = categories
            .iter()
            .map(|(id, path)| Choice {
                value: *id,
                label: path.clone(),
            })
            .collect();
        let starting_options = std::iter::successors(Some(current), |month| Some(month.next()))
            .take(START_MONTHS)
            .map(|month| Choice {
                value: month,
                label: month_label(month, current),
            })
            .collect();
        Self {
            ports: ports.clone(),
            clock,
            budget: budget.id,
            fixed: None,
            category: Select::new(category_options, None),
            categories,
            amount: TextField::single_line("").accepting(decimal_amount),
            starting: Select::new(starting_options, Some(current)),
            span: Span::Onward,
            rollover: Rollover::None,
            focused: LimitField::Category,
            error: None,
            keys,
        }
    }

    fn is_pick(&self) -> bool {
        self.fixed.is_none()
    }

    fn category_id(&self) -> Option<CategoryId> {
        self.fixed.or(self.category.chosen().copied())
    }

    pub fn focused(&self) -> LimitField {
        self.focused
    }

    /// What `input` means on the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<BudgetsOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField, _) => self.cycle(false),
            (DialogInput::PreviousField, _) => self.cycle(true),
            (DialogInput::Submit, _) => self.submit(router),
            (DialogInput::Left, _) => self.step(false),
            (DialogInput::Right, _) => self.step(true),
            // `select` confirms except where it commits an open list.
            (DialogInput::Select, _)
                if !self.select(self.focused).is_some_and(AnySelect::is_open) =>
            {
                self.submit(router)
            }
            (_, LimitField::Category) => {
                if self.is_pick() {
                    let outcome = self.category.input(input);
                    self.changed(outcome);
                }
            }
            (_, LimitField::Starting) => {
                let outcome = self.starting.input(input);
                self.changed(outcome);
            }
            (DialogInput::Text(edit), LimitField::Amount) => {
                self.amount.edit(edit);
                self.error = None;
            }
            _ => {}
        }
    }

    /// A different Category or month clears the form's refusal.
    fn changed(&mut self, outcome: SelectOutcome) {
        if outcome == SelectOutcome::Changed {
            self.error = None;
        }
    }

    /// The month the amount starts in.
    fn month(&self) -> Period {
        self.starting
            .chosen()
            .copied()
            .unwrap_or_else(|| Period::of(self.clock.today().into()))
    }

    /// The select `field` is, `None` for the amount.
    fn select(&self, field: LimitField) -> Option<&dyn AnySelect> {
        match field {
            LimitField::Category => Some(&self.category),
            LimitField::Starting => Some(&self.starting),
            _ => None,
        }
    }

    /// [`Self::select`] for a write.
    fn select_mut(&mut self, field: LimitField) -> Option<&mut dyn AnySelect> {
        match field {
            LimitField::Category => Some(&mut self.category),
            LimitField::Starting => Some(&mut self.starting),
            _ => None,
        }
    }

    /// A click on `field`'s select. One on its field moves focus there first, committing the
    /// select losing it. A field with no list ignores it.
    fn select_event(&mut self, field: LimitField, event: SelectEvent) {
        let has_list = match field {
            LimitField::Category => self.is_pick() && !self.categories.is_empty(),
            LimitField::Starting => true,
            _ => false,
        };
        if !has_list {
            return;
        }
        if event == SelectEvent::Toggle && self.focused != field {
            self.leave_field();
            self.focused = field;
        }
        if let Some(select) = self.select_mut(field) {
            let outcome = select.event(event);
            self.changed(outcome);
        }
    }

    /// Focus leaves the focused field, committing an open list's highlight.
    fn leave_field(&mut self) {
        let outcome = self.leave_focused();
        self.changed(outcome);
    }

    /// `Tab` / `Shift+Tab`, wrapping, skipping the fixed Category. Leaving a select closes its
    /// list, as a click elsewhere would.
    fn cycle(&mut self, back: bool) {
        self.leave_field();
        let order: Vec<LimitField> = LimitField::ORDER
            .into_iter()
            .filter(|field| *field != LimitField::Category || self.is_pick())
            .collect();
        let at = order.iter().position(|f| *f == self.focused).unwrap_or(0);
        let next = if back {
            (at + order.len() - 1) % order.len()
        } else {
            (at + 1) % order.len()
        };
        self.focused = order[next];
    }

    fn step(&mut self, forward: bool) {
        fn next<T: Copy + PartialEq>(all: &[T], current: T, forward: bool) -> T {
            let at = all.iter().position(|each| *each == current).unwrap_or(0);
            let to = if forward {
                (at + 1).min(all.len() - 1)
            } else {
                at.saturating_sub(1)
            };
            all[to]
        }
        match self.focused {
            LimitField::Span => self.span = next(&SPANS, self.span, forward),
            LimitField::Rollover => self.rollover = next(&ROLLOVERS, self.rollover, forward),
            _ => return,
        }
        self.error = None;
    }

    /// The typed amount to the cent; 0.00 is a real Budget Amount.
    fn amount_money(&self) -> Option<Money> {
        self.amount
            .text()
            .trim()
            .parse::<BigDecimal>()
            .ok()
            .filter(|amount| !amount.is_negative())
            .map(|amount| Money(amount.with_scale_round(2, RoundingMode::HalfUp)))
    }

    fn draft(&self) -> Option<Draft> {
        Some(Draft {
            category: self.category_id()?,
            month: self.month(),
            amount: self.amount_money()?,
        })
    }

    /// Saves the amount through the Interactor, raises the Toast and closes the Dialog; a refusal
    /// stays on the form. A form that can't confirm does nothing.
    fn submit(&mut self, router: &mut dyn DialogRouter<BudgetsOutcome>) {
        let Some(draft) = self.draft() else {
            return;
        };
        let today = self.clock.today();
        let done = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            SetAmount {
                id: self.budget,
                category_id: draft.category,
                month: draft.month,
                span: self.span,
                amount: draft.amount.clone(),
                rollover: Some(self.rollover),
                today: today.into(),
            }
            .run(ports.reads, ports.budgets)
        };
        match done {
            Ok(()) => {
                router.notify(Notice::Changed(msg::budgets_changed_limit(
                    &self.category_name(draft.category),
                )));
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    msg::budgets_toast_limit_saved(&self.category_name(draft.category)),
                ));
                router.close(None);
            }
            Err(refusal) => self.error = Some(dialog_error_text(&refusal)),
        }
    }

    fn category_name(&self, id: CategoryId) -> String {
        self.ports
            .borrow()
            .reads()
            .budget_categories()
            .into_iter()
            .find(|category| category.id == id)
            .map(|category| category.name)
            .unwrap_or_default()
    }

    /// The summary of `draft`: the save run on a copy, so it is `None` when the save would be
    /// refused.
    fn preview(&self, draft: &Draft) -> Option<Vec<LimitPreviewView>> {
        let ports = self.ports.borrow();
        let reads = ports.reads();
        let categories: &dyn BudgetCategories = reads;
        let budget = ports.budgets().budget(self.budget)?;
        let current = Period::of(self.clock.today().into());
        let amount_in = |budget: &Budget, month| {
            applied(budget.chain(draft.category), month).map(|found| found.amount)
        };
        let or_dash = |value: Option<&Money>| value.map_or_else(|| EMPTY_CELL.to_string(), money);
        let mut after = budget.clone();
        after
            .set_amount(
                categories,
                draft.category,
                draft.month,
                self.span,
                draft.amount.clone(),
                Some(self.rollover),
                self.clock.today().into(),
            )
            .ok()?;
        let month = period_label(draft.month);
        let mut lines = Vec::new();
        if draft.month > current {
            lines.push(LimitPreviewView {
                what: period_label(current),
                figures: msg::budgets_limit_preview_unchanged(&or_dash(
                    amount_in(&budget, current).as_ref(),
                )),
                strong: false,
            });
        }
        lines.push(LimitPreviewView {
            what: match self.span {
                Span::Onward => msg::budgets_limit_preview_onward(&month),
                Span::MonthOnly => msg::budgets_limit_preview_month_only(&month),
            },
            figures: msg::budgets_limit_preview_change(
                &or_dash(amount_in(&budget, draft.month).as_ref()),
                &money(&draft.amount),
            ),
            strong: true,
        });
        lines.push(LimitPreviewView {
            what: msg::budgets_limit_preview_total(&month),
            figures: msg::budgets_limit_preview_change(
                &money(&total_budgeted(&budget, categories, draft.month)),
                &money(&total_budgeted(&after, categories, draft.month)),
            ),
            strong: false,
        });
        Some(lines)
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

impl Presenter for LimitFormPresenter {
    type Event = LimitFormEvent;
    type ViewModel = LimitFormViewModel;
    type Router<'r> = dyn DialogRouter<BudgetsOutcome> + 'r;

    fn handle(&mut self, event: LimitFormEvent, router: &mut Self::Router<'_>) {
        match event {
            LimitFormEvent::Input(input) => self.input(input, router),
            LimitFormEvent::Select(field, event) => self.select_event(field, event),
            LimitFormEvent::Span(span) => {
                self.leave_field();
                self.focused = LimitField::Span;
                self.span = span;
                self.error = None;
            }
            LimitFormEvent::Rollover(rollover) => {
                self.leave_field();
                self.focused = LimitField::Rollover;
                self.rollover = rollover;
                self.error = None;
            }
            LimitFormEvent::Focus(field) => {
                self.leave_field();
                if field != LimitField::Category || self.is_pick() {
                    self.focused = field;
                }
            }
            LimitFormEvent::NextField => self.cycle(false),
            LimitFormEvent::PrevField => self.cycle(true),
            LimitFormEvent::StepBack => self.step(false),
            LimitFormEvent::StepForward => self.step(true),
            LimitFormEvent::StopBudgeting => {
                if let Some(category) = self.fixed {
                    router.close(Some(BudgetsOutcome::Stop(category, self.month())));
                }
            }
            LimitFormEvent::Confirm => self.submit(router),
            LimitFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> LimitFormViewModel {
        let draft = self.draft();
        let title = match self.fixed {
            Some(category) => msg::budgets_limit_title(&self.category_name(category)),
            None => msg::budgets_limit_title_new(),
        };
        let pick = self.is_pick();
        let option = |field| self.focused == field;
        LimitFormViewModel {
            frame: DialogFrame {
                title,
                submit: msg::budgets_limit_submit(),
                can_confirm: draft.is_some(),
                destructive: false,
                hints: Vec::new(),
            },
            category: (pick && !self.categories.is_empty()).then(|| {
                self.category.view(
                    msg::budgets_limit_field_category(),
                    option(LimitField::Category),
                )
            }),
            no_categories: (pick && self.categories.is_empty())
                .then(msg::budgets_limit_no_categories),
            amount: self.amount_view(),
            amount_error: (!self.amount.text().trim().is_empty() && self.amount_money().is_none())
                .then(msg::budgets_limit_error_amount),
            starting: self.starting.view(
                msg::budgets_limit_field_starting(),
                option(LimitField::Starting),
            ),
            list: self
                .select(self.focused)
                .map(AnySelect::list)
                .unwrap_or_default(),
            span: SelectView {
                label: msg::budgets_limit_field_span(),
                options: SPANS
                    .into_iter()
                    .map(|span| Choice {
                        value: span,
                        label: match span {
                            Span::MonthOnly => msg::budgets_limit_span_month_only(),
                            Span::Onward => msg::budgets_limit_span_onward(),
                        },
                    })
                    .collect(),
                chosen: Some(self.span),
                focused: option(LimitField::Span),
            },
            rollover: SelectView {
                label: msg::budgets_limit_field_rollover(),
                options: ROLLOVERS
                    .into_iter()
                    .map(|rollover| Choice {
                        value: rollover,
                        label: match rollover {
                            Rollover::None => msg::budgets_limit_rollover_none(),
                            Rollover::CarryUnspent => msg::budgets_limit_rollover_unspent(),
                            Rollover::CarryBoth => msg::budgets_limit_rollover_both(),
                        },
                    })
                    .collect(),
                chosen: Some(self.rollover),
                focused: option(LimitField::Rollover),
            },
            preview: draft
                .as_ref()
                .and_then(|draft| self.preview(draft))
                .unwrap_or_default(),
            note: if self.budget == PERSONAL_SPENDING_ID {
                msg::budgets_limit_note()
            } else {
                msg::budgets_limit_note_other()
            },
            error: self.error.clone(),
            stop: (!pick).then(msg::budgets_limit_stop),
            focused: self.focused,
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for LimitFormPresenter {
    type Outcome = BudgetsOutcome;

    fn input_event(input: DialogInput) -> Self::Event {
        LimitFormEvent::Input(input)
    }

    fn confirm_event() -> Self::Event {
        LimitFormEvent::Confirm
    }

    fn cancel_event() -> Self::Event {
        LimitFormEvent::Cancel
    }

    /// The form would save: an amount, a Category and a month.
    fn can_confirm(&self) -> bool {
        self.draft().is_some()
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        self.select(self.focused)
    }

    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        self.select_mut(self.focused)
    }

    /// The amount, its only text field, while it is focused.
    fn text_field(&self) -> Option<TextFieldView> {
        Some(self.amount_view()).filter(|field| field.focused)
    }
}

impl LimitFormPresenter {
    fn amount_view(&self) -> TextFieldView {
        self.amount.view(
            msg::budgets_limit_field_amount(),
            "0.00".to_string(),
            self.focused == LimitField::Amount,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{RecordingRouter, Routed};
    use crate::presenter::test_support::{sample, today};
    use crate::protocols::BudgetRepository as _;
    use crate::{PERSONAL_SPENDING_ID, cents_money};
    use lib_viper::text_field::TextEdit;

    const GROCERIES: CategoryId = CategoryId::seed(7);

    fn current() -> Period {
        Period::of(today())
    }

    struct Form {
        ports: std::rc::Rc<std::cell::RefCell<crate::fake::InMemoryPorts>>,
        presenter: LimitFormPresenter,
        router: RecordingRouter,
    }

    impl Form {
        fn edit() -> Self {
            let (ports, shared) = sample();
            Self {
                presenter: LimitFormPresenter::edit(
                    &shared,
                    Clock::fixed(today().into()),
                    PERSONAL_SPENDING_ID,
                    GROCERIES,
                    current(),
                    DialogKeys::default(),
                )
                .expect("groceries is budgeted"),
                ports,
                router: RecordingRouter::default(),
            }
        }

        fn picker() -> Self {
            let (ports, shared) = sample();
            // Groceries stops this month, so the picker has a leaf to offer.
            {
                let mut held = ports.borrow_mut();
                crate::interactor::StopBudgeting {
                    id: PERSONAL_SPENDING_ID,
                    category_id: GROCERIES,
                    month: current(),
                    today: today(),
                }
                .run(&held.reads.clone(), &mut held.budgets)
                .expect("groceries is budgeted");
            }
            Self {
                presenter: LimitFormPresenter::picker(
                    &shared,
                    Clock::fixed(today().into()),
                    PERSONAL_SPENDING_ID,
                    DialogKeys::default(),
                )
                .expect("the default takes edits"),
                ports,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: LimitFormEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
        fn type_in(&mut self, field: LimitField, text: &str) {
            self.send(LimitFormEvent::Focus(field));
            for edit in lib_viper::retyped(text) {
                self.send(LimitFormEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn view(&self) -> LimitFormViewModel {
            self.presenter.view_model()
        }
    }

    #[test]
    fn its_text_field_is_the_amount_while_the_amount_is_focused() {
        let mut form = Form::edit();
        let field = form
            .presenter
            .text_field()
            .expect("an edit opens on the amount");
        assert_eq!(field.label, "Amount per month");
        form.send(LimitFormEvent::Input(DialogInput::Text(
            TextEdit::SelectAll,
        )));
        form.send(LimitFormEvent::Input(DialogInput::Text(TextEdit::Paste(
            "12".into(),
        ))));
        assert_eq!(
            form.presenter
                .text_field()
                .map(|field| field.text)
                .as_deref(),
            Some("12")
        );

        form.send(LimitFormEvent::Focus(LimitField::Rollover));
        assert_eq!(form.presenter.text_field(), None);
        form.send(LimitFormEvent::Focus(LimitField::Amount));
        assert!(
            form.presenter
                .text_field()
                .is_some_and(|field| field.focused)
        );
    }

    #[test]
    fn editing_a_budgeted_category_fixes_it_and_prefills_the_amount_it_resolves_to() {
        let form = Form::edit();
        let view = form.view();

        assert_eq!(view.frame.title, "Edit budget — Groceries");
        assert!(view.category.is_none(), "the Category is fixed");
        assert!(!view.amount.text.is_empty());
        assert!(view.frame.can_confirm);
        assert!(view.stop.is_some());
        assert_eq!(view.focused, LimitField::Amount);
        assert_eq!(view.starting.options.len(), 3);
    }

    #[test]
    fn an_amount_typed_in_the_palette_fills_the_amount_field() {
        let mut form = Form::edit();
        form.presenter = form.presenter.with_amount("320.50");
        assert_eq!(form.view().amount.text, "320.50");
        assert_eq!(form.view().amount_error, None);
    }

    #[test]
    fn the_picker_offers_the_unbudgeted_leaves_and_cannot_confirm_until_one_and_an_amount_are_set()
    {
        let mut form = Form::picker();
        let view = form.view();

        assert_eq!(view.frame.title, "Budget a category");
        assert!(!view.frame.can_confirm);
        assert_eq!(view.focused, LimitField::Category);
        let category = view.category.expect("a picker");
        assert!(!category.options.is_empty());

        form.send(LimitFormEvent::Select(
            LimitField::Category,
            SelectEvent::Choose(0),
        ));
        form.type_in(LimitField::Amount, "120");
        assert!(form.view().frame.can_confirm);
        assert!(form.view().stop.is_none(), "nothing to stop yet");
    }

    #[test]
    fn an_unreadable_amount_shows_its_error_and_blocks_confirm() {
        let mut form = Form::edit();

        form.type_in(LimitField::Amount, ".");
        assert_eq!(
            form.view().amount_error.as_deref(),
            Some("Enter an amount of 0.00 or more.")
        );
        assert!(!form.view().frame.can_confirm);

        form.type_in(LimitField::Amount, "-5x");
        assert_eq!(
            form.view().amount.text,
            "5",
            "the whole amount goes through the field's rule"
        );

        form.type_in(LimitField::Amount, "");
        assert_eq!(
            form.view().amount_error,
            None,
            "nothing typed is not an error"
        );
    }

    #[test]
    fn tab_cycles_the_fields_skipping_a_fixed_category() {
        let mut form = Form::edit();
        let mut seen = vec![form.view().focused];
        for _ in 0..4 {
            form.send(LimitFormEvent::NextField);
            seen.push(form.view().focused);
        }

        assert_eq!(
            seen,
            [
                LimitField::Amount,
                LimitField::Starting,
                LimitField::Span,
                LimitField::Rollover,
                LimitField::Amount,
            ]
        );
        form.send(LimitFormEvent::PrevField);
        assert_eq!(form.view().focused, LimitField::Rollover);
    }

    #[test]
    fn left_and_right_step_a_focused_segmented_control_and_stop_at_either_end() {
        let mut form = Form::edit();
        form.send(LimitFormEvent::Focus(LimitField::Rollover));

        form.send(LimitFormEvent::StepForward);
        form.send(LimitFormEvent::StepForward);
        form.send(LimitFormEvent::StepForward);
        assert_eq!(form.view().rollover.chosen, Some(Rollover::CarryBoth));
        form.send(LimitFormEvent::StepBack);
        assert_eq!(form.view().rollover.chosen, Some(Rollover::CarryUnspent));

        form.send(LimitFormEvent::Focus(LimitField::Amount));
        form.send(LimitFormEvent::StepForward);
        assert_eq!(form.view().rollover.chosen, Some(Rollover::CarryUnspent));
    }

    #[test]
    fn the_summary_is_the_save_run_on_a_copy_and_shows_the_current_month_left_alone_for_a_later_start()
     {
        let mut form = Form::edit();
        form.type_in(LimitField::Amount, "700");
        let now = form.view().preview;
        assert_eq!(now.len(), 2, "this month's change and the total");
        assert!(now[0].strong);

        form.send(LimitFormEvent::Select(
            LimitField::Starting,
            SelectEvent::Choose(1),
        ));
        let later = form.view().preview;
        assert_eq!(later.len(), 3, "the current month is left alone");
        assert!(later[0].figures.ends_with("unchanged"));
        assert_eq!(
            form.ports
                .borrow()
                .budgets
                .budget(PERSONAL_SPENDING_ID)
                .map(|budget| applied(budget.chain(GROCERIES), current().next()).is_some()),
            Some(true),
            "the summary wrote nothing"
        );
    }

    #[test]
    fn confirming_writes_the_amount_raises_the_toast_then_closes() {
        let mut form = Form::edit();
        form.type_in(LimitField::Amount, "700.456");

        form.presenter
            .handle(LimitFormEvent::Confirm, &mut form.router);

        assert_eq!(
            form.router.routed,
            [
                Routed::Notice(Notice::Changed("Set the budget for Groceries".into())),
                Routed::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Saved the budget for Groceries".into()
                )),
                Routed::Closed(None),
            ]
        );
        let budget = form
            .ports
            .borrow()
            .budgets
            .budget(PERSONAL_SPENDING_ID)
            .expect("the sample's default");
        assert_eq!(
            applied(budget.chain(GROCERIES), current()).map(|found| found.amount),
            Some(cents_money(70_046)),
            "rounded to the cent"
        );
    }

    #[test]
    fn stop_budgeting_hands_the_page_stop_on_the_category_and_month() {
        let mut form = Form::edit();
        form.send(LimitFormEvent::Select(
            LimitField::Starting,
            SelectEvent::Choose(1),
        ));

        form.send(LimitFormEvent::StopBudgeting);

        assert_eq!(
            form.router.routed,
            [Routed::Closed(Some(BudgetsOutcome::Stop(
                GROCERIES,
                current().next()
            )))]
        );
        let mut picker = Form::picker();
        picker.send(LimitFormEvent::StopBudgeting);
        assert_eq!(picker.router.routed, [], "the picker has nothing to stop");
    }

    #[test]
    fn it_does_not_open_on_a_parent_an_archived_budget_or_a_category_that_cannot_be_budgeted() {
        let (ports, shared) = sample();
        let open = |category| {
            LimitFormPresenter::edit(
                &shared,
                Clock::fixed(today().into()),
                PERSONAL_SPENDING_ID,
                category,
                current(),
                DialogKeys::default(),
            )
        };
        assert!(open(CategoryId::seed(6)).is_none(), "Food is a parent");
        assert!(open(CategoryId::seed(9999)).is_none());

        ports
            .borrow_mut()
            .budgets
            .budgets
            .iter_mut()
            .for_each(|budget| {
                budget.archived_at = Some(today());
            });
        assert!(open(GROCERIES).is_none());
        assert!(
            LimitFormPresenter::picker(
                &shared,
                Clock::fixed(today().into()),
                PERSONAL_SPENDING_ID,
                DialogKeys::default()
            )
            .is_none()
        );
    }

    fn type_into(form: &mut Form, text: &str) {
        for ch in text.chars() {
            form.send(LimitFormEvent::Input(DialogInput::Text(TextEdit::Insert(
                ch,
            ))));
        }
    }

    #[test]
    fn the_amount_takes_digits_and_one_point_and_backspace_takes_one_back() {
        let mut form = Form::edit();
        form.type_in(LimitField::Amount, "");

        type_into(&mut form, "1a2.3.4-");
        assert_eq!(form.view().amount.text, "12.34");
        form.send(LimitFormEvent::Input(DialogInput::Text(
            TextEdit::Backspace,
        )));
        assert_eq!(form.view().amount.text, "12.3");
    }

    #[test]
    fn tab_moves_focus_and_the_arrows_step_the_segmented_controls() {
        let mut form = Form::edit();
        form.send(LimitFormEvent::Input(DialogInput::NextField));
        assert_eq!(form.view().focused, LimitField::Starting);
        form.send(LimitFormEvent::Input(DialogInput::NextField));
        assert_eq!(form.view().focused, LimitField::Span);
        form.send(LimitFormEvent::Input(DialogInput::Right));
        let span = form.view().span.chosen;
        form.send(LimitFormEvent::Input(DialogInput::Left));
        assert_ne!(form.view().span.chosen, span);
        type_into(&mut form, "zz");
        assert_eq!(form.view().span.chosen, Some(Span::MonthOnly));
        form.send(LimitFormEvent::Input(DialogInput::PreviousField));
        assert_eq!(form.view().focused, LimitField::Starting);
    }

    #[test]
    fn space_opens_the_starting_list_the_arrows_move_and_select_commits_it() {
        let mut form = Form::edit();
        form.send(LimitFormEvent::Focus(LimitField::Starting));
        let chosen = form.view().starting.chosen;

        form.send(LimitFormEvent::Input(DialogInput::Text(TextEdit::Insert(
            ' ',
        ))));
        assert!(form.view().list.is_open());
        form.send(LimitFormEvent::Input(DialogInput::SelectNext));
        assert_eq!(
            form.view().starting.chosen,
            chosen,
            "moving only highlights"
        );
        form.send(LimitFormEvent::Input(DialogInput::Select));

        assert!(!form.view().list.is_open());
        assert_ne!(form.view().starting.chosen, chosen);
        assert!(
            form.router.routed.is_empty(),
            "committing a list is not confirming"
        );
    }

    #[test]
    fn select_on_a_closed_field_confirms_a_valid_form_and_submit_confirms_from_a_list() {
        let mut form = Form::edit();
        form.send(LimitFormEvent::Focus(LimitField::Starting));
        form.send(LimitFormEvent::Input(DialogInput::Text(TextEdit::Insert(
            ' ',
        ))));
        form.send(LimitFormEvent::Input(DialogInput::Submit));
        assert!(
            form.router.routed.contains(&Routed::Closed(None)),
            "{:?}",
            form.router.routed
        );

        let mut form = Form::edit();
        form.send(LimitFormEvent::Input(DialogInput::Select));
        assert!(form.router.routed.contains(&Routed::Closed(None)));
    }

    #[test]
    fn the_picker_category_list_opens_by_click_and_a_click_elsewhere_closes_it() {
        let mut form = Form::picker();
        assert_eq!(form.view().focused, LimitField::Category);
        form.send(LimitFormEvent::Select(
            LimitField::Category,
            SelectEvent::Toggle,
        ));
        assert!(form.view().list.is_open());
        form.send(LimitFormEvent::Input(DialogInput::SelectNext));
        form.send(LimitFormEvent::Input(DialogInput::Select));
        assert!(form.view().category.expect("picker").chosen.is_some());

        form.send(LimitFormEvent::Select(
            LimitField::Starting,
            SelectEvent::Toggle,
        ));
        assert!(form.view().list.is_open());
        assert_eq!(form.view().focused, LimitField::Starting);
        form.send(LimitFormEvent::Focus(LimitField::Amount));
        assert!(!form.view().list.is_open());

        form.send(LimitFormEvent::Select(
            LimitField::Starting,
            SelectEvent::Toggle,
        ));
        form.send(LimitFormEvent::Select(
            LimitField::Starting,
            SelectEvent::Dismiss,
        ));
        assert!(!form.view().list.is_open());
    }

    #[test]
    fn a_paste_keeps_only_what_the_amount_accepts_and_a_selection_replace_edits_it() {
        let mut form = Form::edit();
        let text = |edit| LimitFormEvent::Input(DialogInput::Text(edit));
        form.type_in(LimitField::Amount, "");

        form.send(text(TextEdit::Paste("1,234.5x".into())));
        assert_eq!(form.view().amount.text, "1234.5");

        form.send(text(TextEdit::Paste("6.7".into())));
        assert_eq!(
            form.view().amount.text,
            "1234.567",
            "a paste drops a second point and keeps the rest"
        );

        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste("1.2.3".into())));
        let amount = form.view().amount;
        assert_eq!(amount.text, "1.23");
        assert_eq!(
            (amount.caret, amount.anchor),
            (4, 4),
            "the caret after the paste"
        );

        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste(" 70 ".into())));
        let amount = form.view().amount;
        assert_eq!(amount.text, "70");
        assert_eq!(amount.caret, 2);
    }
}
