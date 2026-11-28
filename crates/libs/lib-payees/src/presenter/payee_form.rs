//! The Add and Edit payee Dialog (6b, 6c): one form, Edit pre-filled from the Payee.
//!
//! - The fields, in `Tab` order: Name, Default category (none, then every leaf Category), and the
//!   match-rule input beside its chips.
//! - It takes the Dialog keymap's commands and typed keys as [`DialogInput`]s and decides what each
//!   means on the focused field: `select` opens the Default category's list, picks from it, adds a
//!   rule from a rule input holding text, and otherwise confirms only a valid form; `submit`
//!   confirms a valid form from any field; leaving the select commits its list's highlight. On a
//!   select, typing does nothing; `Backspace` in the empty rule input takes the last chip back.
//! - Name is checked live against every other Payee's name and rules (ADR-0012), and its problem
//!   shows under it; a blank name only keeps Save from confirming.
//! - A rule is added from the input normalised, and ignored when blank or already a chip. One
//!   another Payee owns is refused and stays in the input, with the reason under the rules until
//!   either text changes. A refusal from the Interactor shows there too.
//!
//! The Category choices and the Payee's use are read when the Dialog opens, as it is modal and
//! nothing changes them under it.

use lib_core::{CategoryId, PayeeId};
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{
    Choice, DialogFrame, Hint, SelectList, SelectMove, SelectView, TextFieldView, count,
};

use super::refusal_text;
use crate::interactor::{AddPayee, EditPayee};
use crate::protocols::{PayeeChange, PayeesOutcome, SharedPorts};
use crate::{Error, PayeeDraft, alias_owner, clean_name, msg, normalise_alias};

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PayeeField {
    #[default]
    Name,
    DefaultCategory,
    /// The match-rule input beside **+ add**.
    Rule,
}

impl PayeeField {
    const ORDER: [Self; 3] = [Self::Name, Self::DefaultCategory, Self::Rule];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayeeFormEvent {
    /// A Dialog keymap command or a typed key, meaning what the focused field makes it.
    Input(DialogInput),
    /// A click on a row of the Default category's open list: picks it and closes the list.
    Category(Option<CategoryId>),
    /// A click on the Default category's field: focuses it and opens or closes its list.
    ToggleCategories,
    /// Closes the Default category's open list without picking: the host's `back`.
    CloseCategories,
    /// **+ add**: the input becomes a chip.
    AddRule,
    /// A chip's `✕`.
    RemoveRule(usize),
    /// A click on a field, which closes an open list.
    Focus(PayeeField),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayeeFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The name's problem, checked live.
    pub name_error: Option<String>,
    pub default_category: SelectView<Option<CategoryId>>,
    /// The Default category's list: open, and its highlight.
    pub default_category_list: SelectList,
    /// The chips, as stored.
    pub rules: Vec<String>,
    /// The neutral chip shown while there are none.
    pub no_rules: String,
    /// The rule input, labelled as the rules field.
    pub rule_input: TextFieldView,
    pub rule_add: String,
    /// Why the last rule or confirm was refused.
    pub rule_error: Option<String>,
    pub callout: Callout,
    /// Edit, rather than Add.
    pub editing: bool,
    pub focused: PayeeField,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// The note under the fields: how rules match, or on Edit, while Splits carry the Payee, the
/// handoff's usage warning in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callout {
    pub text: String,
    pub warning: bool,
}

/// The Payee an Edit saves: its id, the stored name the title keeps while Name is retyped, and
/// how many Splits carry it.
struct Editing {
    id: PayeeId,
    name: String,
    splits: usize,
}

pub struct PayeeFormPresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    editing: Option<Editing>,
    categories: Vec<Choice<Option<CategoryId>>>,
    name: TextField,
    category: Option<CategoryId>,
    rules: Vec<String>,
    rule_input: TextField,
    focused: PayeeField,
    /// The Default category's list.
    list: SelectList,
    error: Option<Error>,
}

impl PayeeFormPresenter {
    /// A fresh Add form: no name, no Default category, no rules. `keys` are the Dialog keymap's
    /// chords, which its hints show.
    pub fn add(ports: SharedPorts, keys: DialogKeys) -> Self {
        let categories = Self::choices(&ports);
        Self {
            ports,
            keys,
            editing: None,
            categories,
            name: TextField::single_line(""),
            category: None,
            rules: Vec::new(),
            rule_input: TextField::single_line(""),
            focused: PayeeField::Name,
            list: SelectList::default(),
            error: None,
        }
    }

