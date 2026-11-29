//! The Add and Edit institution Dialog (2e, 16e): Name, Products as a multi-select and the Usual
//! unit as a select. Edit is the same form opened on one Institution, pre-filled, its Products
//! split back into chips.
//!
//! - Name is the only text field, so it holds the typing; `Tab` moves between it and the Usual
//!   unit select.
//! - The Usual unit is optional: a None choice, then the active Units. An Institution already
//!   naming a Unit since deactivated keeps it listed, so Edit never drops what it cannot show.
//! - Confirming needs a name and at least one Product. The Products join in the order picked, with
//!   the same separator the table's cells use.
//! - A refusal from the Interactor shows under the name until the name is edited.
//! - A confirm raises its own Toast before it closes the Dialog.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent};
use lib_viper::text_field::TextField;
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView};

use lib_core::{InstitutionId, UnitId};

use crate::interactor::{AddInstitution, EditInstitution};
use crate::protocols::{InstitutionsOutcome, SharedPorts};
use crate::{Error, InstitutionDraft, msg};

/// The Products the Dialog offers (`GLOSSARY.md`'s Products), enough that every seeded
/// Institution's label is made of them. Not `lib_core::AccountType`, which classes an Account:
/// a Product never limits which Accounts may name the Institution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstitutionProduct {
    Savings,
    Offset,
    CreditCard,
    Loan,
    Investment,
    Crypto,
    Retirement,
    Cash,
}

impl InstitutionProduct {
    /// In the order the Dialog draws them.
    pub const ALL: [Self; 8] = [
        Self::Savings,
        Self::Offset,
        Self::CreditCard,
        Self::Loan,
        Self::Investment,
        Self::Crypto,
        Self::Retirement,
        Self::Cash,
    ];

    /// The part stored in an Institution's label: the same in every Locale, so a Ledger made in one
    /// Locale reads the same in another. The chip's own text is `label`.
    pub const fn canonical(self) -> &'static str {
        match self {
            Self::Savings => "savings",
            Self::Offset => "offset",
            Self::CreditCard => "credit card",
            Self::Loan => "loan",
            Self::Investment => "investment",
            Self::Crypto => "crypto",
            Self::Retirement => "retirement",
            Self::Cash => "cash",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Savings => msg::institutions_product_savings(),
            Self::Offset => msg::institutions_product_offset(),
            Self::CreditCard => msg::institutions_product_credit_card(),
            Self::Loan => msg::institutions_product_loan(),
            Self::Investment => msg::institutions_product_investment(),
            Self::Crypto => msg::institutions_product_crypto(),
            Self::Retirement => msg::institutions_product_retirement(),
            Self::Cash => msg::institutions_product_cash(),
        }
    }
}

/// The fields that take focus, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstitutionField {
    Name,
    UsualUnit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstitutionFormEvent {
    /// A Dialog command or typed key. What it means is the focused field's: `select` and `submit`
    /// confirm a valid form, except that `select` on the Usual unit opens its list and picks from
    /// it; typing edits the name and goes nowhere on the select; the arrows step the select; the
    /// field keys move focus, committing an open list's highlight.
    Input(DialogInput),
    /// A click on the Usual unit: on its field, which focuses it and opens or closes its list, on
    /// a row of its open list, or outside that list.
    Select(InstitutionField, SelectEvent),
    /// A click on a field, which commits an open list's highlight.
    Focus(InstitutionField),
    /// A chip: checked becomes unchecked and back.
    ToggleProduct(InstitutionProduct),
    Confirm,
    Cancel,
}

