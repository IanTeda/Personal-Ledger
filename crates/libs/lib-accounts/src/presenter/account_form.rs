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
use lib_viper::text_field::{TextEdit, TextField, signed_decimal_amount};
use lib_viper::view::{
    Choice, DialogFrame, Hint, SelectList, SelectMove, SelectView, TextFieldView, count,
};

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
    /// A text field's whole new text, as its View's input holds it.
    Name(String),
    /// Ignored unless the text could be part of a decimal amount.
    OpeningBalance(String),
    AccountNumber(String),
    /// A select's chosen option, closing its list. Ignored when it isn't one of the options.
    Institution(InstitutionId),
    Type(AccountType),
    Unit(UnitId),
    /// A click on a select's field: focuses it and opens or closes its list. Ignored for a field
    /// that can't take focus.
    ToggleList(AccountField),
    /// Closes the open list without picking: the host's `back`.
    CloseList,
    /// A click on a field, which closes an open list. Ignored for a field that can't take focus.
    Focus(AccountField),
    Confirm,
    Cancel,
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
    institutions: Vec<Choice<InstitutionId>>,
    /// Each Institution's Usual unit, for the ones that name one.
    usual_units: Vec<(InstitutionId, UnitId)>,
    /// The Unit a new Account starts on when its Institution names no usable Usual unit.
    fallback_unit: Option<UnitId>,
    types: Vec<Choice<AccountType>>,
    units: Vec<Choice<UnitId>>,
    name: TextField,
    institution: Option<InstitutionId>,
    /// Whether the Institution is the person's pick (or an Edit's own), which a change of Type
    /// leaves alone, rather than the Type's default.
    institution_picked: bool,
    account_type: AccountType,
    unit: Option<UnitId>,
    /// Whether the Unit is the person's pick, which a change of Institution leaves alone, rather
    /// than the Institution's Usual unit.
    unit_picked: bool,
    opening_balance: TextField,
    account_number: TextField,
    focused: AccountField,
    /// The focused select's list; only one is ever open.
    list: SelectList,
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
            institution: None,
            institution_picked: false,
            institutions,
            usual_units,
            fallback_unit: unit,
            types: GROUP_ORDER
                .iter()
                .map(|account_type| Choice {
                    value: account_type.clone(),
                    label: account_type.label(),
                })
                .collect(),
            units,
            name: TextField::single_line(name.trim()),
            account_type: AccountType::Bank,
            unit,
            unit_picked: false,
            opening_balance: TextField::single_line("").accepting_text(signed_decimal_amount),
            account_number: TextField::single_line(""),
            focused: AccountField::Name,
            list: SelectList::default(),
            error: None,
        };
        form.institution = form.default_institution();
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
        if !form.units.iter().any(|choice| choice.value == account.unit)
            && let Some(code) = &unit_code
        {
            form.units.push(Choice {
                value: account.unit,
                label: code.clone(),
            });
        }
        form.account_type = account.account_type.clone();
        // An Institution that is no longer a choice opens as no choice, never as the Type's default,
        // so Save needs a pick instead of silently re-pointing the Account. It counts as picked so
        // a change of Type doesn't fill it in either.
        form.institution = form
            .institutions
            .iter()
            .any(|choice| choice.value == account.institution)
            .then_some(account.institution);
        form.institution_picked = true;
        form.unit = Some(account.unit);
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
            AccountFormEvent::Name(text) => self.name.set_text(text),
            AccountFormEvent::OpeningBalance(text) => self.set_balance(text),
            AccountFormEvent::AccountNumber(text) => self.account_number.set_text(text),
            AccountFormEvent::Institution(id) => {
                self.list.close();
                self.pick_institution(id);
            }
            AccountFormEvent::Type(account_type) => {
                self.list.close();
                self.pick_type(account_type);
            }
            AccountFormEvent::Unit(id) => {
                self.list.close();
                self.pick_unit(id);
            }
            AccountFormEvent::ToggleList(field) => {
                if self.is_skipped(field) {
                    return;
                }
                if self.focused != field {
                    self.list.close();
                    self.focused = field;
                }
                match field {
                    AccountField::Institution => self
                        .list
                        .toggle(&self.institutions, self.institution.as_ref()),
                    AccountField::Type => {
                        self.list.toggle(&self.types, Some(&self.account_type));
                    }
                    AccountField::Unit => self.list.toggle(&self.units, self.unit.as_ref()),
                    _ => {}
                }
            }
            AccountFormEvent::CloseList => {
                self.list.close();
            }
            AccountFormEvent::Focus(field) => {
                if !self.is_skipped(field) {
                    self.list.close();
                    self.focused = field;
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

    /// Closes the open select's list without picking: the host's `back`.
    fn close_open_select(&mut self) -> bool {
        let open = self.list.is_open();
        if open {
            self.error = None;
            self.list.close();
        }
        open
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
                // Leaving a select commits an open list's highlight, as a click on it would.
                self.commit_list();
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
        match self.focused {
            AccountField::Institution => {
                if let SelectMove::Chose(id) =
                    self.list
                        .input(input, &self.institutions, self.institution.as_ref())
                {
                    self.pick_institution(id);
                }
            }
            AccountField::Type => {
                if let SelectMove::Chose(account_type) =
                    self.list
                        .input(input, &self.types, Some(&self.account_type))
                {
                    self.pick_type(account_type);
                }
            }
            AccountField::Unit => {
                if let SelectMove::Chose(id) =
                    self.list.input(input, &self.units, self.unit.as_ref())
                {
                    self.pick_unit(id);
                }
            }
            _ => {}
        }
    }

    /// Closes the focused select's list, picking its highlight when it was open.
    fn commit_list(&mut self) {
        match self.focused {
            AccountField::Institution => {
                if let Some(id) = self.list.commit(&self.institutions) {
                    self.pick_institution(id);
                }
            }
            AccountField::Type => {
                if let Some(account_type) = self.list.commit(&self.types) {
                    self.pick_type(account_type);
                }
            }
            AccountField::Unit => {
                if let Some(id) = self.list.commit(&self.units) {
                    self.pick_unit(id);
                }
            }
            _ => {
                self.list.close();
            }
        }
    }

    /// Applies `edit` to the focused text field's text, through the same checks as its event.
    fn edit_text(&mut self, edit: TextEdit) {
        match self.focused {
            AccountField::Name => self.name.edit(edit),
            AccountField::OpeningBalance => {
                if self.editing.is_none() {
                    // The field's rule drops a second `.` or `-` and keeps the rest, but it can't
                    // see where a `-` goes, so an edit leaving one past the start leaves the field
                    // as it was.
                    let before = self.opening_balance.clone();
                    self.opening_balance.edit(edit);
                    if !accepts_balance_text(self.opening_balance.text()) {
                        self.opening_balance = before;
                    }
                }
            }
            AccountField::AccountNumber => self.account_number.edit(edit),
            AccountField::Institution | AccountField::Type | AccountField::Unit => {}
        }
    }

    /// The whole balance, through the field's rule as a paste over all of it would be, and then
    /// the whole-amount check its edits get.
    fn set_balance(&mut self, text: String) {
        if self.editing.is_none() {
            let mut balance = self.opening_balance.clone();
            balance.set_text("");
            balance.edit(TextEdit::Paste(text));
            if accepts_balance_text(balance.text()) {
                self.opening_balance = balance;
            }
        }
    }

    fn pick_institution(&mut self, id: InstitutionId) {
        if self.institutions.iter().any(|choice| choice.value == id) {
            self.institution = Some(id);
            self.institution_picked = true;
            self.follow_usual_unit();
        }
    }

    fn pick_type(&mut self, account_type: AccountType) {
        if self.types.iter().any(|choice| choice.value == account_type) {
            self.account_type = account_type;
            if !self.institution_picked {
                self.institution = self.default_institution();
                self.follow_usual_unit();
            }
        }
    }

    fn pick_unit(&mut self, id: UnitId) {
        if self.editing.is_none() && self.units.iter().any(|choice| choice.value == id) {
            self.unit = Some(id);
            self.unit_picked = true;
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
            institution: SelectView {
                label: lib_locale::msg::column_institution(),
                options: self.institutions.clone(),
                chosen: self.institution,
                focused: focus(AccountField::Institution),
            },
            account_type: SelectView {
                label: lib_locale::msg::column_type(),
                options: self.types.clone(),
                chosen: Some(self.account_type.clone()),
                focused: focus(AccountField::Type),
            },
            unit: SelectView {
                label: lib_locale::msg::column_unit(),
                options: self.units.clone(),
                chosen: self.unit,
                focused: focus(AccountField::Unit),
            },
            unit_read_only: self.editing.as_ref().map(|editing| editing.unit.clone()),
            opening_balance: self.opening_balance_view(),
            balance_read_only: self.editing.as_ref().map(|editing| {
                format_amount(&editing.balance, balance_style(editing.precision)).text
            }),
            account_number: self.account_number_view(),
            list: self.list,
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
        let is_cash = self.account_type == AccountType::Cash;
        self.institutions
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
            .and_then(|institution| {
                self.usual_units
                    .iter()
                    .find(|(id, _)| *id == institution)
                    .map(|(_, unit)| *unit)
            })
            .filter(|unit| self.units.iter().any(|choice| choice.value == *unit));
        self.unit = usual.or(self.fallback_unit);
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
            && self.unit.is_some()
            && self.institution.is_some()
            && self.balance().is_some()
    }

    /// The Name, Institution, Type and Account number to write.
    fn draft(&self) -> Option<AccountDraft> {
        let institution = self.institution?;
        let number = self.account_number.text().trim();
        Some(AccountDraft {
            name: self.name.text().trim().to_string(),
            institution,
            account_type: self.account_type.clone(),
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
                let (Some(unit), Some(mut balance)) = (self.unit, self.balance()) else {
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

/// Whether `text` could be the start of a decimal amount: digits, at most one `.`, and a `-` only
/// at the start.
fn accepts_balance_text(text: &str) -> bool {
    text.chars()
        .enumerate()
        .all(|(at, ch)| ch.is_ascii_digit() || ch == '.' || (ch == '-' && at == 0))
        && text.matches('.').count() <= 1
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

    fn name(text: &str) -> AccountFormEvent {
        AccountFormEvent::Name(text.to_string())
    }

    fn balance(text: &str) -> AccountFormEvent {
        AccountFormEvent::OpeningBalance(text.to_string())
    }

    fn add(shared: SharedPorts) -> AccountFormPresenter {
        AccountFormPresenter::add(shared, "", today(), DialogKeys::default())
    }

    #[test]
    fn its_text_field_follows_the_focus_through_the_text_fields() {
        let (_, shared) = sample();
        let mut form = add(shared);
        let label = |form: &AccountFormPresenter| form.text_field().map(|field| field.label);
        send(&mut form, vec![name("Wallet")]);
        assert_eq!(label(&form).as_deref(), Some("Name"));
        send(&mut form, vec![AccountFormEvent::Focus(AccountField::Type)]);
        assert_eq!(label(&form), None, "the Type is a select");
        send(
            &mut form,
            vec![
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
            vec![AccountFormEvent::Focus(AccountField::AccountNumber)],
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
    fn a_click_toggles_one_list_at_a_time_and_back_or_a_focus_click_closes_it() {
        let (_, shared) = sample();
        let mut form = add(shared);

        send(
            &mut form,
            vec![AccountFormEvent::ToggleList(AccountField::Unit)],
        );
        assert!(form.view_model().list.is_open());
        assert_eq!(form.view_model().focused, AccountField::Unit);
        send(
            &mut form,
            vec![AccountFormEvent::ToggleList(AccountField::Type)],
        );
        let view = form.view_model();
        assert_eq!(view.focused, AccountField::Type);
        assert!(view.list.is_open(), "the Type's list, the Unit's closed");
        send(&mut form, vec![AccountFormEvent::CloseList]);
        assert!(!form.view_model().list.is_open());
        send(
            &mut form,
            vec![
                AccountFormEvent::ToggleList(AccountField::Institution),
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
            vec![name("Tin"), AccountFormEvent::Type(AccountType::Cash)],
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
        send(&mut form, vec![AccountFormEvent::Type(AccountType::Loan)]);
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_ANZ)
        );

        send(
            &mut form,
            vec![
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
            vec![
                name("Float"),
                AccountFormEvent::Institution(InstitutionId::SEED_AMEX),
                AccountFormEvent::Type(AccountType::Cash),
            ],
        );
        assert_eq!(
            form.view_model().institution.chosen,
            Some(InstitutionId::SEED_AMEX)
        );

        send(&mut form, vec![AccountFormEvent::Confirm]);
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
            vec![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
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
            vec![AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD)],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_VAS));

        send(
            &mut form,
            vec![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_AUD));

        send(
            &mut form,
            vec![
                AccountFormEvent::Unit(UnitId::SEED_AUD),
                AccountFormEvent::Institution(InstitutionId::SEED_VANGUARD),
            ],
        );
        assert_eq!(form.view_model().unit.chosen, Some(UnitId::SEED_AUD));
    }

    #[test]
    fn a_change_of_type_that_moves_the_institution_moves_the_unit_too() {
        let (ports, shared) = sample();
        give_usual_unit(&ports, InstitutionId::SEED_PERSONAL, UnitId::SEED_VAS);
        let mut form = add(shared);

        send(&mut form, vec![AccountFormEvent::Type(AccountType::Cash)]);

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
            vec![AccountFormEvent::Institution(InstitutionId::SEED_AMEX)],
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
            vec![name("Tin"), AccountFormEvent::Type(AccountType::Cash)],
        );

        let view = form.view_model();
        assert_eq!(view.institution.chosen, None);
        assert!(!view.frame.can_confirm, "an Institution is required");
        send(
            &mut form,
            vec![AccountFormEvent::Institution(InstitutionId::SEED_WESTPAC)],
        );
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn a_form_confirms_only_with_a_name_a_unit_and_a_parseable_balance() {
        let (_, shared) = sample();
        let mut form = add(shared);
        assert!(!form.view_model().frame.can_confirm);
        send(&mut form, vec![name("   ")]);
        assert!(
            !form.view_model().frame.can_confirm,
            "a blank name only waits"
        );
        send(&mut form, vec![name("Savings")]);
        assert!(form.view_model().frame.can_confirm);
        send(&mut form, vec![balance("-")]);
        assert!(
            !form.view_model().frame.can_confirm,
            "a lone minus isn't an amount"
        );
        assert_eq!(send(&mut form, vec![AccountFormEvent::Confirm]), []);
        send(&mut form, vec![balance("-5")]);
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn the_opening_balance_only_takes_what_can_be_part_of_a_decimal_amount() {
        let (_, shared) = sample();
        let mut form = add(shared);
        for (text, kept) in [
            ("1a", "1"),
            ("1.2.3", "1.23"),
            ("1-", "12"),
            ("--1", "-1"),
            ("x", ""),
        ] {
            send(&mut form, vec![balance("12"), balance(text)]);
            assert_eq!(form.view_model().opening_balance.text, kept, "{text}");
        }
        send(&mut form, vec![balance("-12.50")]);
        assert_eq!(form.view_model().opening_balance.text, "-12.50");
    }

    /// Adds an Account named `name` on `unit` with `typed` as its opening balance, and returns the
    /// balance it was stored with.
    fn added_balance(shared: &SharedPorts, name_text: &str, unit: UnitId, typed: &str) -> String {
        let mut form = add(shared.clone());
        send(
            &mut form,
            vec![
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
            vec![
                name("Rainy Day"),
                balance("1500"),
                AccountFormEvent::AccountNumber(" 42 ".into()),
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
            vec![
                AccountFormEvent::Focus(AccountField::Type),
                AccountFormEvent::Input(DialogInput::NextField),
            ],
        );
        assert_eq!(form.view_model().focused, AccountField::AccountNumber);
        send(
            &mut form,
            vec![
                AccountFormEvent::Focus(AccountField::Unit),
                balance("9"),
                AccountFormEvent::Unit(UnitId::SEED_BTC),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.focused, AccountField::AccountNumber);
        assert_eq!(view.opening_balance.text, "");
        assert_eq!(view.unit.chosen, Some(UnitId::SEED_AUD));

        send(&mut form, vec![name("Everyday"), AccountFormEvent::Confirm]);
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

        send(&mut form, vec![AccountFormEvent::Type(AccountType::Bank)]);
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
        send(&mut form, vec![AccountFormEvent::Type(AccountType::Cash)]);
        assert_eq!(form.view_model().institution.chosen, None);
        send(
            &mut form,
            vec![AccountFormEvent::Institution(InstitutionId::SEED_ANZ)],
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

        assert_eq!(send(&mut form, vec![AccountFormEvent::Confirm]), []);
        assert_eq!(
            form.view_model().error.as_deref(),
            Some("This account has since been deleted.")
        );
        send(&mut form, vec![name("Typing clears it")]);
        assert_eq!(form.view_model().error, None);
    }

    #[test]
    fn cancel_closes_with_nothing_and_writes_nothing() {
        let (ports, shared) = sample();
        let before = ports.borrow().clone();
        let mut form = add(shared);

        assert_eq!(
            send(&mut form, vec![name("Draft"), AccountFormEvent::Cancel]),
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
