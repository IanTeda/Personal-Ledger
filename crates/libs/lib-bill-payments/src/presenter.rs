//! The Pay Dialog (8d), the Desktop Bills Surface map's settlement decision (#368):
//!
//! - Two panels behind one segmented switch: **Pay it directly** (Amount prefilled from the Bill
//!   Plan, Date defaulting to today) and **Match existing transaction** (the entry's Match
//!   candidates, then a "None of these" row that switches to the other panel). Switching keeps
//!   both panels' state.
//! - The Dialog opens on Match when there is any candidate, and on Pay it directly otherwise. The
//!   Match list pre-selects only a Payee match (`lib_bills::preselected_candidate`); with nothing
//!   chosen, confirm is refused.
//! - Pay it directly runs this module's [`PayBill`]; Match runs `lib-bills`' `MatchBill`. A refusal
//!   shows under the panel until the next event.
//!
//! The candidates and every name the Dialog shows are read when it opens: it is modal, so nothing
//! changes them under it.

use chrono::{Duration, NaiveDate};
use lib_bills::interactor::MatchBill;
use lib_bills::presenter::money;
use lib_bills::{EntryId, MATCH_WINDOW_DAYS, PayRequest, SharedPorts, SplitRef};
use lib_core::{Clock, DateStyle, Money};
use lib_locale::format::{
    AmountStyle, DateInputError, format_amount, format_date_input, format_month_day,
    optional_date_message, parse_optional_date, parse_positive_amount, upper,
};
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField, decimal_amount};
use lib_viper::view::{Choice, DialogFrame, Hint, TextFieldView};

use crate::Error;
use crate::interactor::PayBill;
use crate::msg;
use crate::protocols::{PayOutcome, SharedPayments};

/// The two settlement paths, in the switch's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayMode {
    /// Pay it directly: create a Transaction from the Bill Plan and Match it.
    Direct,
    /// Match existing transaction.
    Match,
}

/// Pay it directly's text fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayField {
    Amount,
    Date,
}

/// A row of the Match list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchChoice {
    Candidate(usize),
    /// "None of these — pay it directly instead".
    NoneOfThese,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayEvent {
    /// A click on a switch segment.
    Mode(PayMode),
    /// A Dialog keymap command or a typed key, meaning what the panel makes it: `←`/`→` switch
    /// panel, except on Pay it directly, where they move the focused field's caret and switch only
    /// at its edge with nothing selected (#1490); on Match `j`/`k` and `select_next`/
    /// `select_previous` step the Match list ("None of these" last, stopping at either end, and
    /// with nothing chosen yet landing on the first row) and typing does nothing; on Pay it
    /// directly typing edits the focused field and `next_field` moves to the other. `select`
    /// confirms once the panel would, and on "None of these" switches to Pay it directly instead;
    /// `submit` confirms only while the panel would.
    Input(DialogInput),
    /// A click on a Match row; "None of these" switches to Pay it directly at once.
    Choose(MatchChoice),
    /// A click on a text field.
    Focus(PayField),
    /// Pays or Matches from the active panel. On "None of these" it switches to Pay it directly
    /// instead, as a click on that row does.
    Confirm,
    Cancel,
}

/// One Match candidate, worded: "Telstra · 21 Sep · −79.99", and its Account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateLine {
    pub summary: String,
    pub account: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayViewModel {
    pub frame: DialogFrame,
    /// The switch's segments, in order.
    pub modes: Vec<Choice<PayMode>>,
    pub mode: PayMode,
    /// The Match list's heading.
    pub candidates_heading: String,
    pub candidates: Vec<CandidateLine>,
    /// Shown in place of the candidates when there are none.
    pub no_candidates: Option<String>,
    pub none_of_these: String,
    /// The Match list's chosen row.
    pub choice: Option<MatchChoice>,
    pub match_notice: String,
    pub amount: TextFieldView,
    pub amount_error: Option<String>,
    pub date: TextFieldView,
    pub date_error: Option<String>,
    /// The Plan's Category, Payee and Account, read-only on Pay it directly.
    pub chips: Vec<String>,
    pub direct_notice: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// The status line's hints, in the Dialog keymap's chords.
    pub hints: Vec<Hint>,
}

/// What the Dialog shows that it reads once, when it opens.
struct Opened {
    title: String,
    /// The Bill Plan's name, which History calls the payment by.
    plan_name: String,
    candidates: Vec<CandidateLine>,
    match_notice: String,
    chips: Vec<String>,
}

pub struct PayPresenter {
    bills: SharedPorts,
    payments: SharedPayments,
    entry: EntryId,
    candidates: Vec<SplitRef>,
    opened: Opened,
    mode: PayMode,
    choice: Option<MatchChoice>,
    focused: PayField,
    amount: TextField,
    date: TextField,
    refusal: Option<String>,
    /// What the Date field defaults to and is judged on.
    clock: Clock,
    date_style: Option<DateStyle>,
    /// The Dialog keymap's chords, which its hints show.
    keys: DialogKeys,
}