/// One Product chip as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductChip {
    pub product: InstitutionProduct,
    pub label: String,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstitutionFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    pub usual_unit: SelectView<Option<UnitId>>,
    /// The Usual unit's list: open, and its highlight.
    pub usual_unit_list: SelectList,
    pub focused: InstitutionField,
    /// Why the last confirm was refused, until the name changes.
    pub name_error: Option<String>,
    pub products_label: String,
    pub products: Vec<ProductChip>,
    /// Edit, rather than Add.
    pub editing: bool,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct InstitutionFormPresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    /// The Institution being edited, `None` when adding.
    editing: Option<InstitutionId>,
    name: TextField,
    /// The label's parts in stored order. A part that is no chip is kept as it was, so Edit never
    /// drops or reorders what it cannot show.
    products: Vec<String>,
    /// The Usual unit, `None` for none, over the options read when the Dialog opens: None, then
    /// the active Units.
    usual_unit: Select<Option<UnitId>>,
    focused: InstitutionField,
    /// The last refusal, with the name it refused.
    refusal: Option<(String, Error)>,
}

impl InstitutionFormPresenter {
    /// The select `field` is, `None` for a text field.
    fn select(&self, field: InstitutionField) -> Option<&dyn AnySelect> {
        (field == InstitutionField::UsualUnit).then_some(&self.usual_unit as &dyn AnySelect)
    }

    /// [`Self::select`] for a write.
    fn select_mut(&mut self, field: InstitutionField) -> Option<&mut dyn AnySelect> {
        (field == InstitutionField::UsualUnit).then_some(&mut self.usual_unit as &mut dyn AnySelect)
    }

    /// A fresh Add form: no name and Savings checked. `keys` are the Dialog keymap's chords, which
    /// its hints show.
    pub fn add(ports: SharedPorts, keys: DialogKeys) -> Self {
        let units = unit_choices(&ports, None);
        Self {
            ports,
            keys,
            editing: None,
            name: TextField::single_line(""),
            products: vec![InstitutionProduct::Savings.canonical().to_string()],
            usual_unit: Select::new(units, Some(None)),
            focused: InstitutionField::Name,
            refusal: None,
        }
    }

    /// An Edit form on Institution `id`, filled with its name and Products. `None` when it is no
    /// longer on the Ledger.
    pub fn edit(ports: SharedPorts, id: InstitutionId, keys: DialogKeys) -> Option<Self> {
        let institution = ports.borrow().institutions().institution(id)?;
        let products = institution
            .products
            .split(PRODUCTS_SEPARATOR)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect();
        let units = unit_choices(&ports, institution.usual_unit);
        Some(Self {
            ports,
            keys,
            editing: Some(id),
            name: TextField::single_line(institution.name),
            products,
            usual_unit: Select::new(units, Some(institution.usual_unit)),
            focused: InstitutionField::Name,
            refusal: None,
        })
    }
}

impl Presenter for InstitutionFormPresenter {
    type Event = InstitutionFormEvent;
    type ViewModel = InstitutionFormViewModel;
    type Router<'r> = dyn DialogRouter<InstitutionsOutcome> + 'r;

