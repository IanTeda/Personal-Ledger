//! The Add and Edit account Dialog (`docs/ux/desktop-mockups/17-accounts/README.md`'s 3b and 3c):
//! one form, Edit pre-filled from the Account.
//!
//! - The fields, in `Tab` order: Name, Institution, Type, Unit, Opening balance and Account number.
//! - **The Institution follows the Type until one is picked** (ADR-0049). A new Cash Account
//!   starts on the Personal Institution when it is on the Ledger, any other Type on the first
//!   Institution that isn't it, and either otherwise on no choice. Any Institution can be picked
//!   for any Type, Cash included, and a pick stays through a change of Type.
//! - **The Unit follows the Institution's Usual unit until one is picked.** A new Account starts
//!   on its Institution's Usual unit when that Unit is active, and on the base Unit otherwise (or
//!   the first Unit when there is no base). A pick stays through a change of Institution. This is
//!   a prefill: the base Unit remains the Ledger's one default.
//! - **Edit fixes Unit and Opening balance**: they are shown read-only, `Tab` skips them and focus
//!   is refused. The Edit's notice says how many Transactions the Account carries.
//! - Opening balance only takes what can be part of a decimal amount: digits, one `.` and a `-` at
//!   the start. An empty balance means zero; a currency's is padded to two places when added.
//!
//! The Institution, Type and Unit choices and the Account's use are read when the Dialog opens, as
//! it is modal and nothing changes them under it.

use bigdecimal::BigDecimal;
use chrono::{Datelike, NaiveDate};
use lib_core::{AccountId, AccountType, InstitutionId, Money, UnitId};
use lib_locale::Label;
use lib_locale::format::{AmountStyle, format_amount};
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{OpenList, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextEdit, TextField, signed_decimal_amount};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView, count};

use crate::interactor::{AddAccount, EditAccount};
use crate::protocols::{AccountsOutcome, SharedPorts};
use crate::{AccountDraft, Error, GROUP_ORDER, NewAccount, msg};

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccountField {
    #[default]
    Name,
    Institution,
    Type,
    Unit,
    OpeningBalance,
    AccountNumber,
}

impl AccountField {
    const ORDER: [Self; 6] = [
        Self::Name,
        Self::Institution,
        Self::Type,
        Self::Unit,
        Self::OpeningBalance,
        Self::AccountNumber,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountFormEvent {
    /// A Dialog command or typed key. What it means is the focused field's: `select` and `submit`
    /// confirm a valid form, except that `select` on Institution, Type or Unit opens its list and
    /// picks from it; typing edits a text field and goes nowhere on a select; the arrows step a
    /// select; the field keys move focus, wrapping, skipping the fields that can't take focus and
    /// committing an open list's highlight.
    Input(DialogInput),
    /// A select's value, closing its list: the TUI's step of a closed select, until it moves onto
    /// `Input` in its redesign (#805). Ignored when it isn't one of the options.
    Institution(InstitutionId),
    Type(AccountType),
    Unit(UnitId),
    /// A click on a select (Institution, Type or Unit): on its field, which focuses it and opens or
    /// closes its list, on a row of its open list, or outside that list. Ignored for a field that
    /// can't take focus.
    Select(AccountField, SelectEvent),
    /// A click on a field, which commits an open list's highlight. Ignored for a field that can't take focus.
    Focus(AccountField),
    Confirm,
    Cancel,
}

/// A pick of the value already chosen still counts as a pick, which keeps it over a default.
fn chosen(outcome: SelectOutcome) -> SelectOutcome {
    match outcome {
        SelectOutcome::Unchanged => SelectOutcome::Changed,
        other => other,
    }
}

/// The use the Edit form quotes, read when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    /// `Opened Mar 2019 · 312 transactions. Renaming is safe. …`
    pub notice: String,
    pub transactions: usize,
    pub budgets: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    pub institution: SelectView<InstitutionId>,
    pub account_type: SelectView<AccountType>,
    pub unit: SelectView<UnitId>,
    /// Edit: the Unit's code, which can no longer change.
    pub unit_read_only: Option<String>,
    pub opening_balance: TextFieldView,
    /// Edit: the opening balance as written, which can no longer change.
    pub balance_read_only: Option<String>,
    pub account_number: TextFieldView,
    /// The focused select's list: open, and its highlight. Closed on a text field.
    pub list: SelectList,
    /// Edit only.
    pub usage: Option<Usage>,
    /// Why the last confirm was refused.
    pub error: Option<String>,
    pub editing: bool,
    pub focused: AccountField,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// The Account an Edit saves, with what its fixed fields show.
struct Editing {
    id: AccountId,
    unit: String,
    balance: Money,
    /// The Unit's Precision the balance shows at; `None` when the Unit is gone, so it shows as kept.
    precision: Option<u8>,
    usage: Usage,
}

pub struct AccountFormPresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    today: NaiveDate,
    editing: Option<Editing>,
    /// Nothing chosen when an Edit's Institution is no longer a choice.
    institution: Select<InstitutionId>,
    /// Each Institution's Usual unit, for the ones that name one.
    usual_units: Vec<(InstitutionId, UnitId)>,
    /// The Unit a new Account starts on when its Institution names no usable Usual unit.
    fallback_unit: Option<UnitId>,
    account_type: Select<AccountType>,
    unit: Select<UnitId>,
    name: TextField,
    /// Whether the Institution is the person's pick (or an Edit's own), which a change of Type
    /// leaves alone, rather than the Type's default.
    institution_picked: bool,
    /// Whether the Unit is the person's pick, which a change of Institution leaves alone, rather
    /// than the Institution's Usual unit.
    unit_picked: bool,
    opening_balance: TextField,
    account_number: TextField,
    focused: AccountField,
    error: Option<Error>,
}

impl AccountFormPresenter {
    /// A fresh Add form: Type on Bank (the common case), Institution on Bank's default, Unit on the
    /// base Unit when it is one of the options and the first option otherwise. The Account opens
    /// `today`. `keys` are the Dialog keymap's chords, which its hints show.
    pub fn add(ports: SharedPorts, name: &str, today: NaiveDate, keys: DialogKeys) -> Self {
        let (institutions, units, base) = {
            let ports = ports.borrow();
            (
                ports.institutions().account_institutions(),
                ports.units().account_units(),
                ports.units().account_base_unit(),
            )
        };
        let units: Vec<Choice<UnitId>> = units
            .into_iter()
            .filter(|unit| unit.is_active)
            .map(|unit| Choice {
                value: unit.id,
                label: unit.code,
            })
            .collect();
        let unit = base
            .filter(|base| units.iter().any(|choice| choice.value == *base))
            .or_else(|| units.first().map(|choice| choice.value));
        let usual_units = institutions
            .iter()
            .filter_map(|institution| Some((institution.id, institution.usual_unit?)))
            .collect();
        let institutions: Vec<Choice<InstitutionId>> = institutions
            .into_iter()
            .map(|institution| Choice {
                value: institution.id,
                label: institution.name,
            })
            .collect();
        let mut form = Self {
            ports,
            keys,
            today,
            editing: None,
            institution: Select::new(institutions, None),
            institution_picked: false,
            usual_units,
            fallback_unit: unit,
            account_type: Select::new(
                GROUP_ORDER
                    .iter()
                    .map(|account_type| Choice {
                        value: account_type.clone(),
                        label: account_type.label(),
                    })
                    .collect(),
                Some(AccountType::Bank),
            ),
            unit: Select::new(units, unit),
            name: TextField::single_line(name.trim()),
            unit_picked: false,
            opening_balance: TextField::single_line("").accepting(signed_decimal_amount),
            account_number: TextField::single_line(""),
            focused: AccountField::Name,
            error: None,
        };
        form.set_institution(form.default_institution());
        form.follow_usual_unit();
        form
    }