impl PayPresenter {
    /// The Dialog on `request`'s entry, or `None` when its Plan is gone. `keys` are the Dialog
    /// keymap's chords, which its hints show.
    pub fn new(
        bills: SharedPorts,
        payments: SharedPayments,
        request: PayRequest,
        clock: Clock,
        date_style: Option<DateStyle>,
        keys: DialogKeys,
    ) -> Option<Self> {
        let PayRequest {
            entry,
            candidates,
            preselected,
        } = request;
        let (opened, planned_amount) = {
            let ports = bills.borrow();
            let plan = ports.bills().bill_plan(entry.plan_id)?;
            let accounts = ports.accounts().bill_accounts();
            let payees = ports.payees().bill_payees();
            let account_name = |id| {
                accounts
                    .iter()
                    .find(|account| account.id == id)
                    .map(|account| account.name.clone())
                    .unwrap_or_default()
            };
            let payee_name = |id| {
                payees
                    .iter()
                    .find(|payee| Some(payee.id) == id)
                    .map(|payee| payee.name.clone())
            };
            let reach = Duration::days(MATCH_WINDOW_DAYS);
            let nearby = ports
                .transactions()
                .bill_splits_between(entry.due - reach, entry.due + reach);
            let lines = candidates
                .iter()
                .map(|split_ref| {
                    let Some(split) = lib_bills::split_of(&nearby, *split_ref) else {
                        return CandidateLine {
                            summary: String::new(),
                            account: String::new(),
                        };
                    };
                    let payee = payee_name(split.payee_id)
                        .or_else(|| split.description.clone())
                        .unwrap_or_default();
                    CandidateLine {
                        summary: msg::bill_payments_pay_candidate(
                            &payee,
                            &format_month_day(split.date.into()),
                            &format_amount(&split.amount, AmountStyle::own().with_plus()).text,
                        ),
                        account: account_name(split.account_id),
                    }
                })
                .collect();
            let category =
                lib_bills::category_path(&ports.categories().bill_categories(), plan.category_id)
                    .unwrap_or_default();
            let opened = Opened {
                title: msg::bill_payments_pay_title(
                    &plan.name,
                    &format_month_day(entry.due.into()),
                ),
                plan_name: plan.name.clone(),
                candidates: lines,
                match_notice: msg::bill_payments_pay_match_notice(&money(
                    &*ports,
                    &plan.planned_amount,
                    plan.unit,
                )),
                chips: vec![
                    category,
                    payee_name(plan.payee_id).unwrap_or_else(msg::bill_payments_pay_no_payee),
                    account_name(plan.account_id),
                ],
            };
            (opened, plan.planned_amount)
        };
        let choice = preselected
            .and_then(|split| candidates.iter().position(|c| *c == split))
            .map(MatchChoice::Candidate);
        Some(Self {
            bills,
            payments,
            entry,
            mode: if candidates.is_empty() {
                PayMode::Direct
            } else {
                PayMode::Match
            },
            candidates,
            opened,
            choice,
            focused: PayField::Amount,
            amount: TextField::single_line(planned_amount.0.to_string()).accepting(decimal_amount),
            date: TextField::single_line(format_date_input(clock.today(), date_style)),
            refusal: None,
            clock,
            date_style,
            keys,
        })
    }