    /// The Edit form pre-filled from Payee `id`, or `None` when it is gone. A Default category
    /// that is no longer a leaf opens as none.
    pub fn edit(ports: SharedPorts, id: PayeeId, keys: DialogKeys) -> Option<Self> {
        let (payee, splits) = {
            let ports = ports.borrow();
            (
                ports.payees().payee(id)?,
                ports.usage().payee_usage(id).splits,
            )
        };
        let mut form = Self::add(ports, keys);
        form.category = payee
            .default_category
            .filter(|chosen| form.categories.iter().any(|c| c.value == Some(*chosen)));
        form.name = TextField::single_line(payee.name.clone());
        form.rules = payee.aliases;
        form.editing = Some(Editing {
            id,
            name: payee.name,
            splits,
        });
        Some(form)
    }

    fn choices(ports: &SharedPorts) -> Vec<Choice<Option<CategoryId>>> {
        let categories = ports.borrow().categories().payee_categories();
        std::iter::once(Choice {
            value: None,
            label: msg::payees_category_none(),
        })
        .chain(categories.into_iter().map(|category| Choice {
            value: Some(category.id),
            label: category.label,
        }))
        .collect()
    }
}

impl Presenter for PayeeFormPresenter {
    type Event = PayeeFormEvent;
    type ViewModel = PayeeFormViewModel;
    type Router<'r> = dyn DialogRouter<PayeesOutcome> + 'r;

