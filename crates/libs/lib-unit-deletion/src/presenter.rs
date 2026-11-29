//! The Delete unit Dialog (16-settings' Units), as `lib-units` draws it, with a Usual unit section
//! when Institutions name the Unit:
//!
//! - One Usual unit select per Institution naming the Unit, labelled with its name, each starting
//!   on None, never silently the base Unit, and offering every other active Unit. The person may
//!   confirm as-is.
//! - When the Unit is also the base, the same Dialog asks for the Unit that takes over as base,
//!   rather than chaining a second Dialog.
//! - A Unit something other than an Institution names (an Account, a Bill Plan, a Budget, a
//!   Location) can't be deleted: the Dialog is `lib-units`' own, which turns into Deactivate. So is
//!   one that came into use under the open Dialog, as the Interactor's refusal says.
//!
//! Every figure is read when it opens: it is modal, so nothing changes them under it, and the
//! Interactor reads the Institutions again on confirm. The Dialog closes through the shared
//! [`DialogRouter`] with the outcome every Units Dialog closes with.
//!
//! The typed-back code always holds the typing, `Space` included, so the selects are driven by
//! `select_next`/`select_previous` (and `select` on an open list) on the select the field keys move
//! to, and by the mouse.

use lib_core::{InstitutionId, UnitId};
use lib_units::presenter::{
    DeleteUnitEvent as UnitsDeleteEvent, DeleteUnitPresenter as UnitsDeletePresenter,
    DeleteUnitViewModel as UnitsDeleteViewModel, UnitChange, UnitsOutcome, active_unit_choices,
    delete_refusal, dialog_legend,
};
use lib_units::{SharedPorts, UnitUse};
use lib_viper::TypedBack;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent};
use lib_viper::view::{Choice, Hint, SelectList, TextFieldView, count};

use crate::error::Error;
use crate::interactor::{DeleteUnit, Replacement};
use crate::msg;
use crate::protocols::SharedUnitDeletion;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteUnitEvent {
    /// A Dialog command or typed key, as the Desktop sends them: the field keys move between the
    /// selects, wrapping and closing an open list; `select_next`/`select_previous` drive the
    /// focused select; `select` commits an open list, else confirms, and `submit` only confirms;
    /// typing goes to the typed-back code.
    Input(DialogInput),
    /// The New base unit picked, closing the list: the TUI's step, a wrapper over
    /// `Select::choose_value`.
    NewBase(UnitId),
    /// A click on a select: its field (which also focuses it), a row of its list, or away from it.
    Select(DeleteUnitField, SelectEvent),
    Confirm,
    Cancel,
}