    /// The Edit form pre-filled from Account `id`, or `None` when it is gone. Its Institution counts
    /// as picked, so a change of Type leaves it; one no longer among the choices falls back to the
    /// Type's default, so the form still saves.
    pub fn edit(
        ports: SharedPorts,
        id: AccountId,
        today: NaiveDate,
        keys: DialogKeys,
    ) -> Option<Self> {
        let (account, usage, unit) = {
            let ports = ports.borrow();
            let account = ports.accounts().account(id)?;
            let usage = ports.usage().account_usage(id);
            let unit = ports
                .units()
                .account_units()
                .into_iter()
                .find(|unit| unit.id == account.unit);
            (account, usage, unit)
        };
        let precision = unit.as_ref().map(|unit| unit.precision);
        let unit_code = unit.map(|unit| unit.code);
        let mut form = Self::add(ports, &account.name, today, keys);
        // A deactivated Unit takes no new Account, but the one already on it keeps showing.
        let mut units = form.unit.options().to_vec();
        if !units.iter().any(|choice| choice.value == account.unit)
            && let Some(code) = &unit_code
        {
            units.push(Choice {
                value: account.unit,
                label: code.clone(),
            });
        }
        form.unit = Select::new(units, Some(account.unit));
        form.account_type.choose_value(&account.account_type);
        // An Institution that is no longer a choice opens as no choice, never as the Type's default,
        // so Save needs a pick instead of silently re-pointing the Account. It counts as picked so
        // a change of Type doesn't fill it in either.
        form.set_institution(
            form.institution
                .options()
                .iter()
                .any(|choice| choice.value == account.institution)
                .then_some(account.institution),
        );
        form.institution_picked = true;
        form.unit_picked = true;
        form.account_number =
            TextField::single_line(account.account_number.clone().unwrap_or_default());
        form.editing = Some(Editing {
            id,
            unit: unit_code.unwrap_or_default(),
            balance: account.balance.clone(),
            precision,
            usage: Usage {
                notice: msg::accounts_edit_usage_notice(
                    &lib_locale::format::format_year_month(
                        account.opened_at.year(),
                        account.opened_at.month(),
                    ),
                    count(usage.transactions),
                ),
                transactions: usage.transactions,
                budgets: usage.budgets,
            },
        });
        Some(form)
    }
}

impl Presenter for AccountFormPresenter {
    type Event = AccountFormEvent;
    type ViewModel = AccountFormViewModel;
    type Router<'r> = dyn DialogRouter<AccountsOutcome> + 'r;

    fn handle(&mut self, event: AccountFormEvent, router: &mut Self::Router<'_>) {
        self.error = None;
        match event {
            AccountFormEvent::Input(input) => self.input(input, router),
            AccountFormEvent::Institution(id) => {
                let outcome = self.institution.choose_value(&id);
                self.changed(AccountField::Institution, chosen(outcome));
            }
            AccountFormEvent::Type(account_type) => {
                let outcome = self.account_type.choose_value(&account_type);
                self.changed(AccountField::Type, chosen(outcome));
            }
            AccountFormEvent::Unit(id) => {
                if self.editing.is_none() {
                    let outcome = self.unit.choose_value(&id);
                    self.changed(AccountField::Unit, chosen(outcome));
                }
            }
            AccountFormEvent::Select(field, event) => {
                if self.is_skipped(field) {
                    return;
                }
                if event == SelectEvent::Toggle {
                    self.focus(field);
                }
                let outcome = match field {
                    AccountField::Institution => self.institution.event(event),
                    AccountField::Type => self.account_type.event(event),
                    AccountField::Unit => self.unit.event(event),
                    _ => return,
                };
                // A click on a row is a pick even of the value already chosen.
                let outcome = match event {
                    SelectEvent::Choose(_) => chosen(outcome),
                    _ => outcome,
                };
                self.changed(field, outcome);
            }
            AccountFormEvent::Focus(field) => {
                if !self.is_skipped(field) {
                    self.focus(field);
                }
            }
            AccountFormEvent::Confirm => self.save(router),
            AccountFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> AccountFormViewModel {
        self.build_view_model()
    }
}

impl DialogPresenter for AccountFormPresenter {
    type Outcome = AccountsOutcome;

    fn input_event(input: DialogInput) -> AccountFormEvent {
        AccountFormEvent::Input(input)
    }

    fn confirm_event() -> AccountFormEvent {
        AccountFormEvent::Confirm
    }

    fn cancel_event() -> AccountFormEvent {
        AccountFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.is_valid()
    }

    fn selects(&mut self) -> Vec<&mut dyn OpenList> {
        vec![
            &mut self.institution,
            &mut self.account_type,
            &mut self.unit,
        ]
    }

    fn selects_ref(&self) -> Vec<&dyn OpenList> {
        vec![&self.institution, &self.account_type, &self.unit]
    }

    /// The focused field, when it is a text field.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            AccountField::Name => Some(self.name_view()),
            AccountField::OpeningBalance => Some(self.opening_balance_view()),
            AccountField::AccountNumber => Some(self.account_number_view()),
            AccountField::Institution | AccountField::Type | AccountField::Unit => None,
        }
    }
}

impl AccountFormPresenter {
    /// Reads `input` for the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<AccountsOutcome>) {
        let on_select = matches!(
            self.focused,
            AccountField::Institution | AccountField::Type | AccountField::Unit
        );
        match input {
            DialogInput::NextField | DialogInput::PreviousField => {
                self.leave_focused();
                self.cycle(input == DialogInput::PreviousField);
            }
            DialogInput::Submit => self.save(router),
            // A select swallows typing, so it never reaches a text field.
            _ if on_select => self.select_input(input),
            DialogInput::Select => self.save(router),
            input => {
                if let DialogInput::Text(edit) = input {
                    self.edit_text(edit);
                }
            }
        }
    }