    /// What `input` means on the active panel.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<PayOutcome>) {
        match (self.mode, input) {
            // On Pay it directly, ← at the start of the focused field and → at its end, with
            // nothing selected, switch to Match; anywhere else they move the caret (#1490).
            (PayMode::Direct, DialogInput::Text(TextEdit::Left { extend: false }))
                if self.focused_at_edge(false) =>
            {
                self.mode = PayMode::Match;
            }
            (PayMode::Direct, DialogInput::Text(TextEdit::Right { extend: false }))
                if self.focused_at_edge(true) =>
            {
                self.mode = PayMode::Match;
            }
            (PayMode::Match, DialogInput::Left | DialogInput::Right) => {
                self.mode = PayMode::Direct;
            }
            (_, DialogInput::Select) => self.confirm(router),
            (_, DialogInput::Submit) => {
                if self.can_confirm() {
                    self.confirm(router);
                }
            }
            (PayMode::Match, DialogInput::SelectNext) => self.step_choice(true),
            (PayMode::Match, DialogInput::SelectPrevious) => self.step_choice(false),
            (PayMode::Direct, DialogInput::NextField | DialogInput::PreviousField) => {
                self.focused = match self.focused {
                    PayField::Amount => PayField::Date,
                    PayField::Date => PayField::Amount,
                };
            }
            (PayMode::Direct, DialogInput::Text(edit)) => {
                self.focused_text().edit(edit);
            }
            // Match takes no typing, and the rest move nothing on either panel.
            _ => {}
        }
    }

    /// Whether the focused field's caret is at its start (`at_end` false) or end, with nothing
    /// selected. The view reads the caret as drawn, which for these plain fields is the byte
    /// offset the model holds.
    fn focused_at_edge(&self, at_end: bool) -> bool {
        let field = match self.focused {
            PayField::Amount => &self.amount,
            PayField::Date => &self.date,
        };
        let view = field.view(String::new(), String::new(), false);
        view.caret == view.anchor
            && if at_end {
                view.caret == view.text.len()
            } else {
                view.caret == 0
            }
    }

    /// The text the focused field types into.
    fn focused_text(&mut self) -> &mut TextField {
        match self.focused {
            PayField::Amount => &mut self.amount,
            PayField::Date => &mut self.date,
        }
    }

    fn step_choice(&mut self, forward: bool) {
        let last = self.candidates.len();
        let next = match self.choice {
            None => 0,
            Some(MatchChoice::Candidate(index)) if forward => (index + 1).min(last),
            Some(MatchChoice::Candidate(index)) => index.saturating_sub(1),
            Some(MatchChoice::NoneOfThese) if forward => last,
            Some(MatchChoice::NoneOfThese) => last.saturating_sub(1),
        };
        self.choice = Some(if next >= last {
            MatchChoice::NoneOfThese
        } else {
            MatchChoice::Candidate(next)
        });
    }

    fn choose(&mut self, choice: MatchChoice) {
        self.choice = Some(choice);
        if choice == MatchChoice::NoneOfThese {
            self.mode = PayMode::Direct;
        }
    }

    fn confirm(&mut self, router: &mut dyn DialogRouter<PayOutcome>) {
        let landed = match self.mode {
            PayMode::Direct => {
                let (Some(amount), Ok(Some(date))) = (self.amount_money(), self.parse_date())
                else {
                    return;
                };
                PayBill {
                    entry: self.entry,
                    amount,
                    date,
                }
                .run(&mut *self.payments.borrow_mut())
                .map(PayOutcome::Paid)
            }
            PayMode::Match => match self.choice {
                Some(MatchChoice::NoneOfThese) => {
                    self.mode = PayMode::Direct;
                    return;
                }
                Some(MatchChoice::Candidate(index)) => {
                    let Some(split) = self.candidates.get(index).copied() else {
                        return;
                    };
                    let mut ports = self.bills.borrow_mut();
                    let ports = ports.split_mut();
                    MatchBill {
                        entry: self.entry,
                        split,
                    }
                    .run(
                        ports.bills,
                        ports.transactions,
                        ports.accounts,
                        ports.categories,
                    )
                    .map(|()| PayOutcome::Matched)
                    .map_err(Error::from)
                }
                None => return,
            },
        };
        match landed {
            Ok(outcome) => {
                let name = &self.opened.plan_name;
                router.notify(Notice::Changed(match outcome {
                    PayOutcome::Paid(_) => msg::bill_payments_changed_paid(name),
                    PayOutcome::Matched => msg::bill_payments_changed_matched(name),
                }));
                router.close(Some(outcome));
            }
            Err(refusal) => self.refusal = Some(refusal_text(&refusal)),
        }
    }

    fn amount_money(&self) -> Option<Money> {
        parse_positive_amount(self.amount.text())
    }

    /// The typed Date: `None` for empty, the date otherwise. Day-and-month alone takes today's
    /// year.
    fn parse_date(&self) -> Result<Option<NaiveDate>, DateInputError> {
        parse_optional_date(self.date.text(), self.clock.today(), self.date_style)
            .map(|day| day.map(NaiveDate::from))
    }

    /// The Message under the Date for a refused parse.
    fn date_message(&self, error: &DateInputError) -> String {
        optional_date_message(error, self.clock.today(), self.date_style)
    }

    /// The status line's hints: `←`/`→` switch panel, on Pay it directly from the field's edge.
    fn hints(&self) -> Vec<Hint> {
        vec![
            self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
            self.keys
                .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
            Hint::new(self.keys.list_step(), lib_locale::msg::dialog_hint_choose()),
            Hint::new(
                "\u{2190}/\u{2192}",
                msg::bill_payments_pay_hint_switch_panel(),
            ),
        ]
    }
}

/// A refused confirm. The panel's own checks catch a bad amount first, so what's left is an entry
/// settled, superseded or gone under the Dialog, or a candidate no longer one.
fn refusal_text(refusal: &Error) -> String {
    match refusal {
        Error::AmountNotPositive => msg::bill_payments_pay_error_amount(),
        Error::Bills(
            lib_bills::Error::EntryNotFound
            | lib_bills::Error::EntryNotOpen
            | lib_bills::Error::PlanNotFound
            | lib_bills::Error::NotACandidate,
        ) => msg::bill_payments_pay_error_gone(),
        Error::Bills(
            error @ (lib_bills::Error::NameRequired
            | lib_bills::Error::CategoryNotExpenseLeaf
            | lib_bills::Error::AccountRequired
            | lib_bills::Error::UnitMismatch
            | lib_bills::Error::UnitLocked(_)
            | lib_bills::Error::AmountNotPositive
            | lib_bills::Error::EndsBeforeFirstDue
            | lib_bills::Error::EndsOnForOneShot
            | lib_bills::Error::NotPaid
            | lib_bills::Error::NotSkipped),
        ) => {
            debug_assert!(false, "a Pay refused with {error:?}");
            tracing::error!(error = ?error, "a Pay was refused with an error it never returns");
            msg::bill_payments_pay_error_gone()
        }
    }
}