/// A select the Dialog draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteUnitField {
    /// The Unit that takes over as base, when the Unit is the base.
    NewBase,
    /// The Usual unit the Institution takes instead.
    UsualUnit(InstitutionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteUnitViewModel {
    /// The Dialog as `lib-units` draws it: the frame, the confirmation field, the New base unit
    /// select, or the in-use counts once it deactivates.
    pub unit: UnitsDeleteViewModel,
    /// The Institutions naming the Unit; `None` when none does, or once it deactivates.
    pub usual_units: Option<UsualUnitsView>,
    /// The select the arrow keys drive, by position: the New base unit first when it shows, then
    /// the Usual unit selects in the Ledger's order.
    pub focus: usize,
    /// The focused select's list: open, and its highlight.
    pub list: SelectList,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsualUnitsView {
    /// `2 institutions use btc as their usual unit. Choose the unit each uses instead, ...`
    pub help: String,
    /// One per Institution, in the Ledger's order.
    pub selects: Vec<UsualUnitSelect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsualUnitSelect {
    pub institution: InstitutionId,
    /// Labelled with the Institution's name; the `None` choice leaves it with no Usual unit.
    pub select: lib_viper::view::SelectView<Option<UnitId>>,
}

pub struct DeleteUnitPresenter {
    mode: Mode,
}

enum Mode {
    /// Something other than an Institution names the Unit: `lib-units`' Dialog, which deactivates.
    Deactivate(UnitsDeletePresenter),
    Delete(Deleting),
}

/// The Dialog while the Unit can still be deleted.
struct Deleting {
    ports: SharedPorts,
    keys: DialogKeys,
    deletion: SharedUnitDeletion,
    id: UnitId,
    code: String,
    confirm: TypedBack,
    /// The active Units that could take over as base, labelled; empty unless the Unit was the base
    /// when the Dialog opened.
    candidates: Select<UnitId>,
    named: Vec<Named>,
    focus: usize,
    refusal: Option<String>,
}

/// An Institution naming the Unit, with the Usual unit chosen for it.
struct Named {
    id: InstitutionId,
    name: String,
    /// What it offers: None, then every other active Unit; None is chosen to start.
    usual_unit: Select<Option<UnitId>>,
}

impl DeleteUnitPresenter {
    /// The Dialog for Unit `id`, reading what names it through `ports`' usage and the rest through
    /// `deletion`, or `None` when it is gone. `ports` are `lib-units`' own, which Deactivate writes
    /// through. `keys` are the Dialog keymap's chords, which its hints show.
    pub fn new(
        ports: SharedPorts,
        deletion: SharedUnitDeletion,
        id: UnitId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let uses = ports.borrow().usage().unit_usage(id);
        let others = UnitUse {
            institutions: 0,
            ..uses
        };
        if others.is_used() {
            return Some(Self {
                mode: Mode::Deactivate(UnitsDeletePresenter::new(ports, id, keys)?),
            });
        }
        let (units, base_unit, naming) = {
            let deletion = deletion.borrow();
            (
                deletion.units(),
                deletion.base_unit(),
                deletion.institutions_naming(id),
            )
        };
        let code = units.iter().find(|unit| unit.id == id)?.code.clone();
        // The selects offer only active Units, as deactivating one hides it from them.
        let others = active_unit_choices(&units, id);
        let candidates = if base_unit == id {
            others.clone()
        } else {
            Vec::new()
        };
        let options: Vec<Choice<Option<UnitId>>> = std::iter::once(Choice {
            value: None,
            label: msg::unit_deletion_usual_unit_none(),
        })
        .chain(others.into_iter().map(|choice| Choice {
            value: Some(choice.value),
            label: choice.label,
        }))
        .collect();
        let named = naming
            .into_iter()
            .map(|institution| Named {
                id: institution.id,
                name: institution.name,
                usual_unit: Select::new(options.clone(), Some(None)),
            })
            .collect();
        let new_base = candidates.first().map(|choice| choice.value);
        Some(Self {
            mode: Mode::Delete(Deleting {
                ports,
                keys,
                deletion,
                id,
                confirm: TypedBack::new(code.clone()).transforming(str::to_uppercase),
                code,
                candidates: Select::new(candidates, new_base),
                named,
                focus: 0,
                refusal: None,
            }),
        })
    }
}

impl Presenter for DeleteUnitPresenter {
    type Event = DeleteUnitEvent;
    type ViewModel = DeleteUnitViewModel;
    type Router<'r> = dyn DialogRouter<UnitsOutcome> + 'r;

    fn handle(&mut self, event: DeleteUnitEvent, router: &mut Self::Router<'_>) {
        match &mut self.mode {
            Mode::Deactivate(dialog) => {
                let event = match event {
                    // Deactivate has nothing to type or pick: `select` and `submit` confirm.
                    DeleteUnitEvent::Input(DialogInput::Select | DialogInput::Submit) => {
                        UnitsDeleteEvent::Confirm
                    }
                    DeleteUnitEvent::NewBase(id) => UnitsDeleteEvent::NewBase(id),
                    DeleteUnitEvent::Input(_) | DeleteUnitEvent::Select(..) => return,
                    DeleteUnitEvent::Confirm => UnitsDeleteEvent::Confirm,
                    DeleteUnitEvent::Cancel => UnitsDeleteEvent::Cancel,
                };
                dialog.handle(event, router);
            }
            Mode::Delete(dialog) => {
                if let Some(deactivate) = dialog.handle(event, router) {
                    self.mode = Mode::Deactivate(deactivate);
                }
            }
        }
    }

    fn view_model(&self) -> DeleteUnitViewModel {
        match &self.mode {
            Mode::Deactivate(dialog) => {
                let unit = dialog.view_model();
                DeleteUnitViewModel {
                    hints: unit.hints.clone(),
                    unit,
                    usual_units: None,
                    focus: 0,
                    list: SelectList::default(),
                }
            }
            Mode::Delete(dialog) => dialog.view_model(),
        }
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
        match &self.mode {
            Mode::Deactivate(dialog) => dialog.can_confirm(),
            Mode::Delete(dialog) => dialog.confirm.matches(),
        }
    }

    /// The typed-back code, which holds the typing while a select is focused too.
    fn text_field(&self) -> Option<TextFieldView> {
        match &self.mode {
            Mode::Deactivate(dialog) => dialog.text_field(),
            Mode::Delete(dialog) => Some(
                dialog
                    .confirm
                    .view(lib_units::msg::units_delete_confirm_label(&dialog.code)),
            ),
        }
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        match &self.mode {
            Mode::Delete(dialog) => dialog.select(dialog.focus),
            Mode::Deactivate(_) => None,
        }
    }

    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        match &mut self.mode {
            Mode::Delete(dialog) => dialog.focused_select_mut(),
            Mode::Deactivate(_) => None,
        }
    }
}

impl Deleting {
    /// Returns `lib-units`' Dialog to carry on in when the Unit came into use under this one.
    fn handle(
        &mut self,
        event: DeleteUnitEvent,
        router: &mut dyn DialogRouter<UnitsOutcome>,
    ) -> Option<UnitsDeletePresenter> {
        match event {
            DeleteUnitEvent::Input(input) => return self.input(input, router),
            DeleteUnitEvent::NewBase(id) => {
                self.candidates.choose_value(&id);
            }
            DeleteUnitEvent::Select(field, event) => self.select_event(field, event),
            DeleteUnitEvent::Confirm => return self.delete(router),
            DeleteUnitEvent::Cancel => router.close(None),
        }
        None
    }

    fn input(
        &mut self,
        input: DialogInput,
        router: &mut dyn DialogRouter<UnitsOutcome>,
    ) -> Option<UnitsDeletePresenter> {
        let count = self.select_count();
        match input {
            DialogInput::NextField | DialogInput::PreviousField => {
                if count > 0 {
                    // Leaving a select chooses its highlight, as a click on it would.
                    self.leave_focused();
                    self.focus = if input == DialogInput::NextField {
                        (self.focus + 1) % count
                    } else {
                        (self.focus + count - 1) % count
                    };
                }
            }
            DialogInput::Submit => return self.delete(router),
            DialogInput::Select if !self.list().is_open() => return self.delete(router),
            DialogInput::Select | DialogInput::SelectNext | DialogInput::SelectPrevious => {
                self.select_input(input);
            }
            // The code is upper case, so the confirmation types and pastes as it reads.
            input => {
                self.confirm.input(input);
            }
        }
        None
    }

    /// How many selects the Dialog draws: the New base unit when it shows, then one per
    /// Institution.
    fn select_count(&self) -> usize {
        usize::from(!self.candidates.options().is_empty()) + self.named.len()
    }

    /// The Institution whose Usual unit the select at `index` picks; `None` for the New base unit
    /// or past the last select.
    fn named_at(&self, index: usize) -> Option<usize> {
        let first = usize::from(!self.candidates.options().is_empty());
        let n = index.checked_sub(first)?;
        (n < self.named.len()).then_some(n)
    }

    /// The select at `index`, the New base unit first when it shows, then one per Institution;
    /// `None` past the last.
    fn select(&self, index: usize) -> Option<&dyn AnySelect> {
        match self.named_at(index) {
            Some(n) => Some(&self.named[n].usual_unit),
            None if index == 0 && !self.candidates.options().is_empty() => Some(&self.candidates),
            None => None,
        }
    }

    /// [`Self::select`] for a write, as `Input` and `Select` reach it.
    fn select_mut(&mut self, index: usize) -> Option<&mut dyn AnySelect> {
        match self.named_at(index) {
            Some(n) => Some(&mut self.named[n].usual_unit),
            None if index == 0 && !self.candidates.options().is_empty() => {
                Some(&mut self.candidates)
            }
            None => None,
        }
    }

    /// The focused select, checking first that no other is open: the hook relies on the open
    /// select being the focused one.
    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        debug_assert!(
            (0..self.select_count())
                .filter(|index| *index != self.focus)
                .all(|index| !self.select(index).is_some_and(AnySelect::is_open)),
            "only the focused select is open"
        );
        self.select_mut(self.focus)
    }

    /// Focus leaves the focused select, choosing an open list's highlight.
    fn leave_focused(&mut self) {
        if let Some(select) = self.select_mut(self.focus) {
            select.leave();
        }
    }

    /// The focused select's list: open, and its highlight.
    fn list(&self) -> SelectList {
        self.select(self.focus)
            .map(AnySelect::list)
            .unwrap_or_default()
    }

    /// `input` on the focused select, whose pick it reads from the select itself.
    fn select_input(&mut self, input: DialogInput) {
        if let Some(select) = self.select_mut(self.focus) {
            select.input(input);
        }
    }

    /// A click on `field`'s select: its field takes the arrow keys.
    fn select_event(&mut self, field: DeleteUnitField, event: SelectEvent) {
        let offset = usize::from(!self.candidates.options().is_empty());
        let index = match field {
            DeleteUnitField::NewBase if offset == 1 => 0,
            DeleteUnitField::NewBase => return,
            DeleteUnitField::UsualUnit(id) => {
                let Some(n) = self.named.iter().position(|named| named.id == id) else {
                    return;
                };
                offset + n
            }
        };
        if event == SelectEvent::Toggle && index != self.focus {
            self.leave_focused();
            self.focus = index;
        }
        if let Some(select) = self.select_mut(index) {
            select.event(event);
        }
    }

    fn view_model(&self) -> DeleteUnitViewModel {
        let code = self.code.as_str();
        let unit = UnitsDeleteViewModel::deleting(
            code,
            &self.confirm,
            self.candidates.options(),
            self.candidates.chosen().copied(),
            self.refusal.clone(),
        );
        let usual_units = (!self.named.is_empty()).then(|| UsualUnitsView {
            help: msg::unit_deletion_institutions_help(count(self.named.len()), code),
            selects: self
                .named
                .iter()
                .map(|named| UsualUnitSelect {
                    institution: named.id,
                    select: named.usual_unit.view(named.name.clone(), false),
                })
                .collect(),
        });
        DeleteUnitViewModel {
            hints: dialog_legend(&self.keys, &unit.frame.hints),
            unit,
            usual_units,
            focus: self.focus,
            list: self.list(),
        }
    }

    fn delete(
        &mut self,
        router: &mut dyn DialogRouter<UnitsOutcome>,
    ) -> Option<UnitsDeletePresenter> {
        if !self.confirm.matches() {
            return None;
        }
        // The usage is copied out before the write: a Client may share one store between `ports`
        // and `deletion`, which a borrow of `ports` held across the write would borrow twice. The
        // Interactor asks of no Unit but this one.
        let usage = self.ports.borrow().usage().unit_usage(self.id);
        let deleted = DeleteUnit {
            id: self.id,
            new_base: self.candidates.chosen().copied(),
            replacements: self
                .named
                .iter()
                .filter_map(|named| {
                    Some(Replacement {
                        institution: named.id,
                        unit: (*named.usual_unit.chosen()?)?,
                    })
                })
                .collect(),
        }
        .run(&mut *self.deletion.borrow_mut(), &usage);
        self.refusal = match deleted {
            Ok(deleted) => {
                router.close(Some(UnitsOutcome::Unit {
                    change: UnitChange::Deleted,
                    code: deleted.unit.code,
                }));
                None
            }
            Err(Error::Unit(lib_units::Error::UnitInUse(_))) => {
                match UnitsDeletePresenter::new(self.ports.clone(), self.id, self.keys.clone()) {
                    Some(deactivate) => return Some(deactivate),
                    None => Some(lib_units::msg::units_refusal_unit_gone()),
                }
            }
            Err(Error::Unit(refusal)) => Some(delete_refusal(refusal, &self.code)),
            Err(Error::ReplacementGone) => Some(msg::unit_deletion_refusal_replacement_gone()),
        };
        None
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_institutions::InstitutionRepository as _;
    use lib_units::UnitRepository as _;
    use lib_units::fake::{InMemoryPorts, RecordingRouter, RouterCall};

    use lib_viper::text_field::TextEdit;
    use lib_viper::view::SelectView;

    use super::*;
    use crate::fake::InMemoryUnitDeletion;
    use crate::fake::world::{AUD, BTC, COINSPOT, KRAKEN, VAS, WESTPAC, now, world};

    /// The Delete unit Dialog on the world, with `lib-units`' ports holding the same Units and
    /// nothing but what `uses` says naming any.
    struct Dialog {
        deletion: Rc<RefCell<InMemoryUnitDeletion>>,
        ports: Rc<RefCell<InMemoryPorts>>,
        presenter: DeleteUnitPresenter,
        router: RecordingRouter,
    }

    impl Dialog {
        fn open(id: UnitId) -> Self {
            Self::open_on(world(), id, UnitUse::default())
        }

        fn open_on(rows: InMemoryUnitDeletion, id: UnitId, uses: UnitUse) -> Self {
            lib_locale::init_with_layers("en-US", &[msg::LAYER, lib_units::msg::LAYER]);
            let mut ports = InMemoryPorts::sample(now());
            ports.units = rows.units.clone();
            ports.base_unit = rows.base_unit;
            ports.usage.uses.insert(id, uses);
            let (ports, shared) = ports.shared();
            let deletion = Rc::new(RefCell::new(rows));
            let port: SharedUnitDeletion = deletion.clone();
            let presenter = DeleteUnitPresenter::new(shared, port, id, DialogKeys::default())
                .expect("a world Unit");
            Self {
                deletion,
                ports,
                presenter,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: DeleteUnitEvent) {
            self.presenter.handle(event, &mut self.router);
        }

        /// `text` typed over whatever the typed-back code holds.
        fn type_code(&mut self, text: &str) {
            for edit in lib_viper::retyped(text) {
                self.send(DeleteUnitEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn confirm(&mut self, code: &str) {
            self.type_code(code);
            self.send(DeleteUnitEvent::Confirm);
        }

        fn view(&self) -> DeleteUnitViewModel {
            self.presenter.view_model()
        }

        fn usual_unit(&self, id: InstitutionId) -> Option<UnitId> {
            self.deletion
                .borrow()
                .institutions
                .institution(id)
                .and_then(|institution| institution.usual_unit)
        }

        /// Picks `unit` from `institution`'s list by its row, as a click on it would.
        fn use_unit(&mut self, institution: InstitutionId, unit: UnitId) {
            let row = self
                .view()
                .usual_units
                .and_then(|usual_units| {
                    usual_units
                        .selects
                        .into_iter()
                        .find(|named| named.institution == institution)
                })
                .and_then(|named| {
                    named
                        .select
                        .options
                        .iter()
                        .position(|choice| choice.value == Some(unit))
                })
                .expect("an offered unit");
            self.send(DeleteUnitEvent::Select(
                DeleteUnitField::UsualUnit(institution),
                SelectEvent::Choose(row),
            ));
        }

        fn closed_deleting(&self, code: &str) {
            assert_eq!(
                self.router.calls,
                [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                    change: UnitChange::Deleted,
                    code: code.into(),
                }))]
            );
        }
    }

    fn labels<T>(select: &SelectView<T>) -> Vec<&str> {
        select.options.iter().map(|o| o.label.as_str()).collect()
    }

    #[test]
    fn a_unit_nothing_names_asks_for_neither_section_and_deletes() {
        let mut dialog = Dialog::open(VAS);
        let view = dialog.view();

        assert_eq!(view.unit.frame.title, "Delete unit \u{2014} VAS");
        assert!(view.unit.frame.destructive);
        assert!(view.unit.new_base.is_none());
        assert!(view.usual_units.is_none());

        dialog.confirm("VAS");

        dialog.closed_deleting("VAS");
        assert!(dialog.deletion.borrow().units.unit(VAS).is_none());
    }

    #[test]
    fn a_named_unit_lists_its_institutions_each_on_none_with_every_other_active_unit() {
        let mut rows = world();
        rows.units.units[2].is_active = false;
        let dialog = Dialog::open_on(rows, BTC, UnitUse::default());
        let usual_units = dialog.view().usual_units.expect("two exchanges name BTC");

        assert_eq!(
            usual_units.help,
            "2 institutions use BTC as their usual unit. Choose the unit each uses instead, or \
             leave them on None."
        );
        let names: Vec<_> = usual_units
            .selects
            .iter()
            .map(|named| named.select.label.as_str())
            .collect();
        assert_eq!(names, ["Coinspot", "Kraken"]);
        for named in &usual_units.selects {
            assert_eq!(named.select.chosen, Some(None), "never silently the base");
            assert_eq!(
                labels(&named.select),
                ["None", "AUD \u{2014} Australian Dollar"],
                "deactivated VAS and BTC itself aren't offered"
            );
        }
        assert!(dialog.view().unit.new_base.is_none());
    }

    #[test]
    fn confirming_a_named_unit_reassigns_the_chosen_and_leaves_the_rest_on_none() {
        let mut dialog = Dialog::open(BTC);

        dialog.use_unit(COINSPOT, VAS);
        dialog.confirm("BTC");

        dialog.closed_deleting("BTC");
        assert_eq!(dialog.usual_unit(COINSPOT), Some(VAS));
        assert_eq!(dialog.usual_unit(KRAKEN), None);
        assert!(dialog.deletion.borrow().units.unit(BTC).is_none());
    }

    #[test]
    fn a_row_not_offered_or_an_institution_not_listed_is_ignored() {
        let mut dialog = Dialog::open(BTC);

        dialog.send(DeleteUnitEvent::Select(
            DeleteUnitField::UsualUnit(COINSPOT),
            SelectEvent::Choose(99),
        ));
        dialog.send(DeleteUnitEvent::Select(
            DeleteUnitField::UsualUnit(WESTPAC),
            SelectEvent::Choose(1),
        ));

        let usual_units = dialog.view().usual_units.expect("BTC is named");
        assert!(
            usual_units
                .selects
                .iter()
                .all(|named| named.select.chosen == Some(None))
        );
        assert_eq!(usual_units.selects.len(), 2);
    }

    #[test]
    fn the_base_unit_alone_asks_only_for_the_new_base() {
        let mut rows = world();
        rows.institutions.institutions[1].usual_unit = None;
        let mut dialog = Dialog::open_on(rows, AUD, UnitUse::default());
        let view = dialog.view();

        let new_base = view.unit.new_base.expect("AUD is the base");
        assert_eq!(
            labels(&new_base.select),
            ["BTC \u{2014} Bitcoin", "VAS \u{2014} Vanguard Aus Shares"]
        );
        assert!(view.usual_units.is_none());

        dialog.send(DeleteUnitEvent::NewBase(VAS));
        dialog.confirm("AUD");

        dialog.closed_deleting("AUD");
        assert_eq!(dialog.deletion.borrow().base_unit.0, VAS);
    }

    #[test]
    fn the_named_base_unit_asks_for_both_in_one_dialog() {
        let mut dialog = Dialog::open(AUD);
        let view = dialog.view();

        assert!(view.unit.new_base.is_some());
        let usual_units = view.usual_units.expect("Westpac names AUD");
        assert_eq!(
            usual_units.help,
            "1 institution uses AUD as its usual unit. Choose the unit it uses instead, or leave \
             it on None."
        );
        assert_eq!(usual_units.selects[0].institution, WESTPAC);

        dialog.send(DeleteUnitEvent::NewBase(VAS));
        dialog.use_unit(WESTPAC, BTC);
        dialog.confirm("AUD");

        dialog.closed_deleting("AUD");
        assert_eq!(dialog.deletion.borrow().base_unit.0, VAS);
        assert_eq!(dialog.usual_unit(WESTPAC), Some(BTC));
    }

    #[test]
    fn a_unit_an_account_holds_opens_as_lib_units_deactivate() {
        let uses = UnitUse {
            accounts: 1,
            institutions: 2,
            ..UnitUse::default()
        };
        let mut dialog = Dialog::open_on(world(), BTC, uses);
        let view = dialog.view();

        assert_eq!(view.unit.frame.title, "Deactivate unit \u{2014} BTC");
        assert!(view.unit.in_use.is_some());
        assert!(view.usual_units.is_none());

        dialog.send(DeleteUnitEvent::Confirm);

        assert_eq!(
            dialog.router.calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                change: UnitChange::Deactivated,
                code: "BTC".into(),
            }))]
        );
        assert!(
            dialog
                .ports
                .borrow()
                .units
                .unit(BTC)
                .is_some_and(|unit| !unit.is_active)
        );
        assert_eq!(dialog.usual_unit(COINSPOT), Some(BTC), "nothing reassigned");
    }

    #[test]
    fn a_unit_that_came_into_use_under_the_dialog_turns_it_into_deactivate() {
        let mut dialog = Dialog::open(BTC);
        dialog.ports.borrow_mut().usage.uses.insert(
            BTC,
            UnitUse {
                accounts: 1,
                ..UnitUse::default()
            },
        );
        let before = dialog.deletion.borrow().clone();

        dialog.confirm("BTC");

        assert!(dialog.router.calls.is_empty());
        let view = dialog.view();
        assert_eq!(view.unit.frame.title, "Deactivate unit \u{2014} BTC");
        assert!(view.usual_units.is_none());
        assert_eq!(*dialog.deletion.borrow(), before);
    }

    #[test]
    fn a_refusal_is_worded_and_cancel_closes_having_written_nothing() {
        let mut dialog = Dialog::open(BTC);
        dialog.use_unit(KRAKEN, VAS);
        dialog.deletion.borrow_mut().units.units[2].is_active = false;
        let before = dialog.deletion.borrow().clone();

        dialog.confirm("BTC");
        assert_eq!(
            dialog.view().unit.refusal.as_deref(),
            Some("A usual unit you chose has since been deleted or deactivated. Choose another.")
        );

        dialog.confirm("BTC");
        dialog.send(DeleteUnitEvent::Cancel);
        assert_eq!(dialog.router.calls, [RouterCall::CloseDialog(None)]);
        assert_eq!(*dialog.deletion.borrow(), before);
    }

    #[test]
    fn a_unit_gone_opens_no_dialog() {
        lib_locale::init_with_layers("en-US", &[msg::LAYER, lib_units::msg::LAYER]);
        let (_, shared) = InMemoryPorts::sample(now()).shared();
        let port: SharedUnitDeletion = Rc::new(RefCell::new(world()));
        assert!(
            DeleteUnitPresenter::new(shared, port, UnitId::new(), DialogKeys::default()).is_none()
        );
    }

    fn input(dialog: &mut Dialog, inputs: &[DialogInput]) {
        for input in inputs {
            dialog.send(DeleteUnitEvent::Input(input.clone()));
        }
    }

    fn chosen(view: &DeleteUnitViewModel) -> Vec<Option<UnitId>> {
        view.usual_units
            .as_ref()
            .map(|usual_units| {
                usual_units
                    .selects
                    .iter()
                    .map(|named| named.select.chosen.flatten())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn the_field_keys_move_between_the_selects_and_the_arrows_drive_the_focused_one() {
        let mut dialog = Dialog::open(BTC);
        assert_eq!(dialog.view().focus, 0);

        input(
            &mut dialog,
            &[DialogInput::NextField, DialogInput::SelectNext],
        );
        let view = dialog.view();
        assert_eq!(view.focus, 1);
        assert_eq!(chosen(&view), [None, Some(AUD)], "Kraken steps off None");

        input(&mut dialog, &[DialogInput::NextField]);
        assert_eq!(dialog.view().focus, 0, "the field keys wrap");
        input(&mut dialog, &[DialogInput::PreviousField]);
        assert_eq!(dialog.view().focus, 1);
    }

    #[test]
    fn its_text_field_is_the_typed_back_code_whichever_select_is_focused() {
        let mut dialog = Dialog::open(BTC);
        let field = dialog
            .presenter
            .text_field()
            .expect("deleting types the code back");
        assert_eq!(field.label, "Type BTC to confirm");
        assert!(field.focused);
        assert_eq!(
            Some(field),
            dialog.view().unit.confirm,
            "as the Dialog draws it"
        );

        dialog.type_code("BT");
        input(&mut dialog, &[DialogInput::NextField]);
        assert_eq!(dialog.view().focus, 1);
        assert_eq!(
            dialog
                .presenter
                .text_field()
                .map(|field| field.text)
                .as_deref(),
            Some("BT")
        );

        let uses = UnitUse {
            accounts: 1,
            ..UnitUse::default()
        };
        let deactivate = Dialog::open_on(world(), BTC, uses);
        assert_eq!(
            deactivate.presenter.text_field(),
            None,
            "deactivating types nothing"
        );
    }

    #[test]
    fn typing_space_included_goes_to_the_typed_back_code_and_select_confirms() {
        let mut dialog = Dialog::open(BTC);
        input(
            &mut dialog,
            &[
                DialogInput::Text(TextEdit::Insert(' ')),
                DialogInput::Text(TextEdit::Backspace),
                DialogInput::Text(TextEdit::Insert('b')),
                DialogInput::Text(TextEdit::Insert('t')),
                DialogInput::Text(TextEdit::Insert('c')),
            ],
        );
        let view = dialog.view();
        assert!(
            !view.list.is_open(),
            "Space types rather than opening a list"
        );
        assert_eq!(view.unit.confirm.expect("deleting").text, "BTC");

        input(&mut dialog, &[DialogInput::Select]);

        dialog.closed_deleting("BTC");
    }

    #[test]
    fn a_pasted_code_turns_delete_on_and_a_near_miss_or_replaced_selection_does_not() {
        let mut dialog = Dialog::open(BTC);
        let text = |edit| DialogInput::Text(edit);
        let confirm = |dialog: &Dialog| dialog.view().unit.confirm.expect("deleting");

        input(&mut dialog, &[text(TextEdit::Paste("bt\n".into()))]);
        assert_eq!(confirm(&dialog).text, "BT");
        assert!(!dialog.view().unit.frame.can_confirm, "a near miss");

        input(
            &mut dialog,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste(" btc ".into())),
            ],
        );
        assert_eq!(confirm(&dialog).text, "BTC", "upper case, as typing is");
        assert!(dialog.view().unit.frame.can_confirm);

        input(
            &mut dialog,
            &[
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Insert('x')),
            ],
        );
        assert_eq!(confirm(&dialog).text, "BTX", "the selection replaced");
        assert!(!dialog.view().unit.frame.can_confirm);
    }

    #[test]
    fn a_click_opens_a_select_whose_list_select_commits_rather_than_confirming() {
        let mut dialog = Dialog::open(BTC);
        dialog.type_code("BTC");
        dialog.send(DeleteUnitEvent::Select(
            DeleteUnitField::UsualUnit(KRAKEN),
            SelectEvent::Toggle,
        ));
        let view = dialog.view();
        assert_eq!(view.focus, 1);
        assert!(view.list.is_open());

        input(&mut dialog, &[DialogInput::SelectNext, DialogInput::Select]);

        assert!(
            dialog.router.calls.is_empty(),
            "Enter on an open list commits it"
        );
        let view = dialog.view();
        assert!(!view.list.is_open());
        assert_eq!(chosen(&view), [None, Some(AUD)]);
    }

    #[test]
    fn tab_commits_an_open_list_and_back_closes_it_without_picking() {
        let mut dialog = Dialog::open(BTC);
        dialog.send(DeleteUnitEvent::Select(
            DeleteUnitField::UsualUnit(COINSPOT),
            SelectEvent::Toggle,
        ));
        input(
            &mut dialog,
            &[DialogInput::SelectNext, DialogInput::NextField],
        );
        let view = dialog.view();
        assert!(!view.list.is_open());
        assert_eq!(
            chosen(&view),
            [Some(AUD), None],
            "Tab commits the highlight"
        );

        dialog.send(DeleteUnitEvent::Select(
            DeleteUnitField::UsualUnit(KRAKEN),
            SelectEvent::Toggle,
        ));
        input(&mut dialog, &[DialogInput::SelectNext]);
        assert!(dialog.presenter.close_open_select());
        assert_eq!(
            chosen(&dialog.view()),
            [Some(AUD), None],
            "back picks nothing"
        );
        assert!(!dialog.view().list.is_open());
    }

    #[test]
    fn the_legend_reads_the_dialog_keys_and_follows_the_mode() {
        use lib_viper::dialog::dialog_keymap;
        use lib_viper::keymap::KeyBindingConfig;
        let keys = DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()));
        let mut dialog = Dialog::open(BTC);
        let (ports, deletion): (SharedPorts, SharedUnitDeletion) =
            (dialog.ports.clone(), dialog.deletion.clone());
        dialog.presenter =
            DeleteUnitPresenter::new(ports, deletion, BTC, keys).expect("a world Unit");

        let legend: Vec<String> = dialog
            .view()
            .hints
            .into_iter()
            .map(|hint| format!("{} {}", hint.chord, hint.action))
            .collect();
        assert_eq!(legend, ["enter confirm", "esc cancel"]);
    }
}