    fn handle(&mut self, event: PayeeFormEvent, router: &mut Self::Router<'_>) {
        match event {
            PayeeFormEvent::Input(input) => self.input(input, router),
            PayeeFormEvent::Category(id) => {
                self.list.close();
                if self.categories.iter().any(|choice| choice.value == id) {
                    self.category = id;
                }
            }
            PayeeFormEvent::ToggleCategories => {
                self.focused = PayeeField::DefaultCategory;
                self.list.toggle(&self.categories, Some(&self.category));
            }
            PayeeFormEvent::CloseCategories => {
                self.list.close();
            }
            PayeeFormEvent::AddRule => {
                self.focused = PayeeField::Rule;
                self.add_rule();
            }
            PayeeFormEvent::RemoveRule(index) => {
                if index < self.rules.len() {
                    self.rules.remove(index);
                }
            }
            PayeeFormEvent::Focus(field) => {
                self.list.close();
                self.focused = field;
            }
            PayeeFormEvent::Confirm => self.save(router),
            PayeeFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> PayeeFormViewModel {
        let (title, submit) = match &self.editing {
            Some(editing) => (
                msg::payees_edit_title(&editing.name),
                msg::payees_edit_submit(),
            ),
            None => (msg::payees_add_title(), msg::payees_add_submit()),
        };
        let callout = match &self.editing {
            Some(editing) if editing.splits > 0 => Callout {
                text: msg::payees_edit_usage_callout(count(editing.splits)),
                warning: true,
            },
            _ => Callout {
                text: msg::payees_rules_callout(),
                warning: false,
            },
        };
        PayeeFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            name_error: match self.clean_name() {
                Err(Error::NameRequired) | Ok(_) => None,
                Err(error) => Some(refusal_text(&error)),
            },
            default_category: SelectView {
                label: msg::payees_field_default_category(),
                options: self.categories.clone(),
                chosen: Some(self.category),
                focused: self.focused == PayeeField::DefaultCategory,
            },
            default_category_list: self.list,
            rules: self.rules.clone(),
            no_rules: msg::payees_no_rules(),
            rule_input: self.rule_view(),
            rule_add: msg::payees_rule_add("+"),
            rule_error: self.error.as_ref().map(refusal_text),
            callout,
            editing: self.editing.is_some(),
            focused: self.focused,
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for PayeeFormPresenter {
    type Outcome = PayeesOutcome;

    fn input_event(input: DialogInput) -> PayeeFormEvent {
        PayeeFormEvent::Input(input)
    }

    fn confirm_event() -> PayeeFormEvent {
        PayeeFormEvent::Confirm
    }

    fn cancel_event() -> PayeeFormEvent {
        PayeeFormEvent::Cancel
    }

    /// Whether a confirm would save: the view model's `frame.can_confirm`, without building the
    /// rest of it.
    fn can_confirm(&self) -> bool {
        self.clean_name().is_ok()
    }

    /// Closes the Default category's open list without picking: the host's `back`.
    fn close_open_select(&mut self) -> bool {
        let open = self.list.is_open();
        if open {
            self.list.close();
        }
        open
    }

    /// The name or the match-rule input, whichever is focused.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            PayeeField::Name => Some(self.name_view()),
            PayeeField::Rule => Some(self.rule_view()),
            PayeeField::DefaultCategory => None,
        }
    }
}

impl PayeeFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::payees_name_placeholder(),
            self.focused == PayeeField::Name,
        )
    }

    fn rule_view(&self) -> TextFieldView {
        let placeholder = if self.editing.is_some() {
            msg::payees_edit_rule_placeholder()
        } else {
            msg::payees_rule_placeholder()
        };
        self.rule_input.view(
            msg::payees_field_match_rules(),
            placeholder,
            self.focused == PayeeField::Rule,
        )
    }

    /// What `input` means on the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<PayeesOutcome>) {
        match (input.clone(), self.focused) {
            (DialogInput::NextField, _) => self.move_focus(1),
            (DialogInput::PreviousField, _) => self.move_focus(PayeeField::ORDER.len() - 1),
            (DialogInput::Submit, _) => self.save(router),
            (_, PayeeField::DefaultCategory) => {
                // A select swallows typing, so it never reaches another field.
                if let SelectMove::Chose(id) =
                    self.list
                        .input(input, &self.categories, Some(&self.category))
                {
                    self.category = id;
                }
            }
            (DialogInput::Select, PayeeField::Rule) if !self.rule_input.is_empty() => {
                self.add_rule();
            }
            (input, PayeeField::Rule)
                if input == DialogInput::Text(TextEdit::Backspace)
                    && self.rule_input.is_empty() =>
            {
                self.rules.pop();
                self.error = None;
            }
            (DialogInput::Select, _) => self.save(router),
            (input, field) => {
                if let DialogInput::Text(edit) = input {
                    self.text_mut(field).edit(edit);
                    self.error = None;
                }
            }
        }
    }

    /// Moves focus `by` fields along the `Tab` order, wrapping. Leaving the select commits an
    /// open list's highlight, as a click on it would.
    fn move_focus(&mut self, by: usize) {
        if let Some(id) = self.list.commit(&self.categories) {
            self.category = id;
        }
        let order = PayeeField::ORDER;
        let at = order.iter().position(|f| *f == self.focused).unwrap_or(0);
        self.focused = order[(at + by) % order.len()];
    }

    /// The text field `field` types into; the select has none, so it never reaches here.
    fn text_mut(&mut self, field: PayeeField) -> &mut TextField {
        match field {
            PayeeField::Rule => &mut self.rule_input,
            PayeeField::Name | PayeeField::DefaultCategory => &mut self.name,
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

    fn own_id(&self) -> Option<PayeeId> {
        self.editing.as_ref().map(|editing| editing.id)
    }

    fn clean_name(&self) -> crate::Result<String> {
        let payees = self.ports.borrow().payees().payees();
        clean_name(&payees, self.own_id(), self.name.text())
    }

    /// Turns the rule input into a chip: normalised, ignored when blank or already a chip, and
    /// refused, kept in the input, when another Payee owns it.
    fn add_rule(&mut self) {
        let Some(rule) = normalise_alias(self.rule_input.text()) else {
            self.rule_input.set_text("");
            return;
        };
        let payees = self.ports.borrow().payees().payees();
        if let Some(owner) = alias_owner(&payees, &rule).filter(|p| Some(p.id) != self.own_id()) {
            self.error = Some(Error::AliasTaken {
                alias: rule,
                owner: owner.name.clone(),
            });
            return;
        }
        if !self.rules.contains(&rule) {
            self.rules.push(rule);
        }
        self.rule_input.set_text("");
        self.error = None;
    }

    fn save(&mut self, router: &mut dyn DialogRouter<PayeesOutcome>) {
        if self.clean_name().is_err() {
            return;
        }
        let draft = PayeeDraft {
            name: self.name.text().to_owned(),
            default_category: self.category,
            aliases: self.rules.clone(),
        };
        let saved = {
            let mut ports = self.ports.borrow_mut();
            let payees = ports.split_mut().payees;
            match self.own_id() {
                Some(id) => EditPayee { id, draft }.run(payees),
                None => AddPayee(draft).run(payees),
            }
        };
        match saved {
            Ok(payee) => {
                router.notify(Notice::Changed(if self.own_id().is_some() {
                    msg::payees_changed_edited(&payee.name)
                } else {
                    msg::payees_changed_added(&payee.name)
                }));
                router.close(Some(PayeesOutcome {
                    change: PayeeChange::Saved,
                    id: payee.id,
                    name: payee.name,
                }));
            }
            Err(refusal) => self.error = Some(refusal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample;
    use super::*;

    /// One event or several, so a typed field and plain events share one list.
    trait Steps {
        fn steps(self) -> Vec<PayeeFormEvent>;
    }

    impl Steps for PayeeFormEvent {
        fn steps(self) -> Vec<PayeeFormEvent> {
            vec![self]
        }
    }

    impl Steps for Vec<PayeeFormEvent> {
        fn steps(self) -> Vec<PayeeFormEvent> {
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
    use crate::{PayeeRepository as _, PayeeUse};

    fn send(form: &mut PayeeFormPresenter, events: Vec<PayeeFormEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
    fn typed_in(field: PayeeField, text: &str) -> Vec<PayeeFormEvent> {
        std::iter::once(PayeeFormEvent::Focus(field))
            .chain(
                lib_viper::retyped(text)
                    .into_iter()
                    .map(|edit| PayeeFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    fn name(text: &str) -> Vec<PayeeFormEvent> {
        typed_in(PayeeField::Name, text)
    }

    /// The Rule input takes `text` over what it holds. A Backspace in it with nothing selected takes
    /// the last chip back, so unlike `retyped` it deletes only to clear the input for `""`.
    fn rule(text: &str) -> Vec<PayeeFormEvent> {
        if text.is_empty() {
            return typed_in(PayeeField::Rule, text);
        }
        let mut events = vec![
            PayeeFormEvent::Focus(PayeeField::Rule),
            PayeeFormEvent::Input(DialogInput::Text(TextEdit::SelectAll)),
        ];
        events.extend(typing(text));
        events
    }

    fn input(input: DialogInput) -> PayeeFormEvent {
        PayeeFormEvent::Input(input)
    }

    /// `text` typed key by key into the focused field.
    fn typing(text: &str) -> Vec<PayeeFormEvent> {
        text.chars()
            .map(|ch| input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect()
    }

    const TAB: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::NextField);
    const SHIFT_TAB: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::PreviousField);
    const SELECT: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::Select);
    const SUBMIT: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::Submit);
    const DOWN: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::SelectNext);
    const UP: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::SelectPrevious);
    const BACKSPACE: PayeeFormEvent = PayeeFormEvent::Input(DialogInput::Text(TextEdit::Backspace));

    #[test]
    fn its_text_field_follows_the_focus_between_the_name_and_the_rule_input() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let label = |form: &PayeeFormPresenter| form.text_field().map(|field| field.label);

        send(&mut form, events![name("Aldi")]);
        assert_eq!(label(&form).as_deref(), Some("Name"));
        assert_eq!(
            form.text_field().map(|field| field.text).as_deref(),
            Some("Aldi")
        );
        send(&mut form, events![TAB]);
        assert_eq!(label(&form), None, "the Default category is a select");
        send(&mut form, events![TAB, rule("ALDI")]);
        let field = form.text_field().expect("the rule input is focused");
        assert_eq!(
            (field.label.as_str(), field.text.as_str()),
            ("Match rules", "ALDI")
        );
        assert!(field.focused);
    }

    #[test]
    fn a_taken_name_shows_under_the_field_and_a_blank_one_only_waits() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let view = form.view_model();
        assert_eq!(view.frame.title, "Add payee");
        assert!(!view.frame.can_confirm);
        assert_eq!(view.name_error, None);

        send(&mut form, events![name("coles")]);
        let view = form.view_model();
        assert_eq!(view.name_error.as_deref(), Some("Coles already exists"));
        assert!(!view.frame.can_confirm);
        assert_eq!(send(&mut form, events![PayeeFormEvent::Confirm]), []);

        send(&mut form, events![name("woolies")]);
        assert_eq!(
            form.view_model().name_error.as_deref(),
            Some("WOOLIES is already a match rule on Woolworths")
        );
    }

    #[test]
    fn rules_are_normalised_deduped_and_another_payees_is_refused_in_the_input() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        send(
            &mut form,
            events![
                rule(" aussie candle "),
                PayeeFormEvent::AddRule,
                rule("AUSSIE CANDLE"),
                PayeeFormEvent::AddRule,
                rule("   "),
                PayeeFormEvent::AddRule,
            ],
        );
        let view = form.view_model();
        assert_eq!(view.rules, ["AUSSIE CANDLE"]);
        assert_eq!(view.rule_input.text, "");
        assert!(view.rule_input.focused);

        send(&mut form, events![rule("woolies"), PayeeFormEvent::AddRule]);
        let view = form.view_model();
        assert_eq!(view.rules, ["AUSSIE CANDLE"]);
        assert_eq!(view.rule_input.text, "woolies");
        assert_eq!(
            view.rule_error.as_deref(),
            Some("WOOLIES is already a match rule on Woolworths")
        );
        send(&mut form, events![rule("woolie")]);
        assert_eq!(form.view_model().rule_error, None, "typing clears it");

        send(&mut form, events![rule(""), BACKSPACE]);
        assert!(
            form.view_model().rules.is_empty(),
            "backspace in the empty rule input takes the last chip back"
        );
    }

    #[test]
    fn an_add_saves_the_draft_and_closes_with_the_new_payee() {
        let (ports, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let groceries = Some(CategoryId::seed(7));

        let calls = send(
            &mut form,
            events![
                name("Corner Shop"),
                PayeeFormEvent::Category(groceries),
                rule("corner"),
                PayeeFormEvent::AddRule,
                PayeeFormEvent::Confirm,
            ],
        );

        let [
            RouterCall::Notice(_),
            RouterCall::CloseDialog(Some(outcome)),
        ] = calls.as_slice()
        else {
            panic!("expected one close, got {calls:?}");
        };
        assert_eq!(outcome.change, PayeeChange::Saved);
        let payee = ports.borrow().payees.payee(outcome.id).expect("added");
        assert_eq!(payee.name, "Corner Shop");
        assert_eq!(payee.default_category, groceries);
        assert_eq!(payee.aliases, ["CORNER"]);
    }

    #[test]
    fn the_default_category_offers_none_then_every_leaf_and_ignores_others() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let view = form.view_model().default_category;

        assert_eq!(view.options[0].value, None);
        assert_eq!(view.options[0].label, "— none, ask every time —");
        assert_eq!(view.options.len(), 10);
        assert_eq!(view.chosen, Some(None));
        assert_eq!(view.label, "Default category (optional)");

        send(
            &mut form,
            events![PayeeFormEvent::Category(Some(CategoryId::seed(6)))],
        );
        assert_eq!(
            form.view_model().default_category.chosen,
            Some(None),
            "Food is a parent, so it isn't offered"
        );
    }

    #[test]
    fn edit_prefills_the_payee_and_warns_while_splits_carry_it() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(
            PayeeId::seed(1),
            PayeeUse {
                splits: 4,
                bill_plans: 0,
            },
        );
        let mut form =
            PayeeFormPresenter::edit(shared.clone(), PayeeId::seed(1), DialogKeys::default())
                .expect("sample");
        let view = form.view_model();
        assert_eq!(view.frame.title, "Edit payee — Woolworths");
        assert_eq!(view.name.text, "Woolworths");
        assert_eq!(
            view.default_category.chosen,
            Some(Some(CategoryId::seed(7)))
        );
        assert_eq!(view.rules, ["WOOLWORTHS", "WW SUPERMARKET", "WOOLIES"]);
        assert!(view.callout.warning);
        assert!(view.callout.text.starts_with("Used by 4 transactions."));
        assert!(view.frame.can_confirm, "its own name isn't taken");

        send(
            &mut form,
            events![name("Woolies Metro"), PayeeFormEvent::Confirm],
        );
        let payee = ports.borrow().payees.payee(PayeeId::seed(1)).expect("kept");
        assert_eq!(payee.name, "Woolies Metro");
        assert_eq!(
            form.view_model().frame.title,
            "Edit payee — Woolworths",
            "the title keeps the stored name"
        );
        assert!(PayeeFormPresenter::edit(shared, PayeeId::new(), DialogKeys::default()).is_none());
    }

    #[test]
    fn a_payee_gone_under_the_edit_is_refused_onto_the_form() {
        let (ports, shared) = sample();
        let mut form = PayeeFormPresenter::edit(shared, PayeeId::seed(8), DialogKeys::default())
            .expect("sample");
        ports.borrow_mut().payees.delete_payee(PayeeId::seed(8));

        assert_eq!(send(&mut form, events![PayeeFormEvent::Confirm]), []);
        assert_eq!(
            form.view_model().rule_error.as_deref(),
            Some("This payee has since been deleted.")
        );
    }

    #[test]
    fn next_and_previous_field_move_focus_both_ways_and_cancel_closes() {
        let (ports, shared) = sample();
        let before = ports.borrow().clone();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let focused = |form: &PayeeFormPresenter| form.view_model().focused;

        send(&mut form, events![TAB]);
        assert_eq!(focused(&form), PayeeField::DefaultCategory);
        assert!(form.view_model().default_category.focused);
        send(&mut form, events![TAB]);
        assert_eq!(focused(&form), PayeeField::Rule);
        send(&mut form, events![TAB]);
        assert_eq!(focused(&form), PayeeField::Name);
        send(&mut form, events![SHIFT_TAB]);
        assert_eq!(focused(&form), PayeeField::Rule);

        assert_eq!(
            send(
                &mut form,
                events![name("Corner Shop"), PayeeFormEvent::Cancel]
            ),
            [RouterCall::CloseDialog(None)]
        );
        assert_eq!(*ports.borrow(), before, "a cancel writes nothing");
    }

    fn category_label(form: &PayeeFormPresenter) -> String {
        let view = form.view_model().default_category;
        view.options
            .iter()
            .find(|choice| Some(&choice.value) == view.chosen.as_ref())
            .map(|choice| choice.label.clone())
            .unwrap_or_default()
    }

    #[test]
    fn typing_edits_the_focused_field_and_backspace_takes_a_character_back() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        send(&mut form, typing("Zoox"));
        send(&mut form, events![BACKSPACE, UP, DOWN]);
        assert_eq!(form.view_model().name.text, "Zoo", "the arrows do nothing");
        send(&mut form, events![SHIFT_TAB]);
        send(&mut form, typing("zoo"));
        let view = form.view_model();
        assert_eq!(view.rule_input.text, "zoo");
        assert_eq!(view.name.text, "Zoo");
    }

    #[test]
    fn select_opens_the_default_category_the_arrows_move_and_select_picks() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        send(&mut form, events![TAB, DOWN]);
        assert_eq!(category_label(&form), "Dining", "a closed select steps");
        send(&mut form, typing("x"));
        assert_eq!(
            form.view_model().name.text,
            "",
            "the select swallows typing"
        );

        assert_eq!(
            send(&mut form, events![SELECT]),
            [],
            "select opens, never confirms"
        );
        let list = form.view_model().default_category_list;
        assert!(list.is_open());
        assert_eq!(list.highlight(), Some(1), "on the chosen option");
        send(&mut form, events![DOWN, DOWN]);
        assert_eq!(
            category_label(&form),
            "Dining",
            "moving the highlight picks nothing"
        );
        send(&mut form, events![SELECT]);
        assert!(!form.view_model().default_category_list.is_open());
        assert_eq!(category_label(&form), "Household");
    }

    #[test]
    fn leaving_the_select_commits_its_highlight_and_close_categories_drops_it() {
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        send(&mut form, events![TAB, SELECT, DOWN, TAB]);
        assert_eq!(category_label(&form), "Dining");
        assert_eq!(form.view_model().focused, PayeeField::Rule);

        send(&mut form, events![SHIFT_TAB, SELECT, DOWN]);
        send(&mut form, events![PayeeFormEvent::CloseCategories]);
        assert!(!form.view_model().default_category_list.is_open());
        assert_eq!(
            category_label(&form),
            "Dining",
            "a closed list picked nothing"
        );

        send(&mut form, events![PayeeFormEvent::ToggleCategories]);
        assert!(form.view_model().default_category_list.is_open());
        send(
            &mut form,
            events![PayeeFormEvent::Category(Some(CategoryId::seed(8)))],
        );
        assert!(!form.view_model().default_category_list.is_open());
        assert_eq!(category_label(&form), "Dining");
    }

    #[test]
    fn select_confirms_only_a_valid_form_and_adds_a_rule_from_a_rule_input_holding_text() {
        let (ports, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        assert_eq!(send(&mut form, events![SELECT]), [], "a blank name waits");
        send(&mut form, typing("Zoo"));
        send(&mut form, events![SHIFT_TAB]);
        send(&mut form, typing("zoox"));
        assert_eq!(send(&mut form, events![SELECT]), [], "select adds the rule");
        assert_eq!(form.view_model().rules, ["ZOOX"]);

        let calls = send(&mut form, events![SELECT]);
        let [
            RouterCall::Notice(_),
            RouterCall::CloseDialog(Some(outcome)),
        ] = calls.as_slice()
        else {
            panic!("expected one close, got {calls:?}");
        };
        let payee = ports.borrow().payees.payee(outcome.id).expect("added");
        assert_eq!(payee.name, "Zoo");
        assert_eq!(payee.aliases, ["ZOOX"]);
    }

    #[test]
    fn submit_confirms_a_valid_form_from_any_field() {
        for field in 0..3 {
            let (_, shared) = sample();
            let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
            assert_eq!(send(&mut form, events![SUBMIT]), [], "a blank name waits");
            send(&mut form, typing("Zoo"));
            send(&mut form, std::iter::repeat_n(TAB, field).collect());
            if field == 1 {
                send(&mut form, events![SELECT]);
                assert!(form.view_model().default_category_list.is_open());
            }

            let calls = send(&mut form, events![SUBMIT]);
            assert!(
                matches!(
                    calls.as_slice(),
                    [RouterCall::Notice(_), RouterCall::CloseDialog(Some(_))]
                ),
                "field {field}: {calls:?}"
            );
        }
    }

    #[test]
    fn the_legend_reads_the_dialog_keys() {
        let (_, shared) = sample();
        let form = PayeeFormPresenter::add(shared, super::super::test_support::dialog_keys());

        let legend: Vec<String> = form
            .view_model()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["esc cancel", "enter confirm", "tab next field"]);
    }

    #[test]
    fn a_paste_fills_the_focused_text_field_and_replaces_a_selection_but_not_on_the_select() {
        use lib_viper::text_field::TextEdit;
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());
        let text = |edit| input(DialogInput::Text(edit));

        send(&mut form, events![text(TextEdit::Paste("Aldi\n".into()))]);
        assert_eq!(form.view_model().name.text, "Aldi");
        send(
            &mut form,
            events![
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("IGA".into())),
            ],
        );
        assert_eq!(form.view_model().name.text, "IGA");

        send(
            &mut form,
            events![TAB, TAB, text(TextEdit::Paste("iga x".into()))],
        );
        let view = form.view_model();
        assert_eq!(view.rule_input.text, "iga x");
        assert_eq!(view.name.text, "IGA");

        send(
            &mut form,
            events![SHIFT_TAB, text(TextEdit::Paste("zz".into()))],
        );
        let view = form.view_model();
        assert_eq!(
            (view.name.text.as_str(), view.rule_input.text.as_str()),
            ("IGA", "iga x")
        );
    }

    #[test]
    fn a_text_backspace_in_the_empty_rule_input_takes_the_last_chip_back() {
        use lib_viper::text_field::TextEdit;
        let (_, shared) = sample();
        let mut form = PayeeFormPresenter::add(shared, DialogKeys::default());

        send(
            &mut form,
            events![rule("aussie"), PayeeFormEvent::AddRule, rule("")],
        );
        send(
            &mut form,
            events![input(DialogInput::Text(TextEdit::Backspace))],
        );
        assert!(form.view_model().rules.is_empty());
    }
}
