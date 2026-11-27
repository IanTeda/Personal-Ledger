//! The Delete unit Dialog, and the Deactivate unit Dialog it turns into.
//!
//! It reads the Unit's usage when it opens: a Unit in use opens as Deactivate with the counts up
//! front, and the base Unit's Deactivate is disabled with its reason. The Interactors keep their
//! refusals for a Unit that came into use, or became the base, under the open Dialog. Deleting the
//! base Unit also asks for the Unit that takes over as base, since the Ledger always has one.

use lib_core::UnitId;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectView, TextFieldView, count};

use super::{UnitChange, UnitsOutcome, uses_text};
use crate::interactor::{DeactivateUnit, DeleteUnit};
use crate::protocols::SharedPorts;
use crate::{Error, UnitRow, UnitUse, msg, units_by_code};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteUnitEvent {
    /// A Dialog command or typed key: `select` and `submit` confirm, and typing goes to the
    /// confirmation field while there is one.
    Input(DialogInput),
    /// The confirmation field's whole new text.
    ConfirmText(String),
    NewBase(UnitId),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteUnitViewModel {
    pub frame: DialogFrame,
    /// `Type btc to confirm`; `None` once it deactivates, which loses nothing to retype for.
    pub confirm: Option<TextFieldView>,
    /// The New base unit select, for the base Unit while it can still be deleted.
    pub new_base: Option<NewBaseView>,
    /// Why it can't be deleted, for a Unit in use.
    pub in_use: Option<InUseView>,
    /// Why the last confirm was refused, for any other refusal.
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open. [`Self::deleting`] leaves it empty for
    /// the Presenter that built the view to fill from its Dialog keys.
    pub hints: Vec<Hint>,
}

impl DeleteUnitViewModel {
    /// The Dialog while Unit `code` can still be deleted: the destructive frame, which confirms once
    /// `confirm`'s text [`confirms_delete`], the confirmation field, and the New base unit select
    /// offering `candidates` on `new_base` when there are any, which is only for the base Unit.
    /// `lib-unit-deletion`'s Dialog draws its Unit through this too.
    pub fn deleting(
        code: &str,
        confirm: &TextField,
        candidates: &[Choice<UnitId>],
        new_base: Option<UnitId>,
        refusal: Option<String>,
    ) -> Self {
        // Typing the code takes no field key; only the New base unit select adds one.
        let mut hints = Vec::new();
        if !candidates.is_empty() {
            hints.push(super::choose_hint());
        }
        hints.push(super::cancel_hint());
        Self {
            frame: DialogFrame {
                title: msg::units_delete_title(code),
                submit: msg::units_delete_submit(),
                can_confirm: confirms_delete(confirm.text(), code),
                destructive: true,
                hints,
            },
            confirm: Some(confirm_view(code, confirm)),
            new_base: (!candidates.is_empty()).then(|| NewBaseView {
                select: SelectView {
                    label: msg::units_delete_new_base_label(),
                    options: candidates.to_vec(),
                    chosen: new_base,
                    focused: false,
                },
                help: msg::units_delete_new_base_help(code),
            }),
            in_use: None,
            refusal,
            hints: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBaseView {
    pub select: SelectView<UnitId>,
    /// `aud is the base unit. Choose the unit that takes over before it is deleted.`
    pub help: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUseView {
    /// `btc is used by 2 accounts and 1 budget, so it can't be deleted.`
    pub text: String,
    pub help: String,
    /// Why Deactivate is disabled: `It is also the base unit, so it stays active until ...`.
    pub base: Option<String>,
}

pub struct DeleteUnitPresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    id: UnitId,
    code: String,
    confirm: TextField,
    /// The active Units that could take over as base, labelled; empty unless the Unit was the base
    /// when the Dialog opened.
    candidates: Vec<Choice<UnitId>>,
    new_base: Option<UnitId>,
    /// Read when the Dialog opens, or set by the Interactor's unit-in-use refusal if the Unit came
    /// into use under it: confirming then deactivates.
    in_use: Option<UnitUse>,
    /// Whether the Unit was the base when the Dialog opened, which Deactivate can't touch.
    is_base: bool,
    refusal: Option<String>,
}

impl DeleteUnitPresenter {
    /// The Dialog for Unit `id`, or `None` when it is gone. `keys` are the Dialog keymap's chords,
    /// which its hints show.
    pub fn new(ports: SharedPorts, id: UnitId, keys: DialogKeys) -> Option<Self> {
        let (code, candidates, in_use, is_base) = {
            let ports = ports.borrow();
            let units = ports.units().units();
            let unit = units.iter().find(|unit| unit.id == id)?;
            // The pickers offer only active Units, as deactivating one hides it from them.
            let is_base = ports.base_unit().base_unit() == id;
            let candidates = if is_base {
                active_unit_choices(&units, id)
            } else {
                Vec::new()
            };
            let uses = ports.usage().unit_usage(id);
            (
                unit.code.clone(),
                candidates,
                uses.is_used().then_some(uses),
                is_base,
            )
        };
        let new_base = candidates
            .first()
            .map(|choice: &Choice<UnitId>| choice.value);
        Some(Self {
            ports,
            keys,
            id,
            code,
            confirm: TextField::single_line(""),
            candidates,
            new_base,
            in_use,
            is_base,
            refusal: None,
        })
    }
}

impl Presenter for DeleteUnitPresenter {
    type Event = DeleteUnitEvent;
    type ViewModel = DeleteUnitViewModel;
    type Router<'r> = dyn DialogRouter<UnitsOutcome> + 'r;

    fn handle(&mut self, event: DeleteUnitEvent, router: &mut Self::Router<'_>) {
        match event {
            DeleteUnitEvent::Input(input) => match input {
                DialogInput::Select | DialogInput::Submit => {
                    self.handle(DeleteUnitEvent::Confirm, router)
                }
                // Deactivating has no confirmation field to type into.
                DialogInput::Text(edit) if self.in_use.is_none() => {
                    self.confirm.edit(upper_case(edit));
                }
                _ => {}
            },
            DeleteUnitEvent::ConfirmText(text) => self.confirm.set_text(text.to_uppercase()),
            DeleteUnitEvent::NewBase(id) => {
                if self.candidates.iter().any(|choice| choice.value == id) {
                    self.new_base = Some(id);
                }
            }
            DeleteUnitEvent::Confirm if self.in_use.is_some() => {
                if !self.is_base {
                    self.deactivate(router);
                }
            }
            DeleteUnitEvent::Confirm => self.delete(router),
            DeleteUnitEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> DeleteUnitViewModel {
        let code = self.code.as_str();
        let mut view = match self.in_use {
            Some(uses) => DeleteUnitViewModel {
                frame: DialogFrame {
                    title: msg::units_deactivate_title(code),
                    submit: msg::units_deactivate_submit(),
                    can_confirm: !self.is_base,
                    destructive: false,
                    hints: vec![super::cancel_hint()],
                },
                confirm: None,
                new_base: None,
                in_use: Some(InUseView {
                    text: msg::units_in_use(code, &uses_text(uses)),
                    help: msg::units_in_use_help(),
                    base: self.is_base.then(msg::units_in_use_base),
                }),
                refusal: self.refusal.clone(),
                hints: Vec::new(),
            },
            None => DeleteUnitViewModel::deleting(
                code,
                &self.confirm,
                &self.candidates,
                self.new_base,
                self.refusal.clone(),
            ),
        };
        view.hints = super::dialog_legend(&self.keys, &view.frame.hints);
        view
    }
}

impl DialogPresenter for DeleteUnitPresenter {
    type Outcome = UnitsOutcome;

    fn input_event(input: DialogInput) -> DeleteUnitEvent {
        DeleteUnitEvent::Input(input)
    }

    fn confirm_event() -> DeleteUnitEvent {
        DeleteUnitEvent::Confirm
    }

    fn cancel_event() -> DeleteUnitEvent {
        DeleteUnitEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        match self.in_use {
            Some(_) => !self.is_base,
            None => confirms_delete(self.confirm.text(), &self.code),
        }
    }

    /// The typed-back code, the only text field and always focused, while the Unit can still be
    /// deleted; deactivating types nothing.
    fn text_field(&self) -> Option<TextFieldView> {
        self.in_use
            .is_none()
            .then(|| confirm_view(&self.code, &self.confirm))
    }
}

impl DeleteUnitPresenter {
    fn delete(&mut self, router: &mut dyn DialogRouter<UnitsOutcome>) {
        if !confirms_delete(self.confirm.text(), &self.code) {
            return;
        }
        let deleted = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            DeleteUnit {
                id: self.id,
                new_base: self.new_base,
            }
            .run(ports.units, ports.base_unit, ports.usage)
        };
        let code = self.code.as_str();
        self.refusal = match deleted {
            Ok(unit) => {
                router.close(Some(UnitsOutcome::Unit {
                    change: UnitChange::Deleted,
                    code: unit.code,
                }));
                None
            }
            Err(Error::UnitInUse(uses)) => {
                self.in_use = Some(uses);
                None
            }
            Err(refusal) => Some(delete_refusal(refusal, code)),
        };
    }

    fn deactivate(&mut self, router: &mut dyn DialogRouter<UnitsOutcome>) {
        let deactivated = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            DeactivateUnit(self.id).run(ports.units, ports.base_unit)
        };
        self.refusal = match deactivated {
            Ok(unit) => {
                router.close(Some(UnitsOutcome::Unit {
                    change: UnitChange::Deactivated,
                    code: unit.code,
                }));
                None
            }
            Err(Error::DeactivateBase) => Some(msg::units_in_use_base()),
            Err(Error::UnitGone) => Some(msg::units_refusal_unit_gone()),
            Err(refusal) => {
                debug_assert!(false, "DeactivateUnit doesn't return {refusal:?}");
                Some(msg::units_refusal_unit_gone())
            }
        };
    }
}

/// Every active Unit but `except`, by code, labelled `aud — Australian Dollar`: what a select
/// offers in place of a Unit being deleted.
pub fn active_unit_choices(units: &[UnitRow], except: UnitId) -> Vec<Choice<UnitId>> {
    units_by_code(units)
        .into_iter()
        .filter(|other| other.id != except && other.is_active)
        .map(|other| Choice {
            value: other.id,
            label: msg::units_base_unit_option(&other.code, &other.name),
        })
        .collect()
}

/// `edit` with what it types or pastes in upper case: a Unit's code is upper case, so its field
/// and the confirmation typing one back show what will be saved or matched. A letter whose capital
/// is longer than one character (`ß`) goes in as a paste of it.
pub fn upper_case(edit: TextEdit) -> TextEdit {
    match edit {
        TextEdit::Insert(ch) => {
            let mut upper = ch.to_uppercase();
            match (upper.next(), upper.len()) {
                (Some(first), 0) => TextEdit::Insert(first),
                _ => TextEdit::Paste(ch.to_uppercase().collect()),
            }
        }
        TextEdit::Paste(text) => TextEdit::Paste(text.to_uppercase()),
        edit => edit,
    }
}

/// The typed-back code as drawn, which a Unit's delete always focuses.
fn confirm_view(code: &str, confirm: &TextField) -> TextFieldView {
    confirm.view(msg::units_delete_confirm_label(code), code.to_owned(), true)
}

/// Whether `typed` confirms deleting Unit `code`: it must match exactly, case and all.
pub fn confirms_delete(typed: &str, code: &str) -> bool {
    typed == code
}

/// Why deleting Unit `code` was refused, for every refusal but a Unit in use, which turns the
/// Dialog into Deactivate rather than saying so.
pub fn delete_refusal(refusal: Error, code: &str) -> String {
    match refusal {
        Error::OnlyUnit => msg::units_refusal_only_unit(code),
        Error::BaseUnitNeeded => msg::units_refusal_base_unit_needed(code),
        Error::NewBaseGone => msg::units_refusal_new_base_gone(),
        Error::InactiveBase => msg::units_refusal_inactive_base(),
        Error::QuotedBy(quoting) => msg::units_refusal_quoted(count(quoting), code),
        Error::UnitGone => msg::units_refusal_unit_gone(),
        refusal => {
            debug_assert!(false, "DeleteUnit doesn't return {refusal:?}");
            msg::units_refusal_unit_gone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{hints, pairs, sample, unquote_aud};
    use super::*;
    use crate::UnitRepository as _;
    use crate::fake::{RecordingRouter, RouterCall};
    use lib_viper::text_field::TextEdit;

    fn send(dialog: &mut DeleteUnitPresenter, events: Vec<DeleteUnitEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            dialog.handle(event, &mut router);
        }
        router.calls
    }

    #[test]
    fn deleting_needs_the_exact_code_typed_and_closes_with_it() {
        let (ports, shared) = sample();
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default()).unwrap();
        let view = dialog.view_model();
        assert_eq!(view.frame.title, "Delete unit — BTC");
        assert_eq!(view.confirm.unwrap().label, "Type BTC to confirm");
        assert!(
            view.new_base.is_none(),
            "only the base Unit asks for a new base"
        );

        assert_eq!(
            send(
                &mut dialog,
                vec![
                    DeleteUnitEvent::ConfirmText("BT".into()),
                    DeleteUnitEvent::Confirm
                ]
            ),
            []
        );
        assert!(
            !dialog.view_model().frame.can_confirm,
            "a partial code doesn't confirm"
        );

        let calls = send(
            &mut dialog,
            vec![
                DeleteUnitEvent::ConfirmText("btc".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                change: UnitChange::Deleted,
                code: "BTC".into()
            }))]
        );
        assert!(ports.borrow().units.unit(UnitId::SEED_BTC).is_none());
    }

    #[test]
    fn its_text_field_is_the_typed_back_code_until_the_unit_deactivates() {
        let (ports, shared) = sample();
        let mut dialog =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_BTC, DialogKeys::default())
                .unwrap();
        let field = dialog.text_field().expect("deleting types the code back");
        assert_eq!(field.label, "Type BTC to confirm");
        assert!(field.focused);
        send(&mut dialog, vec![DeleteUnitEvent::ConfirmText("bt".into())]);
        assert_eq!(
            dialog.text_field().map(|field| field.text).as_deref(),
            Some("BT")
        );

        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            UnitUse {
                accounts: 1,
                ..UnitUse::default()
            },
        );
        let deactivate =
            DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default()).unwrap();
        assert_eq!(deactivate.text_field(), None, "deactivating types nothing");
    }

    #[test]
    fn deleting_the_base_unit_moves_the_base_to_the_chosen_active_unit() {
        let (ports, shared) = sample();
        unquote_aud(&mut ports.borrow_mut());
        ports.borrow_mut().units.units[1].is_active = false;
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();
        let new_base = dialog.view_model().new_base.expect("AUD is the base");
        let labels: Vec<_> = new_base
            .select
            .options
            .iter()
            .map(|o| o.label.as_str())
            .collect();
        assert_eq!(
            labels,
            ["VAS — Vanguard Aus Shares"],
            "deactivated BTC isn't offered"
        );
        assert_eq!(
            new_base.help,
            "AUD is the base unit. Choose the unit that takes over before it is deleted."
        );

        send(
            &mut dialog,
            vec![
                DeleteUnitEvent::NewBase(UnitId::SEED_VAS),
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );

        assert_eq!(ports.borrow().base_unit.0, UnitId::SEED_VAS);
    }

    #[test]
    fn deleting_a_unit_other_units_quote_is_refused_as_text_with_the_count() {
        let (ports, shared) = sample();
        let before = ports.borrow().clone();
        let mut dialog =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_AUD, DialogKeys::default())
                .unwrap();
        send(
            &mut dialog,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            dialog.view_model().refusal.as_deref(),
            Some(
                "AUD is the quote unit of 2 other units, so it can't be deleted. Change their \
                 quotes first."
            )
        );
        assert_eq!(*ports.borrow(), before, "a refused delete writes nothing");

        ports.borrow_mut().units.units[2].link.quote = UnitId::SEED_AUD;
        ports.borrow_mut().units.units[1].link.quote = UnitId::SEED_VAS;
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();
        send(
            &mut dialog,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            dialog.view_model().refusal.as_deref(),
            Some(
                "AUD is the quote unit of 1 other unit, so it can't be deleted. Change that \
                 unit's quote first."
            )
        );
    }

    #[test]
    fn a_unit_in_use_opens_offering_deactivate_with_its_counts() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            UnitUse {
                accounts: 2,
                budgets: 1,
                ..UnitUse::default()
            },
        );
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default()).unwrap();

        let view = dialog.view_model();
        assert_eq!(view.frame.title, "Deactivate unit — BTC");
        assert_eq!(view.frame.submit, "Deactivate unit");
        assert!(view.frame.can_confirm && !view.frame.destructive);
        assert_eq!(view.confirm, None);
        let in_use = view.in_use.unwrap();
        assert_eq!(
            in_use.text,
            "BTC is used by 2 accounts, 1 budget, so it can't be deleted."
        );
        assert_eq!(in_use.base, None);

        let calls = send(&mut dialog, vec![DeleteUnitEvent::Confirm]);
        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                change: UnitChange::Deactivated,
                code: "BTC".into()
            }))]
        );
        let ports = ports.borrow();
        assert!(!ports.units.unit(UnitId::SEED_BTC).unwrap().is_active);
    }

    #[test]
    fn a_unit_unused_when_opened_but_used_by_confirm_still_turns_into_deactivate() {
        let (ports, shared) = sample();
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default()).unwrap();
        assert!(dialog.view_model().in_use.is_none());
        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            UnitUse {
                accounts: 1,
                ..UnitUse::default()
            },
        );

        let calls = send(
            &mut dialog,
            vec![
                DeleteUnitEvent::ConfirmText("BTC".into()),
                DeleteUnitEvent::Confirm,
            ],
        );

        assert_eq!(calls, [], "the refused delete keeps the Dialog open");
        assert_eq!(dialog.view_model().frame.title, "Deactivate unit — BTC");
    }

    #[test]
    fn the_base_unit_in_use_opens_with_deactivate_disabled_and_its_reason() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_AUD,
            UnitUse {
                accounts: 3,
                ..UnitUse::default()
            },
        );
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();

        let view = dialog.view_model();
        assert_eq!(view.frame.submit, "Deactivate unit");
        assert!(
            !view.frame.can_confirm,
            "the base Unit can't be deactivated"
        );
        assert_eq!(
            view.new_base, None,
            "a Unit in use isn't deleted, so needs no new base"
        );
        assert_eq!(
            view.in_use.unwrap().base.as_deref(),
            Some(
                "It is also the base unit, so it stays active until another unit takes over as \
                 base."
            )
        );

        assert_eq!(send(&mut dialog, vec![DeleteUnitEvent::Confirm]), []);
        assert!(
            ports
                .borrow()
                .units
                .unit(UnitId::SEED_AUD)
                .unwrap()
                .is_active
        );
    }

    #[test]
    fn deleting_the_only_unit_or_a_base_with_no_active_successor_is_refused_as_text() {
        let (ports, shared) = sample();
        ports.borrow_mut().units.units.truncate(1);
        let mut only =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_AUD, DialogKeys::default())
                .unwrap();
        send(
            &mut only,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            only.view_model().refusal.as_deref(),
            Some("AUD is the only unit, so it can't be deleted.")
        );

        let (ports, shared) = sample();
        for unit in &mut ports.borrow_mut().units.units[1..] {
            unit.is_active = false;
        }
        let mut base =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();
        assert_eq!(base.view_model().new_base, None, "no active Unit to offer");
        send(
            &mut base,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            base.view_model().refusal.as_deref(),
            Some("AUD is the base unit, and no active unit can take over as base.")
        );
    }

    #[test]
    fn a_unit_or_new_base_removed_under_the_dialog_is_refused_as_text() {
        let (ports, shared) = sample();
        let mut dialog =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_VAS, DialogKeys::default())
                .unwrap();
        ports.borrow_mut().units.units.remove(2);
        send(
            &mut dialog,
            vec![
                DeleteUnitEvent::ConfirmText("VAS".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            dialog.view_model().refusal.as_deref(),
            Some("This unit was removed while the dialog was open.")
        );

        let (ports, shared) = sample();
        let mut base =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();
        send(&mut base, vec![DeleteUnitEvent::NewBase(UnitId::SEED_VAS)]);
        ports.borrow_mut().units.units.remove(2);
        send(
            &mut base,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            base.view_model().refusal.as_deref(),
            Some("The unit chosen as the new base unit is gone.")
        );

        let (ports, shared) = sample();
        let mut inactive =
            DeleteUnitPresenter::new(shared, UnitId::SEED_AUD, DialogKeys::default()).unwrap();
        ports.borrow_mut().units.units[1].is_active = false;
        send(
            &mut inactive,
            vec![
                DeleteUnitEvent::ConfirmText("AUD".into()),
                DeleteUnitEvent::Confirm,
            ],
        );
        assert_eq!(
            inactive.view_model().refusal.as_deref(),
            Some("A deactivated unit can't be the base unit.")
        );
    }

    #[test]
    fn deleting_or_deactivating_takes_no_field_keys_but_the_new_base_select_takes_choose() {
        let (ports, shared) = sample();
        let view =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_BTC, DialogKeys::default())
                .unwrap()
                .view_model();
        assert_eq!(hints(&view.frame), pairs(&[("back", "cancel")]));

        let view =
            DeleteUnitPresenter::new(shared.clone(), UnitId::SEED_AUD, DialogKeys::default())
                .unwrap()
                .view_model();
        assert!(view.new_base.is_some(), "AUD is the base");
        assert_eq!(
            hints(&view.frame),
            pairs(&[
                ("select_previous/select_next", "choose"),
                ("back", "cancel")
            ])
        );

        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            UnitUse {
                accounts: 1,
                ..UnitUse::default()
            },
        );
        let view = DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default())
            .unwrap()
            .view_model();
        assert!(view.in_use.is_some(), "BTC deactivates");
        assert_eq!(hints(&view.frame), pairs(&[("back", "cancel")]));
    }

    #[test]
    fn a_pasted_code_types_as_it_reads_and_turns_delete_on_but_a_near_miss_does_not() {
        let (_, shared) = sample();
        let mut dialog =
            DeleteUnitPresenter::new(shared, UnitId::SEED_BTC, DialogKeys::default()).unwrap();
        let text = |edit| DeleteUnitEvent::Input(DialogInput::Text(edit));
        let confirm = |dialog: &DeleteUnitPresenter| dialog.view_model().confirm.unwrap();

        send(&mut dialog, vec![text(TextEdit::Paste(" btx\n".into()))]);
        assert_eq!(confirm(&dialog).text, "BTX", "upper case, as typing is");
        assert!(!dialog.can_confirm(), "a near miss");

        send(
            &mut dialog,
            vec![
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Insert('c')),
            ],
        );
        assert_eq!(confirm(&dialog).text, "BTC", "the selection replaced");
        assert!(dialog.can_confirm());

        send(
            &mut dialog,
            vec![
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("btc".into())),
            ],
        );
        assert_eq!(confirm(&dialog).text, "BTC");
        assert_eq!(confirm(&dialog).caret, 3);
        assert!(dialog.can_confirm());
    }

    #[test]
    fn an_upper_cased_edit_types_and_pastes_capitals_and_leaves_every_other_edit_alone() {
        assert_eq!(upper_case(TextEdit::Insert('a')), TextEdit::Insert('A'));
        assert_eq!(
            upper_case(TextEdit::Insert('\u{df}')),
            TextEdit::Paste("SS".into()),
            "ß has a two-letter capital"
        );
        assert_eq!(
            upper_case(TextEdit::Paste("vas.ax".into())),
            TextEdit::Paste("VAS.AX".into())
        );
        assert_eq!(upper_case(TextEdit::Backspace), TextEdit::Backspace);
    }
}