    fn handle(&mut self, event: InstitutionFormEvent, router: &mut Self::Router<'_>) {
        match event {
            InstitutionFormEvent::Input(input) => self.input(input, router),
            InstitutionFormEvent::Select(InstitutionField::UsualUnit, event) => {
                if event == SelectEvent::Toggle {
                    self.focus(InstitutionField::UsualUnit);
                }
                self.usual_unit.event(event);
            }
            InstitutionFormEvent::Select(InstitutionField::Name, _) => {}
            InstitutionFormEvent::Focus(field) => self.focus(field),
            InstitutionFormEvent::ToggleProduct(product) => {
                match self
                    .products
                    .iter()
                    .position(|chosen| chosen == product.canonical())
                {
                    Some(at) => {
                        self.products.remove(at);
                    }
                    None => self.products.push(product.canonical().to_string()),
                }
            }
            InstitutionFormEvent::Confirm => self.save(router),
            InstitutionFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> InstitutionFormViewModel {
        InstitutionFormViewModel {
            frame: DialogFrame {
                title: if self.editing.is_some() {
                    msg::institutions_edit_title()
                } else {
                    msg::institutions_add_title()
                },
                submit: if self.editing.is_some() {
                    msg::institutions_edit_submit()
                } else {
                    msg::institutions_add_submit()
                },
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            usual_unit: self.usual_unit.view(
                msg::institutions_usual_unit_label(),
                self.focused == InstitutionField::UsualUnit,
            ),
            usual_unit_list: self.usual_unit.list(),
            focused: self.focused,
            name_error: self
                .refusal
                .as_ref()
                .filter(|(refused, _)| refused == self.name.text())
                .map(|(_, refusal)| refusal_text(refusal)),
            products_label: msg::institutions_products(),
            products: InstitutionProduct::ALL
                .into_iter()
                .map(|product| ProductChip {
                    product,
                    label: product.label(),
                    checked: self.products.iter().any(|part| part == product.canonical()),
                })
                .collect(),
            editing: self.editing.is_some(),
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for InstitutionFormPresenter {
    type Outcome = InstitutionsOutcome;

    fn input_event(input: DialogInput) -> InstitutionFormEvent {
        InstitutionFormEvent::Input(input)
    }

    fn confirm_event() -> InstitutionFormEvent {
        InstitutionFormEvent::Confirm
    }

    fn cancel_event() -> InstitutionFormEvent {
        InstitutionFormEvent::Cancel
    }

    /// A name and at least one Product: both required.
    fn can_confirm(&self) -> bool {
        !self.name.text().trim().is_empty() && !self.products.is_empty()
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

impl InstitutionFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            msg::institutions_name_label(),
            msg::institutions_name_placeholder(),
            self.focused == InstitutionField::Name,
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

    /// Reads `input` for the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<InstitutionsOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField | DialogInput::PreviousField, _) => {
                self.leave_focused();
                self.focused = match self.focused {
                    InstitutionField::Name => InstitutionField::UsualUnit,
                    InstitutionField::UsualUnit => InstitutionField::Name,
                };
            }
            (DialogInput::Submit, _) | (DialogInput::Select, InstitutionField::Name) => {
                self.save(router);
            }
            (_, InstitutionField::UsualUnit) => {
                // A select swallows typing, so it never reaches the name.
                self.usual_unit.input(input);
            }
            (input, InstitutionField::Name) => {
                if let DialogInput::Text(edit) = input {
                    self.name.edit(edit);
                }
            }
        }
    }

    /// Focus moves to `field`, committing the select losing it.
    fn focus(&mut self, field: InstitutionField) {
        if field != self.focused {
            self.leave_focused();
        }
        self.focused = field;
    }

    fn leave_focused(&mut self) {
        if self.focused == InstitutionField::UsualUnit {
            self.usual_unit.leave();
        }
    }

    fn save(&mut self, router: &mut dyn DialogRouter<InstitutionsOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let draft = InstitutionDraft {
            name: self.name.text().to_owned(),
            products: self.products.join(PRODUCTS_SEPARATOR),
            usual_unit: self.usual_unit.chosen().copied().flatten(),
        };
        let saved = {
            let mut ports = self.ports.borrow_mut();
            match self.editing {
                Some(id) => EditInstitution { id, draft }.run(ports.institutions_mut()),
                None => AddInstitution(draft).run(ports.institutions_mut()),
            }
        };
        match saved {
            Ok(institution) => {
                router.notify(Notice::Changed(if self.editing.is_some() {
                    msg::institutions_changed_edited(&institution.name)
                } else {
                    msg::institutions_changed_added(&institution.name)
                }));
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    if self.editing.is_some() {
                        msg::institutions_edit_toast(&institution.name)
                    } else {
                        msg::institutions_add_toast(&institution.name)
                    },
                ));
                router.close(Some(InstitutionsOutcome {
                    id: institution.id,
                    name: institution.name,
                    next: None,
                }));
            }
            Err(refusal) => self.refusal = Some((self.name.text().to_owned(), refusal)),
        }
    }
}

/// The Usual unit's options: None, then each active Unit, then `named` if it is a deactivated Unit
/// an Institution already names.
fn unit_choices(ports: &SharedPorts, named: Option<UnitId>) -> Vec<Choice<Option<UnitId>>> {
    let units = ports.borrow().units().institution_units();
    std::iter::once(Choice {
        value: None,
        label: msg::institutions_usual_unit_none(),
    })
    .chain(
        units
            .into_iter()
            .filter(|unit| unit.is_active || Some(unit.id) == named)
            .map(|unit| Choice {
                value: Some(unit.id),
                label: unit.code,
            }),
    )
    .collect()
}

/// What joins the Products into the one label the table's cell shows.
const PRODUCTS_SEPARATOR: &str = " \u{b7} ";

/// A name refusal as the Dialog words it.
fn refusal_text(error: &Error) -> String {
    match error {
        Error::DuplicateName(name) => msg::institutions_error_name_taken(name),
        Error::NameRequired => msg::institutions_error_name_required(),
        // An add or an edit never reads Accounts, so `InUse` is a delete's refusal alone.
        Error::NotFound | Error::InUse(_) => msg::institutions_error_not_found(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{RecordingRouter, RouterCall};
    use crate::presenter::test_support::sample;
    use lib_viper::text_field::TextEdit;

    struct Form {
        presenter: InstitutionFormPresenter,
        ports: std::rc::Rc<std::cell::RefCell<crate::fake::InMemoryPorts>>,
        router: RecordingRouter,
    }

    impl Form {
        fn new() -> Self {
            let (ports, shared) = sample();
            Self {
                presenter: InstitutionFormPresenter::add(shared, DialogKeys::default()),
                ports,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: InstitutionFormEvent) -> Vec<RouterCall> {
            self.presenter.handle(event, &mut self.router);
            self.router.take()
        }

        /// A click on the row of the Usual unit's list that offers `unit`.
        fn pick_unit(&mut self, unit: Option<UnitId>) {
            let row = self
                .view()
                .usual_unit
                .options
                .iter()
                .position(|choice| choice.value == unit)
                .expect("an offered Usual unit");
            self.send(InstitutionFormEvent::Select(
                InstitutionField::UsualUnit,
                SelectEvent::Choose(row),
            ));
        }

        fn press(&mut self, input: DialogInput) -> Vec<RouterCall> {
            self.send(InstitutionFormEvent::Input(input))
        }

        fn type_keys(&mut self, text: &str) {
            for ch in text.chars() {
                self.press(DialogInput::Text(TextEdit::Insert(ch)));
            }
        }

        fn view(&self) -> InstitutionFormViewModel {
            self.presenter.view_model()
        }

        fn type_name(&mut self, name: &str) {
            for edit in lib_viper::retyped(name) {
                self.send(InstitutionFormEvent::Input(DialogInput::Text(edit)));
            }
        }
    }

    #[test]
    fn its_text_field_is_the_name_while_the_name_is_focused() {
        let mut form = Form::new();
        let field = form.presenter.text_field().expect("the name opens focused");
        assert_eq!(field.label, "Institution name");
        form.type_keys("ING");
        assert_eq!(
            form.presenter
                .text_field()
                .map(|field| field.text)
                .as_deref(),
            Some("ING")
        );

        form.press(DialogInput::NextField);
        assert_eq!(form.presenter.text_field(), None);
        form.send(InstitutionFormEvent::Focus(InstitutionField::Name));
        assert!(
            form.presenter
                .text_field()
                .is_some_and(|field| field.focused)
        );
    }

    #[test]
    fn a_fresh_form_has_savings_and_cannot_confirm() {
        let form = Form::new();
        let view = form.view();

        let checked: Vec<_> = view
            .products
            .iter()
            .filter(|chip| chip.checked)
            .map(|chip| chip.product)
            .collect();
        assert_eq!(checked, [InstitutionProduct::Savings]);
        assert!(!view.frame.can_confirm);
        assert_eq!(view.frame.title, "Add institution");
    }

    #[test]
    fn the_form_offers_the_eight_products_in_order() {
        let labels: Vec<_> = Form::new()
            .view()
            .products
            .into_iter()
            .map(|chip| chip.label)
            .collect();

        assert_eq!(
            labels,
            [
                "savings",
                "offset",
                "credit card",
                "loan",
                "investment",
                "crypto",
                "retirement",
                "cash",
            ]
        );
        assert_eq!(Form::new().view().products_label, "Products");
    }

    #[test]
    fn every_seeded_institutions_products_are_chips() {
        let labels: Vec<_> = InstitutionProduct::ALL
            .into_iter()
            .map(InstitutionProduct::canonical)
            .collect();

        for institution in crate::sample_institutions() {
            for product in institution.products.split(" \u{b7} ") {
                assert!(
                    labels.contains(&product),
                    "{product} of {} is not a chip",
                    institution.name
                );
            }
        }
    }

    #[test]
    fn confirming_needs_a_name_and_a_product() {
        let mut form = Form::new();
        assert!(form.send(InstitutionFormEvent::Confirm).is_empty());

        form.type_name("ANZ");
        assert!(form.view().frame.can_confirm);
        form.send(InstitutionFormEvent::ToggleProduct(
            InstitutionProduct::Savings,
        ));
        assert!(!form.view().frame.can_confirm);
        form.send(InstitutionFormEvent::ToggleProduct(
            InstitutionProduct::Savings,
        ));
        assert!(form.view().frame.can_confirm);
    }

    #[test]
    fn confirming_adds_the_institution_raises_its_toast_then_closes() {
        let mut form = Form::new();
        form.type_name(" Bank X ");
        form.send(InstitutionFormEvent::ToggleProduct(
            InstitutionProduct::Offset,
        ));

        let calls = form.send(InstitutionFormEvent::Confirm);

        let added = form
            .ports
            .borrow()
            .institutions
            .institutions
            .last()
            .cloned()
            .expect("the added row");
        assert_eq!(added.name, "Bank X");
        assert_eq!(added.products, "savings \u{b7} offset");
        assert_eq!(
            calls,
            vec![
                RouterCall::Notice(Notice::Changed("Add institution Bank X".to_string())),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Added Bank X".to_string()
                )),
                RouterCall::CloseDialog(Some(InstitutionsOutcome {
                    id: added.id,
                    name: "Bank X".to_string(),
                    next: None,
                })),
            ]
        );
    }

    #[test]
    fn a_taken_name_stays_open_with_its_refusal_until_the_name_changes() {
        let mut form = Form::new();
        let before = form.ports.borrow().institutions.institutions.len();
        form.type_name("anz banking group");

        assert!(form.send(InstitutionFormEvent::Confirm).is_empty());

        assert_eq!(
            form.view().name_error.as_deref(),
            Some("ANZ Banking Group already exists")
        );
        assert_eq!(form.ports.borrow().institutions.institutions.len(), before);
        form.type_name("anz banking group 2");
        assert_eq!(form.view().name_error, None);
    }

    fn edit_form(id: InstitutionId) -> Form {
        let (ports, shared) = sample();
        Form {
            presenter: InstitutionFormPresenter::edit(shared, id, DialogKeys::default())
                .expect("a sample Institution"),
            ports,
            router: RecordingRouter::default(),
        }
    }

    #[test]
    fn edit_opens_filled_with_the_name_and_its_products_as_ticked_chips() {
        let form = edit_form(InstitutionId::SEED_ANZ);
        let view = form.view();

        assert_eq!(view.frame.title, "Edit institution");
        assert_eq!(view.frame.submit, "Save institution");
        assert!(view.frame.can_confirm);
        assert_eq!(view.name.text, "ANZ Banking Group");
        let checked: Vec<_> = view
            .products
            .iter()
            .filter(|chip| chip.checked)
            .map(|chip| chip.product)
            .collect();
        assert_eq!(
            checked,
            [InstitutionProduct::Savings, InstitutionProduct::Offset]
        );
    }

    #[test]
    fn edit_keeps_a_part_that_is_no_chip_and_the_stored_order() {
        let (ports, shared) = sample();
        let id = InstitutionId::SEED_ANZ;
        ports
            .borrow_mut()
            .institutions
            .institutions
            .iter_mut()
            .find(|row| row.id == id)
            .expect("the ANZ row")
            .products = "wealth \u{b7} offset \u{b7} savings".to_string();
        let mut form = Form {
            presenter: InstitutionFormPresenter::edit(shared, id, DialogKeys::default())
                .expect("a sample Institution"),
            ports,
            router: RecordingRouter::default(),
        };

        form.send(InstitutionFormEvent::Confirm);
        let saved = form.ports.borrow().institutions.institutions.clone();
        let anz = saved.iter().find(|row| row.id == id).expect("the ANZ row");
        assert_eq!(anz.products, "wealth \u{b7} offset \u{b7} savings");

        form.send(InstitutionFormEvent::ToggleProduct(
            InstitutionProduct::Cash,
        ));
        form.send(InstitutionFormEvent::Confirm);
        let saved = form.ports.borrow().institutions.institutions.clone();
        let anz = saved.iter().find(|row| row.id == id).expect("the ANZ row");
        assert_eq!(
            anz.products,
            "wealth \u{b7} offset \u{b7} savings \u{b7} cash"
        );
    }

    #[test]
    fn the_stored_label_does_not_follow_the_locale_of_its_chips() {
        assert_eq!(InstitutionProduct::CreditCard.canonical(), "credit card");
    }

    #[test]
    fn edit_of_an_institution_that_is_gone_does_not_open() {
        let (_, shared) = sample();

        assert!(
            InstitutionFormPresenter::edit(shared, InstitutionId::new(), DialogKeys::default())
                .is_none()
        );
    }

    #[test]
    fn confirming_an_edit_rewrites_the_row_toasts_and_closes_on_it() {
        let mut form = edit_form(InstitutionId::SEED_AMEX);
        form.type_name("Amex");
        form.send(InstitutionFormEvent::ToggleProduct(
            InstitutionProduct::Cash,
        ));

        let calls = form.send(InstitutionFormEvent::Confirm);

        let rows = form.ports.borrow().institutions.institutions.clone();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[2].name, "Amex");
        assert_eq!(rows[2].products, "credit card \u{b7} cash");
        assert_eq!(
            calls,
            vec![
                RouterCall::Notice(Notice::Changed("Edit institution Amex".to_string())),
                RouterCall::Notice(Notice::Toast(ToastKind::Success, "Saved Amex".to_string())),
                RouterCall::CloseDialog(Some(InstitutionsOutcome {
                    id: InstitutionId::SEED_AMEX,
                    name: "Amex".to_string(),
                    next: None,
                })),
            ]
        );
    }

    #[test]
    fn an_unchanged_confirm_still_writes_and_toasts() {
        let mut form = edit_form(InstitutionId::SEED_WESTPAC);

        let calls = form.send(InstitutionFormEvent::Confirm);

        assert_eq!(calls.len(), 3);
        assert_eq!(
            form.ports.borrow().institutions.institutions[4].name,
            "Westpac Banking"
        );
    }

    #[test]
    fn a_rename_skips_its_own_id_but_not_another_holders() {
        let mut form = edit_form(InstitutionId::SEED_WESTPAC);

        form.type_name("westpac banking");
        assert_eq!(form.send(InstitutionFormEvent::Confirm).len(), 3);
        assert_eq!(
            form.ports.borrow().institutions.institutions[4].name,
            "westpac banking"
        );

        let mut form = edit_form(InstitutionId::SEED_WESTPAC);
        form.type_name("anz banking group");
        assert!(form.send(InstitutionFormEvent::Confirm).is_empty());
        assert_eq!(
            form.view().name_error.as_deref(),
            Some("ANZ Banking Group already exists")
        );
        assert_eq!(
            form.ports.borrow().institutions.institutions[4].name,
            "Westpac Banking"
        );
    }

    fn usual_labels(form: &Form) -> Vec<String> {
        form.view()
            .usual_unit
            .options
            .into_iter()
            .map(|choice| choice.label)
            .collect()
    }

    #[test]
    fn the_usual_unit_offers_none_then_the_active_units_and_starts_on_none() {
        let form = Form::new();
        form.ports.borrow_mut().units.units[1].is_active = false;
        let form = Form {
            presenter: InstitutionFormPresenter::add(form.ports.clone(), DialogKeys::default()),
            ..form
        };

        assert_eq!(usual_labels(&form), ["None", "AUD", "VAS"]);
        let view = form.view();
        assert_eq!(view.usual_unit.label, "Usual unit");
        assert_eq!(view.usual_unit.chosen, Some(None));
    }

    #[test]
    fn tab_moves_focus_between_the_name_and_the_usual_unit() {
        let mut form = Form::new();
        assert!(form.view().name.focused);

        form.press(DialogInput::NextField);
        assert!(form.view().usual_unit.focused);
        assert!(!form.view().name.focused);

        form.press(DialogInput::PreviousField);
        assert_eq!(form.view().focused, InstitutionField::Name);
    }

    #[test]
    fn typing_edits_the_name_and_goes_nowhere_on_the_select() {
        let mut form = Form::new();

        form.type_keys("ANX");
        form.press(DialogInput::Text(TextEdit::Backspace));
        form.type_keys("Z");
        assert_eq!(form.view().name.text, "ANZ");
        form.press(DialogInput::NextField);
        form.type_keys("xyz");
        form.press(DialogInput::Text(TextEdit::Backspace));
        assert_eq!(form.view().name.text, "ANZ");
        assert_eq!(form.view().usual_unit.chosen, Some(None));
    }

    #[test]
    fn select_confirms_on_the_name_and_submit_confirms_from_the_select() {
        let mut form = Form::new();
        assert!(form.press(DialogInput::Select).is_empty(), "no name yet");

        form.type_keys("ANZ");
        form.press(DialogInput::NextField);
        let opened = form.press(DialogInput::Select);
        assert!(opened.is_empty(), "select opens the list instead");
        assert!(form.view().usual_unit_list.is_open());
        form.press(DialogInput::Select);
        let calls = form.press(DialogInput::Submit);

        assert!(matches!(
            calls.as_slice(),
            [_changed, _toast, RouterCall::CloseDialog(Some(outcome))] if outcome.name == "ANZ"
        ));
    }

    #[test]
    fn the_select_opens_moves_and_picks_and_leaving_it_commits_the_highlight() {
        let mut form = Form::new();
        form.press(DialogInput::NextField);

        form.press(DialogInput::Text(TextEdit::Insert(' ')));
        assert_eq!(form.view().usual_unit_list.highlight(), Some(0), "on None");
        form.press(DialogInput::SelectNext);
        form.press(DialogInput::SelectNext);
        assert_eq!(form.view().usual_unit_list.highlight(), Some(2));
        assert_eq!(form.view().usual_unit.chosen, Some(None), "not yet picked");
        form.press(DialogInput::NextField);

        let view = form.view();
        assert!(!view.usual_unit_list.is_open());
        assert_eq!(view.focused, InstitutionField::Name);
        let options = view.usual_unit.options;
        assert_eq!(view.usual_unit.chosen, Some(options[2].value));
        form.press(DialogInput::NextField);
        form.press(DialogInput::SelectPrevious);
        assert_eq!(
            form.view().usual_unit.chosen,
            Some(options[1].value),
            "a closed select steps its value"
        );
    }

    #[test]
    fn a_click_toggles_the_list_and_a_click_away_or_a_focus_click_closes_it() {
        let mut form = Form::new();

        form.send(InstitutionFormEvent::Select(
            InstitutionField::UsualUnit,
            SelectEvent::Toggle,
        ));
        assert!(form.view().usual_unit_list.is_open());
        assert_eq!(form.view().focused, InstitutionField::UsualUnit);
        form.send(InstitutionFormEvent::Select(
            InstitutionField::UsualUnit,
            SelectEvent::Dismiss,
        ));
        assert!(!form.view().usual_unit_list.is_open());
        form.send(InstitutionFormEvent::Select(
            InstitutionField::UsualUnit,
            SelectEvent::Toggle,
        ));
        form.send(InstitutionFormEvent::Focus(InstitutionField::Name));
        assert!(!form.view().usual_unit_list.is_open());
        form.send(InstitutionFormEvent::Select(
            InstitutionField::UsualUnit,
            SelectEvent::Toggle,
        ));
        form.pick_unit(Some(UnitId::SEED_BTC));
        assert!(!form.view().usual_unit_list.is_open());
    }

    #[test]
    fn a_picked_usual_unit_is_saved_with_a_new_institution() {
        let mut form = Form::new();
        form.type_name("Broker");
        form.pick_unit(Some(UnitId::SEED_BTC));
        assert_eq!(form.view().usual_unit.chosen, Some(Some(UnitId::SEED_BTC)));

        form.send(InstitutionFormEvent::Confirm);

        let added = form
            .ports
            .borrow()
            .institutions
            .institutions
            .last()
            .cloned();
        assert_eq!(
            added.map(|institution| institution.usual_unit),
            Some(Some(UnitId::SEED_BTC))
        );
    }

    #[test]
    fn edit_opens_on_the_usual_unit_and_clearing_it_to_none_is_saved() {
        let mut form = edit_form(InstitutionId::SEED_CRYPTO_EXCHANGE);
        assert_eq!(form.view().usual_unit.chosen, Some(Some(UnitId::SEED_BTC)));

        form.pick_unit(None);
        form.send(InstitutionFormEvent::Confirm);

        let saved = form.ports.borrow().institutions.institutions.clone();
        let exchange = saved
            .iter()
            .find(|row| row.id == InstitutionId::SEED_CRYPTO_EXCHANGE)
            .expect("the exchange row");
        assert_eq!(exchange.usual_unit, None);
    }

    #[test]
    fn edit_keeps_listing_a_usual_unit_since_deactivated_but_add_does_not() {
        let (ports, shared) = sample();
        ports.borrow_mut().units.units[1].is_active = false;
        let edit = InstitutionFormPresenter::edit(
            shared.clone(),
            InstitutionId::SEED_CRYPTO_EXCHANGE,
            DialogKeys::default(),
        )
        .expect("a sample Institution");
        let add = InstitutionFormPresenter::add(shared, DialogKeys::default());

        let codes = |presenter: &InstitutionFormPresenter| -> Vec<String> {
            presenter
                .view_model()
                .usual_unit
                .options
                .into_iter()
                .map(|choice| choice.label)
                .collect()
        };
        assert_eq!(codes(&edit), ["None", "AUD", "BTC", "VAS"]);
        assert_eq!(codes(&add), ["None", "AUD", "VAS"]);
    }

    #[test]
    fn cancel_closes_with_no_outcome() {
        let mut form = Form::new();
        form.type_name("Bank X");

        assert_eq!(
            form.send(InstitutionFormEvent::Cancel),
            vec![RouterCall::CloseDialog(None)]
        );
        assert_eq!(form.ports.borrow().institutions.institutions.len(), 7);
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        let (_, shared) = sample();
        let form = InstitutionFormPresenter::add(shared, super::super::test_support::dialog_keys());

        let legend: Vec<String> = form
            .view_model()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["esc cancel", "enter confirm", "tab next field"]);
    }

    #[test]
    fn a_paste_fills_the_name_and_replaces_a_selection_but_not_on_the_select() {
        use lib_viper::text_field::TextEdit;
        let mut form = Form::new();
        let text = |edit| DialogInput::Text(edit);

        form.press(text(TextEdit::Paste("ANZ\n".into())));
        assert_eq!(form.view().name.text, "ANZ");

        form.press(text(TextEdit::SelectAll));
        form.press(text(TextEdit::Paste("Westpac".into())));
        assert_eq!(form.view().name.text, "Westpac");
        assert_eq!(form.view().name.caret, 7);

        form.press(DialogInput::NextField);
        form.press(text(TextEdit::Paste("xyz".into())));
        assert_eq!(form.view().name.text, "Westpac");
    }
}