    /// `input` on the focused select's list.
    fn select_input(&mut self, input: DialogInput) {
        let field = self.focused;
        let was_open = self.focused_list().is_open();
        let outcome = match field {
            AccountField::Institution => self.institution.input(input),
            AccountField::Type => self.account_type.input(input),
            AccountField::Unit => self.unit.input(input),
            _ => return,
        };
        let outcome = self.commit_pick(field, was_open, outcome);
        self.changed(field, outcome);
    }

    /// Focus moves to `field`, committing the select losing it.
    fn focus(&mut self, field: AccountField) {
        if field != self.focused {
            self.leave_focused();
        }
        self.focused = field;
    }

    /// Commits the focused select's open highlight, as a click on it would.
    fn leave_focused(&mut self) {
        let field = self.focused;
        let was_open = self.focused_list().is_open();
        let outcome = match field {
            AccountField::Institution => self.institution.leave(),
            AccountField::Type => self.account_type.leave(),
            AccountField::Unit => self.unit.leave(),
            _ => return,
        };
        let outcome = self.commit_pick(field, was_open, outcome);
        self.changed(field, outcome);
    }

    /// An Institution or Unit list committing its highlight is a pick even of the value already
    /// chosen, as a row click is (`chosen`), so the pick keeps it over a later default. A commit
    /// is an input or leave that finds the list open and leaves it closed. Opening, moving the
    /// highlight, and closing without a choice are not picks.
    fn commit_pick(
        &self,
        field: AccountField,
        was_open: bool,
        outcome: SelectOutcome,
    ) -> SelectOutcome {
        let committed =
            was_open && !self.focused_list().is_open() && outcome != SelectOutcome::Ignored;
        match field {
            AccountField::Institution | AccountField::Unit if committed => chosen(outcome),
            _ => outcome,
        }
    }

    /// The side effects of `field`'s select changing: a picked Institution is kept over a Type's
    /// default and brings its Usual unit, a new Type brings its default Institution until one is
    /// picked, and a picked Unit is kept over an Institution's.
    fn changed(&mut self, field: AccountField, outcome: SelectOutcome) {
        if outcome != SelectOutcome::Changed {
            return;
        }
        match field {
            AccountField::Institution => {
                self.institution_picked = true;
                self.follow_usual_unit();
            }
            AccountField::Type => {
                if !self.institution_picked {
                    self.set_institution(self.default_institution());
                    self.follow_usual_unit();
                }
            }
            AccountField::Unit => self.unit_picked = true,
            _ => {}
        }
    }

    /// Chooses `id`, or nothing, among the Institutions offered.
    fn set_institution(&mut self, id: Option<InstitutionId>) {
        self.institution = Select::new(self.institution.options().to_vec(), id);
    }

    fn account_type(&self) -> AccountType {
        self.account_type
            .chosen()
            .cloned()
            .unwrap_or(AccountType::Bank)
    }

    /// The focused select's list; closed on a text field.
    fn focused_list(&self) -> SelectList {
        match self.focused {
            AccountField::Institution => self.institution.list(),
            AccountField::Type => self.account_type.list(),
            AccountField::Unit => self.unit.list(),
            _ => SelectList::default(),
        }
    }

    /// Applies `edit` to the focused text field's text, through the same checks as its event.
    fn edit_text(&mut self, edit: TextEdit) {
        match self.focused {
            AccountField::Name => self.name.edit(edit),
            AccountField::OpeningBalance => {
                if self.editing.is_none() {
                    self.opening_balance.edit(edit);
                }
            }
            AccountField::AccountNumber => self.account_number.edit(edit),
            AccountField::Institution | AccountField::Type | AccountField::Unit => {}
        }
    }