impl Presenter for PayPresenter {
    type Event = PayEvent;
    type ViewModel = PayViewModel;
    type Router<'r> = dyn DialogRouter<PayOutcome> + 'r;

    /// Any event clears a refused confirm; Confirm sets it again if it is refused once more.
    fn handle(&mut self, event: PayEvent, router: &mut Self::Router<'_>) {
        self.refusal = None;
        match event {
            PayEvent::Input(input) => self.input(input, router),
            PayEvent::Mode(mode) => self.mode = mode,
            PayEvent::Choose(choice) => self.choose(choice),
            PayEvent::Focus(field) => self.focused = field,
            PayEvent::Confirm => self.confirm(router),
            PayEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> PayViewModel {
        let direct = self.mode == PayMode::Direct;
        PayViewModel {
            frame: DialogFrame {
                title: self.opened.title.clone(),
                submit: if direct {
                    msg::bill_payments_pay_submit_direct()
                } else {
                    msg::bill_payments_pay_submit_match()
                },
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            modes: vec![
                Choice {
                    value: PayMode::Direct,
                    label: msg::bill_payments_pay_mode_direct(),
                },
                Choice {
                    value: PayMode::Match,
                    label: msg::bill_payments_pay_mode_match(),
                },
            ],
            mode: self.mode,
            candidates_heading: upper(&msg::bill_payments_pay_candidates()),
            candidates: self.opened.candidates.clone(),
            no_candidates: self
                .candidates
                .is_empty()
                .then(msg::bill_payments_pay_no_candidates),
            none_of_these: msg::bill_payments_pay_none_of_these(),
            choice: self.choice,
            match_notice: self.opened.match_notice.clone(),
            amount: self.text_view(PayField::Amount),
            amount_error: (!self.amount.text().trim().is_empty() && self.amount_money().is_none())
                .then(msg::bill_payments_pay_error_amount),
            date: self.text_view(PayField::Date),
            date_error: self.parse_date().err().map(|e| self.date_message(&e)),
            chips: self.opened.chips.clone(),
            direct_notice: msg::bill_payments_pay_direct_notice(),
            refusal: self.refusal.clone(),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for PayPresenter {
    type Outcome = PayOutcome;

    fn input_event(input: DialogInput) -> PayEvent {
        PayEvent::Input(input)
    }

    fn confirm_event() -> PayEvent {
        PayEvent::Confirm
    }

    fn cancel_event() -> PayEvent {
        PayEvent::Cancel
    }

    /// Whether confirm would pay or match from the active panel: Pay it directly needs a positive
    /// amount and a date, Match a chosen candidate.
    fn can_confirm(&self) -> bool {
        match self.mode {
            PayMode::Direct => {
                self.amount_money().is_some() && matches!(self.parse_date(), Ok(Some(_)))
            }
            PayMode::Match => matches!(self.choice, Some(MatchChoice::Candidate(_))),
        }
    }

    /// Whether the Dialog steps a list right now (the Match panel's), so the Dialog keymap's list step (`j`/`k` by
    /// default) reaches it as a select step rather than typing.
    fn steps_list(&self) -> bool {
        self.mode == PayMode::Match
    }

    /// The focused field, which Pay it directly alone types into.
    fn text_field(&self) -> Option<TextFieldView> {
        (self.mode == PayMode::Direct).then(|| self.text_view(self.focused))
    }
}

impl PayPresenter {
    /// `field` as drawn, focused only on Pay it directly.
    fn text_view(&self, field: PayField) -> TextFieldView {
        let (label, text, placeholder) = match field {
            PayField::Amount => (
                msg::bill_payments_pay_field_amount(),
                &self.amount,
                msg::bill_payments_pay_amount_placeholder(),
            ),
            PayField::Date => (
                msg::bill_payments_pay_field_date(),
                &self.date,
                lib_locale::msg::date_word_today(),
            ),
        };
        let focused = self.mode == PayMode::Direct && self.focused == field;
        text.view(label, placeholder, focused)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_bills::fake::InMemoryPorts;
    use lib_bills::interactor::{MatchCandidates, SkipBill};
    use lib_bills::{BillsPorts as _, Resolution, entry};

    use super::*;
    use crate::fake::{PortsPayments, RecordingRouter};
    use crate::interactor::test_support::{date, entry_of, sample, today};

    /// The Dialog on the sample's Telstra Internet entry due on the 22nd, which has Match
    /// candidates and a Payee match to pre-select.
    struct Dialog {
        ports: Rc<RefCell<InMemoryPorts>>,
        entry: EntryId,
        presenter: PayPresenter,
        router: RecordingRouter,
    }

    impl Dialog {
        fn open() -> Self {
            Self::open_with(|request| request)
        }

        /// The Dialog on a request `change` has altered, e.g. to offer no candidates.
        fn open_with(change: impl FnOnce(PayRequest) -> PayRequest) -> Self {
            lib_locale::init_with_layers("en-US", &[msg::LAYER]);
            let ports = sample();
            let entry = entry_of(&ports, "Telstra Internet", date(2026, 9, 22));
            let (candidates, preselected) = {
                let ports = ports.borrow();
                MatchCandidates { entry }.run(
                    ports.bills(),
                    ports.transactions(),
                    ports.accounts(),
                    ports.categories(),
                )
            };
            let shared: SharedPorts = ports.clone();
            let request = change(PayRequest {
                entry,
                candidates,
                preselected,
            });
            let presenter = PayPresenter::new(
                shared,
                PortsPayments::shared(&ports),
                request,
                Clock::fixed(today().into()),
                None,
                DialogKeys::default(),
            )
            .expect("the Plan is there");
            Self {
                ports,
                entry,
                presenter,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: PayEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
        fn type_in(&mut self, field: PayField, text: &str) {
            self.send(PayEvent::Focus(field));
            for edit in lib_viper::retyped(text) {
                self.send(PayEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn view(&self) -> PayViewModel {
            self.presenter.view_model()
        }

        fn resolution(&self) -> Option<Resolution> {
            entry(&self.ports.borrow().bills.entries, self.entry).map(|e| e.resolution.clone())
        }
    }

    fn no_candidates(request: PayRequest) -> PayRequest {
        PayRequest {
            candidates: Vec::new(),
            preselected: None,
            ..request
        }
    }

    fn nothing_preselected(request: PayRequest) -> PayRequest {
        PayRequest {
            preselected: None,
            ..request
        }
    }

    #[test]
    fn opens_on_match_with_the_payee_match_preselected_and_worded() {
        let dialog = Dialog::open();
        let view = dialog.view();

        assert_eq!(view.mode, PayMode::Match);
        assert_eq!(view.choice, Some(MatchChoice::Candidate(0)));
        assert!(view.frame.can_confirm);
        assert_eq!(view.frame.title, "Pay \u{2014} Telstra Internet, Sep 22");
        assert_eq!(view.frame.submit, "Match & mark paid");
        assert_eq!(
            view.modes
                .iter()
                .map(|mode| mode.label.as_str())
                .collect::<Vec<_>>(),
            ["Pay it directly", "Match existing transaction"]
        );
        assert_eq!(view.candidates_heading, "UNMATCHED TRANSACTIONS");
        assert!(
            view.candidates[0].summary.starts_with("Telstra \u{b7} "),
            "{}",
            view.candidates[0].summary
        );
        assert!(!view.candidates[0].account.is_empty());
        assert_eq!(view.no_candidates, None);
        assert_eq!(
            view.none_of_these,
            "None of these \u{2014} pay it directly instead"
        );
        assert!(
            view.match_notice.contains("the plan's 89.00 estimate"),
            "{}",
            view.match_notice
        );
    }

    #[test]
    fn opens_on_pay_it_directly_with_no_candidates_and_prefills_the_plan() {
        let dialog = Dialog::open_with(no_candidates);
        let view = dialog.view();

        assert_eq!(view.mode, PayMode::Direct);
        assert_eq!(view.frame.submit, "Create transaction & mark paid");
        assert_eq!(
            view.no_candidates.as_deref(),
            Some("No unmatched expense within 14 days of the due date.")
        );
        assert_eq!(view.amount.text, "89.00");
        assert!(view.amount.focused);
        assert_eq!(view.amount.label, "Amount");
        assert_eq!(view.date.text, format_date_input(today().into(), None));
        assert_eq!(view.date.label, "Date");
        assert_eq!(view.chips.len(), 3);
        assert!(view.chips[1].contains("Telstra"), "{:?}", view.chips);
        assert!(view.frame.can_confirm);
    }

    #[test]
    fn nothing_chosen_refuses_confirm_until_a_step_and_the_steps_stop_at_either_end() {
        let mut dialog = Dialog::open_with(nothing_preselected);
        let rows = dialog.view().candidates.len();
        assert_eq!(dialog.view().choice, None);
        assert!(!dialog.view().frame.can_confirm);

        dialog.send(PayEvent::Confirm);
        assert!(dialog.router.closed.is_empty());

        dialog.send(PayEvent::Input(DialogInput::SelectPrevious));
        assert_eq!(dialog.view().choice, Some(MatchChoice::Candidate(0)));
        dialog.send(PayEvent::Input(DialogInput::SelectPrevious));
        assert_eq!(dialog.view().choice, Some(MatchChoice::Candidate(0)));
        for _ in 0..=rows {
            dialog.send(PayEvent::Input(DialogInput::SelectNext));
        }
        assert_eq!(dialog.view().choice, Some(MatchChoice::NoneOfThese));
        assert!(!dialog.view().frame.can_confirm);
        dialog.send(PayEvent::Input(DialogInput::SelectPrevious));
        assert_eq!(dialog.view().choice, Some(MatchChoice::Candidate(rows - 1)));
    }

    #[test]
    fn none_of_these_switches_to_pay_it_directly_by_click_or_confirm() {
        let mut dialog = Dialog::open();
        dialog.send(PayEvent::Choose(MatchChoice::NoneOfThese));
        assert_eq!(dialog.view().mode, PayMode::Direct);

        caret_to_start(&mut dialog);
        dialog.send(left());
        assert_eq!(dialog.view().mode, PayMode::Match);
        assert_eq!(dialog.view().choice, Some(MatchChoice::NoneOfThese));
        dialog.send(PayEvent::Confirm);
        assert_eq!(dialog.view().mode, PayMode::Direct);
        assert!(dialog.router.closed.is_empty(), "switching closes nothing");
    }

    #[test]
    fn its_text_field_is_the_focused_field_of_pay_it_directly_only() {
        let mut dialog = Dialog::open();
        let label = |dialog: &Dialog| dialog.presenter.text_field().map(|field| field.label);
        assert_eq!(label(&dialog), None, "Match types into nothing");

        dialog.send(PayEvent::Mode(PayMode::Direct));
        dialog.type_in(PayField::Amount, "12.50");
        let field = dialog
            .presenter
            .text_field()
            .expect("the amount is focused");
        assert_eq!(
            (field.label.as_str(), field.text.as_str()),
            ("Amount", "12.50")
        );
        assert!(field.focused);
        dialog.send(PayEvent::Input(DialogInput::NextField));
        assert_eq!(label(&dialog).as_deref(), Some("Date"));
        dialog.send(PayEvent::Mode(PayMode::Match));
        assert_eq!(label(&dialog), None);
    }

    #[test]
    fn switching_keeps_both_panels_state() {
        let mut dialog = Dialog::open();
        dialog.send(PayEvent::Input(DialogInput::SelectNext));
        let chosen = dialog.view().choice;
        dialog.send(PayEvent::Mode(PayMode::Direct));
        dialog.type_in(PayField::Amount, "12.50");
        dialog.send(PayEvent::Input(DialogInput::NextField));

        dialog.send(PayEvent::Mode(PayMode::Match));
        let view = dialog.view();
        assert_eq!(view.choice, chosen);
        assert!(
            !view.amount.focused && !view.date.focused,
            "Match has no text field"
        );
        dialog.send(PayEvent::Input(DialogInput::Left));
        let view = dialog.view();
        assert_eq!(view.amount.text, "12.50");
        assert!(view.date.focused);
    }

    #[test]
    fn the_amount_keeps_a_decimal_and_refuses_zero_and_the_date_must_parse() {
        let mut dialog = Dialog::open_with(no_candidates);

        dialog.type_in(PayField::Amount, "1x2.5.");
        assert_eq!(dialog.view().amount.text, "12.5");
        dialog.type_in(PayField::Amount, "0");
        let view = dialog.view();
        assert_eq!(
            view.amount_error.as_deref(),
            Some("Enter an amount greater than zero.")
        );
        assert!(!view.frame.can_confirm);
        dialog.type_in(PayField::Amount, "");
        assert_eq!(
            dialog.view().amount_error,
            None,
            "a blank amount shows no error"
        );
        assert!(!dialog.view().frame.can_confirm);

        dialog.type_in(PayField::Amount, "10");
        dialog.send(PayEvent::Focus(PayField::Date));
        dialog.type_in(PayField::Date, "not a date");
        let view = dialog.view();
        assert!(view.date_error.is_some());
        assert!(!view.frame.can_confirm);
        dialog.send(PayEvent::Confirm);
        assert!(dialog.router.closed.is_empty());
    }

    #[test]
    fn confirming_pay_it_directly_pays_the_entry_and_closes() {
        let mut dialog = Dialog::open_with(no_candidates);
        dialog.type_in(PayField::Amount, "42.50");

        dialog.send(PayEvent::Confirm);

        let Some(Some(PayOutcome::Paid(id))) = dialog.router.closed.first().copied() else {
            panic!("closed Paid: {:?}", dialog.router.closed);
        };
        assert_eq!(
            dialog.resolution(),
            Some(Resolution::Paid(SplitRef {
                transaction_id: id,
                split_index: 0,
            }))
        );
        let ports = dialog.ports.borrow();
        let paid: Vec<_> = ports
            .reads
            .splits
            .iter()
            .filter(|s| s.split.transaction_id == id)
            .collect();
        let [paid] = paid.as_slice() else {
            panic!("the Transaction is booked with one Split: {paid:?}");
        };
        assert_eq!(paid.amount, Money("-42.50".parse().expect("a decimal")));
    }

    #[test]
    fn confirming_match_matches_the_chosen_candidate_and_closes() {
        let mut dialog = Dialog::open();
        let splits = dialog.ports.borrow().reads.splits.len();

        dialog.send(PayEvent::Confirm);

        assert_eq!(dialog.router.closed, [Some(PayOutcome::Matched)]);
        assert!(matches!(dialog.resolution(), Some(Resolution::Paid(_))));
        assert_eq!(
            dialog.ports.borrow().reads.splits.len(),
            splits,
            "a Match books no Transaction"
        );
    }

    #[test]
    fn an_entry_settled_underneath_is_refused_on_either_panel_until_the_next_event() {
        let mut dialog = Dialog::open();
        SkipBill {
            entry: dialog.entry,
        }
        .run(&mut dialog.ports.borrow_mut().bills)
        .expect("an open entry");

        dialog.send(PayEvent::Confirm);
        assert_eq!(
            dialog.view().refusal.as_deref(),
            Some("This bill can no longer be paid.")
        );
        assert!(dialog.router.closed.is_empty());

        dialog.send(PayEvent::Input(DialogInput::Left));
        assert_eq!(dialog.view().refusal, None);
        dialog.send(PayEvent::Confirm);
        assert_eq!(
            dialog.view().refusal.as_deref(),
            Some("This bill can no longer be paid.")
        );
        assert!(dialog.router.closed.is_empty());
    }

    #[test]
    fn cancel_closes_without_paying() {
        let mut dialog = Dialog::open();
        let before = dialog.resolution();

        dialog.send(PayEvent::Cancel);

        assert_eq!(dialog.router.closed, [None]);
        assert_eq!(dialog.resolution(), before);
    }

    #[test]
    fn a_plan_gone_opens_no_dialog() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        let ports = sample();
        let shared: SharedPorts = ports.clone();
        let request = PayRequest {
            entry: EntryId {
                plan_id: lib_core::BillPlanId::seed(9_999),
                due: today(),
            },
            candidates: Vec::new(),
            preselected: None,
        };

        assert!(
            PayPresenter::new(
                shared,
                PortsPayments::shared(&ports),
                request,
                Clock::fixed(today().into()),
                None,
                DialogKeys::default(),
            )
            .is_none()
        );
    }

    /// A `←` as the Desktop's focused text field sends it: the caret edit, not the panel's input.
    fn left() -> PayEvent {
        PayEvent::Input(DialogInput::Text(TextEdit::Left { extend: false }))
    }

    fn right() -> PayEvent {
        PayEvent::Input(DialogInput::Text(TextEdit::Right { extend: false }))
    }

    /// Moves the focused field's caret to its start, as Home does.
    fn caret_to_start(dialog: &mut Dialog) {
        dialog.send(PayEvent::Input(DialogInput::Text(TextEdit::TextStart {
            extend: false,
        })));
    }

    #[test]
    fn on_pay_it_directly_the_arrows_switch_panel_only_at_the_fields_edge() {
        let mut dialog = Dialog::open_with(no_candidates);
        let text = |edit| PayEvent::Input(DialogInput::Text(edit));

        dialog.send(left());
        assert_eq!(dialog.view().mode, PayMode::Direct, "← moves the caret");
        dialog.send(text(TextEdit::Left { extend: true }));
        assert_eq!(dialog.view().mode, PayMode::Direct, "Shift+← selects");

        dialog.send(text(TextEdit::TextStart { extend: false }));
        dialog.send(text(TextEdit::Right { extend: true }));
        dialog.send(left());
        assert_eq!(
            dialog.view().mode,
            PayMode::Direct,
            "a selection collapses without switching"
        );

        caret_to_start(&mut dialog);
        dialog.send(left());
        assert_eq!(
            dialog.view().mode,
            PayMode::Match,
            "← at the start switches"
        );

        dialog.send(PayEvent::Mode(PayMode::Direct));
        dialog.send(right());
        assert_eq!(dialog.view().mode, PayMode::Direct, "→ moves the caret");
        dialog.send(text(TextEdit::LineEnd { extend: false }));
        dialog.send(right());
        assert_eq!(dialog.view().mode, PayMode::Match, "→ at the end switches");

        dialog.send(PayEvent::Mode(PayMode::Direct));
        dialog.send(PayEvent::Input(DialogInput::NextField));
        caret_to_start(&mut dialog);
        dialog.send(left());
        assert_eq!(dialog.view().mode, PayMode::Match, "the Date's start too");
    }

    #[test]
    fn a_plain_arrow_key_on_match_still_switches_panel() {
        let mut dialog = Dialog::open();
        assert_eq!(dialog.view().mode, PayMode::Match);
        dialog.send(PayEvent::Input(DialogInput::Left));
        assert_eq!(dialog.view().mode, PayMode::Direct);
        dialog.send(PayEvent::Mode(PayMode::Match));
        dialog.send(PayEvent::Input(DialogInput::Right));
        assert_eq!(dialog.view().mode, PayMode::Direct);
    }

    fn typing(text: &str) -> Vec<PayEvent> {
        text.chars()
            .map(|ch| PayEvent::Input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect()
    }

    #[test]
    fn left_and_right_switch_panel_and_select_steps_the_match_list() {
        let mut dialog = Dialog::open_with(nothing_preselected);
        assert!(
            dialog.presenter.steps_list(),
            "Match is the list the step reaches"
        );
        dialog.send(PayEvent::Input(DialogInput::SelectNext));
        assert_eq!(dialog.view().choice, Some(MatchChoice::Candidate(0)));
        dialog.send(PayEvent::Input(DialogInput::SelectNext));
        assert_ne!(dialog.view().choice, Some(MatchChoice::Candidate(0)));
        dialog.send(PayEvent::Input(DialogInput::SelectPrevious));
        assert_eq!(dialog.view().choice, Some(MatchChoice::Candidate(0)));

        dialog.send(PayEvent::Input(DialogInput::Right));
        assert_eq!(dialog.view().mode, PayMode::Direct);
        assert!(
            !dialog.presenter.steps_list(),
            "Direct's fields type the letters"
        );
        caret_to_start(&mut dialog);
        dialog.send(left());
        assert_eq!(dialog.view().mode, PayMode::Match);
    }

    #[test]
    fn match_takes_no_typing() {
        let mut dialog = Dialog::open();
        let before = dialog.view();

        for event in typing("x1") {
            dialog.send(event);
        }
        dialog.send(PayEvent::Input(DialogInput::Text(TextEdit::Backspace)));

        assert_eq!(dialog.view(), before);
    }

    #[test]
    fn a_paste_and_a_selection_replace_edit_the_focused_field_and_keep_the_amount_decimal() {
        use lib_viper::text_field::TextEdit;

        let mut dialog = Dialog::open_with(no_candidates);
        let text = |edit| PayEvent::Input(DialogInput::Text(edit));

        dialog.send(text(TextEdit::SelectAll));
        dialog.send(text(TextEdit::Paste("$1a2.3.4\n".into())));
        assert_eq!(dialog.view().amount.text, "12.34", "a decimal's characters");

        dialog.send(text(TextEdit::SelectAll));
        dialog.send(text(TextEdit::Paste("1.2.3".into())));
        let amount = dialog.view().amount;
        assert_eq!(amount.text, "1.23", "a second point dropped, the rest kept");
        assert_eq!(
            (amount.caret, amount.anchor),
            (4, 4),
            "the caret after the paste"
        );

        dialog.send(PayEvent::Input(DialogInput::NextField));
        dialog.send(text(TextEdit::SelectAll));
        dialog.send(text(TextEdit::Paste("22 Mar".into())));
        assert_eq!(dialog.view().date.text, "22 Mar");
    }

    #[test]
    fn typing_edits_the_focused_field_and_tab_moves_to_the_other() {
        let mut dialog = Dialog::open_with(no_candidates);
        dialog.send(PayEvent::Input(DialogInput::Text(TextEdit::Backspace)));
        dialog.send(PayEvent::Input(DialogInput::Text(TextEdit::Backspace)));
        assert_eq!(dialog.view().amount.text, "89.");
        for event in typing("5x") {
            dialog.send(event);
        }
        assert_eq!(
            dialog.view().amount.text,
            "89.5",
            "only a decimal's characters"
        );

        dialog.send(PayEvent::Input(DialogInput::NextField));
        assert!(dialog.view().date.focused);
        dialog.send(PayEvent::Input(DialogInput::Text(TextEdit::Backspace)));
        assert_ne!(
            dialog.view().date.text,
            format_date_input(today().into(), None)
        );
        assert_eq!(dialog.view().amount.text, "89.5");
        dialog.send(PayEvent::Input(DialogInput::PreviousField));
        assert!(dialog.view().amount.focused);
    }

    #[test]
    fn select_confirms_a_valid_panel_and_on_none_of_these_switches_panel() {
        let mut dialog = Dialog::open();
        dialog.send(PayEvent::Choose(MatchChoice::NoneOfThese));
        caret_to_start(&mut dialog);
        dialog.send(left());
        assert_eq!(dialog.view().mode, PayMode::Match);

        dialog.send(PayEvent::Input(DialogInput::Select));
        assert_eq!(dialog.view().mode, PayMode::Direct);
        assert!(dialog.router.closed.is_empty());

        dialog.send(PayEvent::Input(DialogInput::Select));
        assert!(matches!(
            dialog.router.closed.as_slice(),
            [Some(PayOutcome::Paid(_))]
        ));
    }

    #[test]
    fn submit_confirms_only_while_the_panel_would() {
        let mut dialog = Dialog::open_with(nothing_preselected);
        dialog.send(PayEvent::Input(DialogInput::Submit));
        assert!(dialog.router.closed.is_empty(), "nothing is chosen");

        dialog.send(PayEvent::Choose(MatchChoice::NoneOfThese));
        caret_to_start(&mut dialog);
        dialog.send(left());
        dialog.send(PayEvent::Input(DialogInput::Submit));
        assert_eq!(
            dialog.view().mode,
            PayMode::Match,
            "None of these never confirms"
        );
        assert!(dialog.router.closed.is_empty());

        dialog.send(PayEvent::Input(DialogInput::SelectPrevious));
        dialog.send(PayEvent::Input(DialogInput::Submit));
        assert_eq!(dialog.router.closed, [Some(PayOutcome::Matched)]);
    }

    #[test]
    fn the_hints_read_the_dialog_keys() {
        use lib_viper::dialog::dialog_keymap;
        use lib_viper::keymap::KeyBindingConfig;
        let mut dialog = Dialog::open();
        dialog.presenter.keys = DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()));

        let hints: Vec<String> = dialog
            .view()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(
            hints,
            [
                "esc cancel",
                "enter confirm",
                "j/k choose",
                "\u{2190}/\u{2192} switch panel"
            ]
        );
    }
}