    fn build_view_model(&self) -> AccountFormViewModel {
        let (title, submit) = if self.editing.is_some() {
            (msg::accounts_edit_title(), msg::accounts_edit_submit())
        } else {
            (msg::accounts_add_title(), msg::accounts_add_submit())
        };
        let focus = |field: AccountField| self.focused == field;
        AccountFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.is_valid(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            institution: self.institution.view(
                lib_locale::msg::column_institution(),
                focus(AccountField::Institution),
            ),
            account_type: self
                .account_type
                .view(lib_locale::msg::column_type(), focus(AccountField::Type)),
            unit: self
                .unit
                .view(lib_locale::msg::column_unit(), focus(AccountField::Unit)),
            unit_read_only: self.editing.as_ref().map(|editing| editing.unit.clone()),
            opening_balance: self.opening_balance_view(),
            balance_read_only: self.editing.as_ref().map(|editing| {
                format_amount(&editing.balance, balance_style(editing.precision)).text
            }),
            account_number: self.account_number_view(),
            list: self.focused_list(),
            usage: self.editing.as_ref().map(|editing| editing.usage.clone()),
            error: self.error.map(refusal_text),
            editing: self.editing.is_some(),
            focused: self.focused,
            hints: self.hints(),
        }
    }

    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::accounts_name_placeholder(),
            self.focused == AccountField::Name,
        )
    }

    fn opening_balance_view(&self) -> TextFieldView {
        self.opening_balance.view(
            msg::accounts_field_opening_balance(),
            msg::accounts_balance_placeholder(),
            self.focused == AccountField::OpeningBalance,
        )
    }

    fn account_number_view(&self) -> TextFieldView {
        self.account_number.view(
            msg::accounts_field_number(),
            msg::accounts_number_placeholder(),
            self.focused == AccountField::AccountNumber,
        )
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

    /// The Institution the Type starts on: for Cash the Personal Institution, for any other Type
    /// the first Institution that isn't it, and `None` when the Ledger has no such Institution.
    fn default_institution(&self) -> Option<InstitutionId> {
        let personal = |id: InstitutionId| id == InstitutionId::SEED_PERSONAL;
        let is_cash = self.account_type() == AccountType::Cash;
        self.institution
            .options()
            .iter()
            .map(|choice| choice.value)
            .find(|id| personal(*id) == is_cash)
    }

    /// Moves a not-yet-picked Unit to the Institution's Usual unit when it is an active choice, and
    /// to the fallback otherwise. An Edit, whose Unit is fixed, and a picked Unit stay as they are.
    fn follow_usual_unit(&mut self) {
        if self.editing.is_some() || self.unit_picked {
            return;
        }
        let usual = self
            .institution
            .chosen()
            .copied()
            .and_then(|institution| {
                self.usual_units
                    .iter()
                    .find(|(id, _)| *id == institution)
                    .map(|(_, unit)| *unit)
            })
            .filter(|unit| {
                self.unit
                    .options()
                    .iter()
                    .any(|choice| choice.value == *unit)
            });
        if let Some(unit) = usual.or(self.fallback_unit) {
            self.unit.choose_value(&unit);
        }
    }

    /// Whether `field` can't take focus right now: the Unit and Opening balance of an Account that
    /// exists.
    fn is_skipped(&self, field: AccountField) -> bool {
        self.editing.is_some() && matches!(field, AccountField::Unit | AccountField::OpeningBalance)
    }

    fn cycle(&mut self, backward: bool) {
        let order = AccountField::ORDER;
        let count = order.len();
        let mut index = order
            .iter()
            .position(|field| *field == self.focused)
            .unwrap_or(0);
        for _ in 0..count {
            index = if backward {
                (index + count - 1) % count
            } else {
                (index + 1) % count
            };
            if !self.is_skipped(order[index]) {
                self.focused = order[index];
                return;
            }
        }
    }

    /// The typed opening balance: zero when left empty, `None` when what was typed is not a
    /// decimal amount.
    fn balance(&self) -> Option<Money> {
        match self.opening_balance.text().trim() {
            "" => Some(Money(BigDecimal::from(0))),
            text => text.parse().ok(),
        }
    }

    /// Name, Institution, Type, Unit and Opening balance are required (an empty balance means
    /// zero), and Account number is optional.
    fn is_valid(&self) -> bool {
        !self.name.text().trim().is_empty()
            && self.unit.chosen().is_some()
            && self.institution.chosen().is_some()
            && self.balance().is_some()
    }

    /// The Name, Institution, Type and Account number to write.
    fn draft(&self) -> Option<AccountDraft> {
        let institution = *self.institution.chosen()?;
        let number = self.account_number.text().trim();
        Some(AccountDraft {
            name: self.name.text().trim().to_string(),
            institution,
            account_type: self.account_type(),
            account_number: (!number.is_empty()).then(|| number.to_string()),
        })
    }

    fn save(&mut self, router: &mut dyn DialogRouter<AccountsOutcome>) {
        if !self.is_valid() {
            return;
        }
        let Some(draft) = self.draft() else {
            return;
        };
        let saved = match &self.editing {
            Some(editing) => {
                let mut ports = self.ports.borrow_mut();
                EditAccount {
                    id: editing.id,
                    draft,
                }
                .run(ports.accounts_mut())
            }
            None => {
                let (Some(unit), Some(mut balance)) = (self.unit.chosen().copied(), self.balance())
                else {
                    return;
                };
                let mut ports = self.ports.borrow_mut();
                // Padded, never rounded: places finer than the Precision are kept as typed. A Unit
                // gone mid-form pads to cents, as a currency did before Units had a Precision.
                let precision = ports
                    .units()
                    .account_units()
                    .iter()
                    .find(|row| row.id == unit)
                    .map_or(2, |row| row.precision);
                if balance.0.fractional_digit_count() < i64::from(precision) {
                    balance = Money(balance.0.with_scale(i64::from(precision)));
                }
                Ok(AddAccount(NewAccount {
                    draft,
                    unit,
                    balance,
                    opened_at: self.today,
                })
                .run(ports.accounts_mut()))
            }
        };
        match saved {
            Ok(account) => {
                router.notify(Notice::Changed(if self.editing.is_some() {
                    msg::accounts_changed_edited(&account.name)
                } else {
                    msg::accounts_changed_added(&account.name)
                }));
                router.close(Some(AccountsOutcome { id: account.id }));
            }
            Err(refusal) => self.error = Some(refusal),
        }
    }
}

/// An amount at its Unit's Precision, or at its own places when the Unit is gone.
fn balance_style(precision: Option<u8>) -> AmountStyle {
    precision.map_or_else(AmountStyle::own, |places| {
        AmountStyle::fixed(u32::from(places))
    })
}

/// A refusal as the Dialog shows it. An incomplete form never confirms, so only a gone Account is
/// ever shown.
fn refusal_text(error: Error) -> String {
    match error {
        Error::NotFound | Error::Incomplete => msg::accounts_error_gone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample;
    use super::*;

    /// One event or several, so a typed field and plain events share one list.
    trait Steps {
        fn steps(self) -> Vec<AccountFormEvent>;
    }

    impl Steps for AccountFormEvent {
        fn steps(self) -> Vec<AccountFormEvent> {
            vec![self]
        }
    }

    impl Steps for Vec<AccountFormEvent> {
        fn steps(self) -> Vec<AccountFormEvent> {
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
    use crate::fake::{RecordingRouter, RouterCall};
    use crate::{AccountRepository as _, AccountUse};

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 26).expect("a date")
    }

    fn send(form: &mut AccountFormPresenter, events: Vec<AccountFormEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    fn press(form: &mut AccountFormPresenter, inputs: &[DialogInput]) -> Vec<RouterCall> {
        send(
            form,
            inputs
                .iter()
                .cloned()
                .map(AccountFormEvent::Input)
                .collect(),
        )
    }

    fn keys(text: &str) -> Vec<DialogInput> {
        text.chars()
            .map(|c| DialogInput::Text(TextEdit::Insert(c)))
            .collect()
    }

    /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
    fn typed_in(field: AccountField, text: &str) -> Vec<AccountFormEvent> {
        std::iter::once(AccountFormEvent::Focus(field))
            .chain(
                lib_viper::retyped(text)
                    .map(|edit| AccountFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    fn name(text: &str) -> Vec<AccountFormEvent> {
        typed_in(AccountField::Name, text)
    }

    fn balance(text: &str) -> Vec<AccountFormEvent> {
        typed_in(AccountField::OpeningBalance, text)
    }

    fn add(shared: SharedPorts) -> AccountFormPresenter {
        AccountFormPresenter::add(shared, "", today(), DialogKeys::default())
    }

    #[test]
    fn its_text_field_follows_the_focus_through_the_text_fields() {
        let (_, shared) = sample();
        let mut form = add(shared);
        let label = |form: &AccountFormPresenter| form.text_field().map(|field| field.label);
        send(&mut form, events![name("Wallet")]);
        assert_eq!(label(&form).as_deref(), Some("Name"));
        send(
            &mut form,
            events![AccountFormEvent::Focus(AccountField::Type)],
        );
        assert_eq!(label(&form), None, "the Type is a select");
        send(
            &mut form,
            events![
                AccountFormEvent::Focus(AccountField::OpeningBalance),
                balance("-12"),
            ],
        );
        let field = form.text_field().expect("the opening balance is focused");
        assert_eq!(
            (field.label.as_str(), field.text.as_str()),
            ("Opening balance", "-12")
        );
        assert!(field.focused);
        send(
            &mut form,
            events![AccountFormEvent::Focus(AccountField::AccountNumber)],
        );
        assert_eq!(label(&form).as_deref(), Some("Account number"));
    }

    #[test]
    fn a_fresh_form_starts_on_bank_with_the_first_institution_and_the_base_unit() {
        let (_, shared) = sample();
        let view = add(shared).view_model();

        assert_eq!(view.frame.title, "Add account");
        assert_eq!(view.frame.submit, "Add account");
        assert_eq!(view.focused, AccountField::Name);
        assert_eq!(view.account_type.chosen, Some(AccountType::Bank));
        assert_eq!(view.institution.chosen, Some(InstitutionId::SEED_ANZ));
        assert_eq!(view.unit.chosen, Some(UnitId::SEED_AUD));
        assert!(!view.frame.can_confirm, "a name is required");
        let types: Vec<&str> = view
            .account_type
            .options
            .iter()
            .map(|choice| choice.label.as_str())
            .collect();
        assert_eq!(types, ["Cash", "Bank", "Credit card", "Loan", "Investment"]);
    }

    #[test]
    fn a_base_unit_that_is_not_an_option_falls_back_to_the_first_and_inactive_units_are_left_out() {
        let (ports, shared) = sample();
        ports.borrow_mut().units.base = None;
        ports.borrow_mut().units.units[0].is_active = false;
        let view = add(shared).view_model();

        let codes: Vec<&str> = view
            .unit
            .options
            .iter()
            .map(|choice| choice.label.as_str())
            .collect();
        assert_eq!(codes, ["VAS", "BTC"]);
        assert_eq!(view.unit.chosen, Some(UnitId::SEED_VAS));
    }

    #[test]
    fn a_typed_new_prefills_the_name() {
        let (_, shared) = sample();
        let form = AccountFormPresenter::add(shared, " Rainy Day ", today(), DialogKeys::default());

        assert_eq!(form.view_model().name.text, "Rainy Day");
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn a_paste_and_a_selection_replace_go_through_the_text_fields_and_the_balance_rule() {
        let (_, shared) = sample();
        let mut form = add(shared);
        let text = |edit| DialogInput::Text(edit);

        press(&mut form, &[text(TextEdit::Paste("Holiday\n".into()))]);
        press(
            &mut form,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("Rainy".into())),
            ],
        );
        assert_eq!(form.view_model().name.text, "Rainy");

        for _ in 0..4 {
            press(&mut form, &[DialogInput::NextField]);
        }
        press(&mut form, &[text(TextEdit::Paste("12.50".into()))]);
        press(&mut form, &[text(TextEdit::Paste("1.2".into()))]);
        assert_eq!(
            form.view_model().opening_balance.text,
            "12.5012",
            "a second . dropped, the rest kept"
        );
        press(
            &mut form,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("-1.2.3".into())),
            ],
        );
        let balance = form.view_model().opening_balance;
        assert_eq!(balance.text, "-1.23", "one . and one leading -");
        assert_eq!(
            (balance.caret, balance.anchor),
            (5, 5),
            "the caret after the paste"
        );
        press(&mut form, &[text(TextEdit::Paste("-".into()))]);
        assert_eq!(
            form.view_model().opening_balance.text,
            "-1.23",
            "a second - dropped"
        );
        press(
            &mut form,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("-3x".into())),
            ],
        );
        assert_eq!(
            form.view_model().opening_balance.text,
            "-3",
            "the rule on a paste"
        );
    }

    #[test]
    fn typing_edits_the_text_fields_and_goes_nowhere_on_a_select() {
        let (_, shared) = sample();
        let mut form = add(shared);

        press(&mut form, &keys("Holidax"));
        press(&mut form, &[DialogInput::Text(TextEdit::Backspace)]);
        press(&mut form, &keys("y"));
        press(&mut form, &[DialogInput::NextField]);
        let institution = form.view_model().institution.chosen;
        press(&mut form, &keys("zz"));
        press(&mut form, &[DialogInput::Text(TextEdit::Backspace)]);
        for _ in 0..3 {
            press(&mut form, &[DialogInput::NextField]);
        }
        press(&mut form, &keys("12a.5.0-"));
        press(&mut form, &[DialogInput::NextField]);
        press(&mut form, &keys("0629"));

        let view = form.view_model();
        assert_eq!(view.name.text, "Holiday");
        assert_eq!(view.institution.chosen, institution);
        assert_eq!(view.opening_balance.text, "12.50");
        assert_eq!(view.account_number.text, "0629");
    }

    #[test]
    fn a_select_opens_moves_and_picks_and_leaving_it_commits_the_highlight() {
        let (_, shared) = sample();
        let mut form = add(shared);
        press(&mut form, &[DialogInput::NextField, DialogInput::NextField]);
        assert_eq!(form.view_model().focused, AccountField::Type);
        let before = form.view_model().account_type.chosen;

        assert_eq!(
            press(&mut form, &[DialogInput::Select]),
            [],
            "opens the list"
        );
        assert!(form.view_model().list.is_open());
        press(&mut form, &[DialogInput::SelectNext]);
        assert_eq!(
            form.view_model().account_type.chosen,
            before,
            "not yet picked"
        );
        press(&mut form, &[DialogInput::NextField]);

        let view = form.view_model();
        assert!(!view.list.is_open());
        assert_eq!(view.focused, AccountField::Unit);
        assert_ne!(view.account_type.chosen, before);
        let unit = view.unit.chosen;
        press(&mut form, &[DialogInput::SelectNext]);
        assert_ne!(
            form.view_model().unit.chosen,
            unit,
            "a closed select steps its value"
        );
    }

    #[test]
    fn a_click_toggles_one_list_at_a_time_and_a_click_away_or_a_focus_click_closes_it() {
        let (_, shared) = sample();
        let mut form = add(shared);

        send(
            &mut form,
            events![AccountFormEvent::Select(
                AccountField::Unit,
                SelectEvent::Toggle
            )],
        );
        assert!(form.view_model().list.is_open());
        assert_eq!(form.view_model().focused, AccountField::Unit);
        send(
            &mut form,
            events![AccountFormEvent::Select(
                AccountField::Type,
                SelectEvent::Toggle
            )],
        );
        let view = form.view_model();
        assert_eq!(view.focused, AccountField::Type);
        assert!(view.list.is_open(), "the Type's list, the Unit's closed");
        send(
            &mut form,
            events![AccountFormEvent::Select(
                AccountField::Type,
                SelectEvent::Dismiss
            )],
        );
        assert!(!form.view_model().list.is_open());
        send(
            &mut form,
            events![
                AccountFormEvent::Select(AccountField::Institution, SelectEvent::Toggle),
                AccountFormEvent::Focus(AccountField::Name),
            ],
        );
        assert!(!form.view_model().list.is_open());
    }

    #[test]
    fn select_confirms_on_a_text_field_and_submit_confirms_from_a_select() {
        let (_, shared) = sample();
        let mut form = add(shared);
        press(&mut form, &keys("Rainy Day"));
        press(&mut form, &[DialogInput::NextField]);

        let calls = press(&mut form, &[DialogInput::Submit]);
        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(_))]
        ));

        let (_, shared) = sample();
        let mut form = add(shared);
        press(&mut form, &keys("Float"));
        let calls = press(&mut form, &[DialogInput::Select]);
        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(_))]
        ));
    }

    #[test]
    fn tab_walks_the_fields_in_reading_order_and_wraps_both_ways() {
        let (_, shared) = sample();
        let mut form = add(shared);
        let mut seen = vec![form.view_model().focused];
        for _ in 0..6 {
            press(&mut form, &[DialogInput::NextField]);
            seen.push(form.view_model().focused);
        }
        assert_eq!(
            seen,
            [
                AccountField::Name,
                AccountField::Institution,
                AccountField::Type,
                AccountField::Unit,
                AccountField::OpeningBalance,
                AccountField::AccountNumber,
                AccountField::Name,
            ]
        );
        press(&mut form, &[DialogInput::PreviousField]);
        assert_eq!(form.view_model().focused, AccountField::AccountNumber);
    }

    #[test]
    fn cash_starts_on_the_personal_institution_and_another_type_on_the_first_other_one() {
        let (ports, shared) = sample();
        let mut form = add(shared);
        send(
            &mut form,
            events![name("Tin"), AccountFormEvent::Type(AccountType::Cash)],
        );
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_PERSONAL)
        );

        press(&mut form, &[DialogInput::NextField]);
        assert_eq!(
            form.view_model().focused,
            AccountField::Institution,
            "Tab no longer skips it"
        );
        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Loan)],
        );
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_ANZ)
        );

        send(
            &mut form,
            events![
                AccountFormEvent::Type(AccountType::Cash),
                AccountFormEvent::Confirm,
            ],
        );
        let tin = ports.borrow().accounts.accounts().last().cloned();
        assert_eq!(
            tin.map(|tin| tin.institution),
            Some(InstitutionId::SEED_PERSONAL)
        );
    }

    #[test]
    fn a_cash_account_may_name_any_institution_and_a_pick_stays_through_a_change_of_type() {
        let (ports, shared) = sample();
        let mut form = add(shared);
        send(
            &mut form,
            events![
                name("Float"),
                AccountFormEvent::Institution(InstitutionId::SEED_AMEX),
                AccountFormEvent::Type(AccountType::Cash),
            ],
        );
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_AMEX)
        );

        send(&mut form, events![AccountFormEvent::Confirm]);
        let float = ports.borrow().accounts.accounts().last().cloned();
        assert_eq!(
            float.map(|float| (float.institution, float.account_type)),
            Some((InstitutionId::SEED_AMEX, AccountType::Cash))
        );
    }

    fn give_usual_unit(
        ports: &std::rc::Rc<std::cell::RefCell<crate::fake::InMemoryPorts>>,
        institution: InstitutionId,
        unit: UnitId,
    ) {
        for row in &mut ports.borrow_mut().institutions.institutions {
            if row.id == institution {
                row.usual_unit = Some(unit);
            }
        }
    }

    #[test]
    fn a_new_account_starts_on_its_institutions_usual_unit() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_ANZ, UnitId::SEED_BTC);

        let view = add(shared).view_model();

        assert_eq!(view.institution.chosen, Some(InstitutionId::SEED_ANZ));
        assert_eq!(view.unit.chosen, Some(UnitId::SEED_BTC));
    }

    #[test]
    fn with_no_usual_unit_the_unit_starts_on_the_base_unit() {
        let (_, shared) = sample();
        let mut form = add(shared);
        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
        );

        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_AUD));
    }

    #[test]
    fn a_deactivated_usual_unit_falls_back_to_the_base_unit_until_it_is_active_again() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_ANZ, UnitId::SEED_BTC);
        ports.borrow_mut().units.units[2].is_active = false;
        assert_eq!(
            add(shared.clone()).view_model().unit.chosen,
            Some(UnitId::SEED_AUD)
        );

        ports.borrow_mut().units.units[2].is_active = true;
        assert_eq!(add(shared).view_model().unit.chosen, Some(UnitId::SEED_BTC));
    }

    #[test]
    fn the_unit_follows_each_institution_picked_until_a_unit_is_picked() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_ANZ, UnitId::SEED_BTC);
        give_usual_unit(&ports, InstitutionId::SEED_VANGUARD, UnitId::SEED_VAS);
        let mut form = add(shared);

        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD)],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_VAS));

        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_AUD));

        send(
            &mut form,
            events![
                AccountFormEvent::Unit(UnitId::SEED_AUD),
                AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD),
            ],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_AUD));
    }

    #[test]
    fn confirming_the_unit_already_chosen_keeps_it_over_a_later_institution() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_ANZ, UnitId::SEED_BTC);
        give_usual_unit(&ports, InstitutionId::SEED_VANGUARD, UnitId::SEED_VAS);
        let mut form = add(shared);
        press(
            &mut form,
            &[
                DialogInput::NextField,
                DialogInput::NextField,
                DialogInput::NextField,
                DialogInput::Select,
                DialogInput::Select,
            ],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_BTC));

        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD)],
        );

        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_BTC));
    }

    #[test]
    fn tabbing_off_the_open_unit_list_on_the_unit_chosen_keeps_it() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_ANZ, UnitId::SEED_BTC);
        give_usual_unit(&ports, InstitutionId::SEED_VANGUARD, UnitId::SEED_VAS);
        let mut form = add(shared);
        press(
            &mut form,
            &[
                DialogInput::NextField,
                DialogInput::NextField,
                DialogInput::NextField,
                DialogInput::Select,
                DialogInput::NextField,
            ],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_BTC));

        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD)],
        );

        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_BTC));
    }

    #[test]
    fn confirming_the_institution_already_chosen_keeps_it_over_a_later_type() {
        let (_, shared) = sample();
        let mut form = add(shared);
        press(
            &mut form,
            &[
                DialogInput::NextField,
                DialogInput::Select,
                DialogInput::Select,
            ],
        );
        let chosen = form.view_model().institution.chosen;
        assert!(chosen.is_some());

        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Cash)],
        );

        assert_eq!(form.view_model().institution.chosen, chosen);
    }

    #[test]
    fn tabbing_off_the_open_institution_list_on_the_institution_chosen_keeps_it() {
        let (_, shared) = sample();
        let mut form = add(shared);
        press(
            &mut form,
            &[
                DialogInput::NextField,
                DialogInput::Select,
                DialogInput::NextField,
            ],
        );
        let chosen = form.view_model().institution.chosen;
        assert!(chosen.is_some());

        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Cash)],
        );

        assert_eq!(form.view_model().institution.chosen, chosen);
    }

    #[test]
    fn a_change_of_type_that_moves_the_institution_moves_the_unit_too() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_PERSONAL, UnitId::SEED_VAS);
        let mut form = add(shared);

        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Cash)],
        );

        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_VAS));
    }

    #[test]
    fn edit_leaves_the_accounts_own_unit_alone() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_AMEX, UnitId::SEED_BTC);
        let mut form =
            AccountFormPresenter::edit(shared, AccountId::seed(6), today(), DialogKeys::default())
                .expect("sample");
        let before = form.view_model().unit.chosen;

        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
        );

        assert_eq!(form.view_model().unit.chosen, before);
        assert_eq!(before, Some(UnitId::SEED_VAS));
    }

    #[test]
    fn with_no_personal_institution_a_cash_account_starts_on_no_choice() {
        let (ports, shared) = sample();
        ports
            .borrow_mut()
            .institutions
            .institutions
            .retain(|row| row.id != InstitutionId::SEED_PERSONAL);
        let mut form = add(shared);
        send(
            &mut form,
            events![name("Tin"), AccountFormEvent::Type(AccountType::Cash)],
        );

        let view = form.view_model();
        assert_eq!(view.institution.chosen, None);
        assert!(!view.frame.can_confirm, "an Institution is required");
        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_WESTPAC)],
        );
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn a_form_confirms_only_with_a_name_a_unit_and_a_parseable_balance() {
        let (_, shared) = sample();
        let mut form = add(shared);
        assert!(!form.view_model().frame.can_confirm);
        send(&mut form, events![name("   ")]);
        assert!(
            !form.view_model().frame.can_confirm,
            "a blank name only waits"
        );
        send(&mut form, events![name("Savings")]);
        assert!(form.view_model().frame.can_confirm);
        send(&mut form, events![balance("-")]);
        assert!(
            !form.view_model().frame.can_confirm,
            "a lone minus isn't an amount"
        );
        assert_eq!(send(&mut form, events![AccountFormEvent::Confirm]), []);
        send(&mut form, events![balance("-5")]);
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn the_opening_balance_only_takes_what_can_be_part_of_a_decimal_amount() {
        let (_, shared) = sample();
        let mut form = add(shared);
        for (text, kept) in [
            ("1a", "1"),
            ("1.2.3", "1.23"),
            ("1-", "1"),
            ("--1", "-1"),
            // A refused character leaves the selected text as it was.
            ("x", "12"),
        ] {
            send(&mut form, events![balance("12"), balance(text)]);
            assert_eq!(form.view_model().opening_balance.text, kept, "{text}");
        }
        send(&mut form, events![balance("-12.50")]);
        assert_eq!(form.view_model().opening_balance.text, "-12.50");
    }

    /// Adds an Account named `name` on `unit` with `typed` as its opening balance, and returns the
    /// balance it was stored with.
    fn added_balance(shared: &SharedPorts, name_text: &str, unit: UnitId, typed: &str) -> String {
        let mut form = add(shared.clone());
        send(
            &mut form,
            events![
                name(name_text),
                AccountFormEvent::Unit(unit),
                balance(typed),
                AccountFormEvent::Confirm,
            ],
        );
        let ports = shared.borrow();
        ports
            .accounts()
            .accounts()
            .into_iter()
            .find(|account| account.name == name_text)
            .expect("added")
            .balance
            .to_string()
    }

    #[test]
    fn an_add_stores_what_was_typed_with_its_number_and_opened_today() {
        let (ports, shared) = sample();
        let mut form = add(shared);
        let calls = send(
            &mut form,
            events![
                name("Rainy Day"),
                balance("1500"),
                typed_in(AccountField::AccountNumber, " 42 "),
                AccountFormEvent::Confirm,
            ],
        );

        let [
            RouterCall::Notice(_),
            RouterCall::CloseDialog(Some(outcome)),
        ] = calls.as_slice()
        else {
            panic!("expected one close, got {calls:?}");
        };
        let added = ports.borrow().accounts.account(outcome.id).expect("added");
        assert_eq!(added.name, "Rainy Day");
        assert_eq!(added.balance.to_string(), "1500.00");
        assert_eq!(added.account_number.as_deref(), Some("42"));
        assert_eq!(added.opened_at, today());
        assert_eq!(added.unit, UnitId::SEED_AUD);
    }

    #[test]
    fn an_add_pads_the_balance_to_its_units_precision_and_keeps_finer_places_as_typed() {
        let (_, shared) = sample();

        assert_eq!(
            added_balance(&shared, "Coins", UnitId::SEED_BTC, "0.4"),
            "0.40000000"
        );
        assert_eq!(
            added_balance(&shared, "Fund", UnitId::SEED_VAS, "12"),
            "12.00",
            "any Kind pads, not only a currency"
        );
        assert_eq!(
            added_balance(&shared, "Dust", UnitId::SEED_BTC, "0.123456789"),
            "0.123456789",
            "padding only: never rounded to the Precision"
        );
    }

    #[test]
    fn edit_prefills_the_account_fixes_the_unit_and_balance_and_quotes_its_use() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(
            AccountId::seed(2),
            AccountUse {
                transactions: 312,
                budgets: 3,
            },
        );
        let mut form = AccountFormPresenter::edit(
            shared.clone(),
            AccountId::seed(2),
            today(),
            DialogKeys::default(),
        )
        .expect("sample");
        let view = form.view_model();

        assert_eq!(view.frame.title, "Edit account");
        assert_eq!(view.frame.submit, "Save");
        assert_eq!(view.name.text, "ANZ Everyday");
        assert_eq!(view.account_number.text, "1234 5678");
        assert_eq!(view.unit_read_only.as_deref(), Some("AUD"));
        assert_eq!(view.balance_read_only.as_deref(), Some("4,182.55"));
        let usage = view.usage.expect("an Edit quotes its use");
        assert!(
            usage
                .notice
                .starts_with("Opened Mar 2019 \u{b7} 312 transactions.")
        );
        assert_eq!((usage.transactions, usage.budgets), (312, 3));

        // Tab skips the fixed Unit and Opening balance; focus and typing are refused.
        send(
            &mut form,
            events![
                AccountFormEvent::Focus(AccountField::Type),
                AccountFormEvent::Input(DialogInput::NextField),
            ],
        );
        assert_eq!(form.view_model().focused, AccountField::AccountNumber);
        send(
            &mut form,
            events![
                AccountFormEvent::Focus(AccountField::Unit),
                balance("9"),
                AccountFormEvent::Unit(UnitId::SEED_BTC),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.focused, AccountField::AccountNumber);
        assert_eq!(view.opening_balance.text, "");
        assert_eq!(view.unit.chosen, Some(UnitId::SEED_AUD));

        send(
            &mut form,
            events![name("Everyday"), AccountFormEvent::Confirm],
        );
        let saved = ports
            .borrow()
            .accounts
            .account(AccountId::seed(2))
            .expect("kept");
        assert_eq!(saved.name, "Everyday");
        assert_eq!(saved.balance.to_string(), "4182.55");
        assert!(
            AccountFormPresenter::edit(shared, AccountId::new(), today(), DialogKeys::default())
                .is_none()
        );
    }

    #[test]
    fn edit_shows_the_balance_at_its_units_precision() {
        let (ports, shared) = sample();
        let bitcoin = AccountFormPresenter::edit(
            shared.clone(),
            AccountId::seed(7),
            today(),
            DialogKeys::default(),
        )
        .expect("sample");
        assert_eq!(
            bitcoin.view_model().balance_read_only.as_deref(),
            Some("0.41200000")
        );

        for unit in &mut ports.borrow_mut().units.units {
            if unit.id == UnitId::SEED_AUD {
                unit.precision = 0;
            }
        }
        let everyday =
            AccountFormPresenter::edit(shared, AccountId::seed(2), today(), DialogKeys::default())
                .expect("sample");
        assert_eq!(
            everyday.view_model().balance_read_only.as_deref(),
            Some("4,183")
        );
    }

    #[test]
    fn edit_keeps_an_accounts_deactivated_unit_among_the_choices() {
        let (ports, shared) = sample();
        ports.borrow_mut().units.units[1].is_active = false;
        let view =
            AccountFormPresenter::edit(shared, AccountId::seed(6), today(), DialogKeys::default())
                .expect("sample")
                .view_model();

        assert_eq!(view.unit.chosen, Some(UnitId::SEED_VAS));
        assert!(view.unit.options.iter().any(|c| c.label == "VAS"));
        assert_eq!(view.unit_read_only.as_deref(), Some("VAS"));
    }

    #[test]
    fn edit_of_a_cash_account_shows_its_institution_and_a_change_of_type_keeps_it() {
        let (_, shared) = sample();
        let mut form =
            AccountFormPresenter::edit(shared, AccountId::seed(1), today(), DialogKeys::default())
                .expect("sample");
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_PERSONAL)
        );

        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Bank)],
        );
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_PERSONAL)
        );
    }

    #[test]
    fn edit_of_an_account_whose_institution_is_gone_opens_on_no_choice_until_one_is_picked() {
        let (ports, shared) = sample();
        ports
            .borrow_mut()
            .institutions
            .institutions
            .retain(|row| row.id != InstitutionId::SEED_PERSONAL);
        let view =
            AccountFormPresenter::edit(shared, AccountId::seed(1), today(), DialogKeys::default())
                .expect("sample")
                .view_model();

        assert_eq!(view.institution.chosen, None);
        assert!(!view.frame.can_confirm, "an Institution is required");
        let (ports, shared) = sample();
        ports
            .borrow_mut()
            .institutions
            .institutions
            .retain(|row| row.id != InstitutionId::SEED_AMEX);
        let mut form =
            AccountFormPresenter::edit(shared, AccountId::seed(4), today(), DialogKeys::default())
                .expect("sample");
        let view = form.view_model();
        assert_eq!(view.institution.chosen, None, "not the Type's default");
        assert!(!view.frame.can_confirm);
        send(
            &mut form,
            events![AccountFormEvent::Type(AccountType::Cash)],
        );
        assert_eq!(form.view_model().institution.chosen, None);
        send(
            &mut form,
            events![AccountFormEvent::Institution(InstitutionId::SEED_ANZ)],
        );
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn an_account_gone_under_the_edit_is_refused_onto_the_form() {
        let (ports, shared) = sample();
        let mut form =
            AccountFormPresenter::edit(shared, AccountId::seed(3), today(), DialogKeys::default())
                .expect("sample");
        ports
            .borrow_mut()
            .accounts
            .delete_account(AccountId::seed(3));

        assert_eq!(send(&mut form, events![AccountFormEvent::Confirm]), []);
        assert_eq!(
            form.view_model().error.as_deref(),
            Some("This account has since been deleted.")
        );
        send(&mut form, events![name("Typing clears it")]);
        assert_eq!(form.view_model().error, None);
    }

    #[test]
    fn cancel_closes_with_nothing_and_writes_nothing() {
        let (ports, shared) = sample();
        let before = ports.borrow().clone();
        let mut form = add(shared);

        assert_eq!(
            send(&mut form, events![name("Draft"), AccountFormEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
        assert_eq!(*ports.borrow(), before);
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        let (_, shared) = sample();
        let form = AccountFormPresenter::add(
            shared,
            "",
            today(),
            super::super::test_support::dialog_keys(),
        );

        let legend: Vec<String> = form
            .view_model()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["esc cancel", "enter confirm", "tab next field"]);
    }
}
