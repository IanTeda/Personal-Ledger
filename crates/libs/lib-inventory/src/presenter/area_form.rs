//! The Add and Edit area Dialogs (#495): one form of a single Name field, Edit pre-filled from the
//! Area. An Area's name is unique within its Location only, ignoring case, so the same name in
//! another Location is fine.
//!
//! - The name is checked live against the Location's other Areas, but its problem only shows once
//!   the name has been typed in: a fresh Add Dialog opens with its confirm disabled and no error
//!   showing.
//! - A confirm raises its own Toast and hands the page the Area to select.

use lib_core::{AreaId, LocationId};
use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{DialogFrame, Hint, TextFieldView};

use super::{area_name_error_text, area_refusal_text};
use crate::interactor::{AddArea, EditArea};
use crate::protocols::{InventoryChange, InventoryOutcome, InventoryRow, SharedInventory};
use crate::{Error, Inventory, NameError, msg};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AreaFormEvent {
    /// A Dialog command or typed key: `select` and `submit` confirm a valid form, and typing edits
    /// the Name, the only field.
    Input(DialogInput),
    /// Saves a valid form, as its confirm button does.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The name's problem, once the name has been typed in.
    pub name_error: Option<String>,
    /// `In 12 Elm St. Its items stay with it if you rename it.`, shown while there is no error.
    pub note: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// Edit, rather than Add.
    pub editing: bool,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct AreaFormPresenter {
    keys: DialogKeys,
    inventory: SharedInventory,
    location: LocationId,
    location_name: String,
    /// The Area an Edit saves; `None` on Add.
    editing: Option<AreaId>,
    name: TextField,
    /// Whether the name has been typed in, which is when its error starts to show.
    touched: bool,
    refusal: Option<String>,
}

impl AreaFormPresenter {
    /// A fresh Add form for Location `location`, or `None` when it is gone. `keys` are the Dialog
    /// keymap's chords, which its hints show.
    pub fn add(
        inventory: &SharedInventory,
        location: LocationId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let found = inventory.borrow().location(location)?;
        Some(Self {
            keys,
            inventory: inventory.clone(),
            location,
            location_name: found.name,
            editing: None,
            name: TextField::single_line(""),
            touched: false,
            refusal: None,
        })
    }

    /// The Edit form pre-filled from Area `area`, or `None` when it is gone.
    pub fn edit(inventory: &SharedInventory, area: AreaId, keys: DialogKeys) -> Option<Self> {
        let rows = inventory.borrow().inventory();
        let (location, found) = rows.area(area)?;
        Some(Self {
            keys,
            inventory: inventory.clone(),
            location: location.id,
            location_name: location.name.clone(),
            editing: Some(area),
            name: TextField::single_line(found.name.clone()),
            touched: false,
            refusal: None,
        })
    }
}

impl Presenter for AreaFormPresenter {
    type Event = AreaFormEvent;
    type ViewModel = AreaFormViewModel;
    type Router<'r> = dyn DialogRouter<InventoryOutcome> + 'r;

    fn handle(&mut self, event: AreaFormEvent, router: &mut Self::Router<'_>) {
        match event {
            AreaFormEvent::Input(input) => match input {
                DialogInput::Select | DialogInput::Submit => self.save(router),
                input => {
                    if let DialogInput::Text(edit) = input {
                        self.edit_name(edit);
                    }
                }
            },
            AreaFormEvent::Confirm => self.save(router),
            AreaFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> AreaFormViewModel {
        let editing = self.editing.is_some();
        let (title, submit) = if editing {
            (
                msg::inventory_area_edit_title(),
                msg::inventory_area_edit_submit(),
            )
        } else {
            (
                msg::inventory_area_add_title(),
                msg::inventory_area_add_submit(),
            )
        };
        AreaFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            hints: self.hints(),
            name: self.name_view(),
            name_error: self
                .problem()
                .filter(|_| self.touched)
                .map(area_name_error_text),
            note: msg::inventory_area_in_location(&self.location_name),
            refusal: self.refusal.clone(),
            editing,
        }
    }
}

impl DialogPresenter for AreaFormPresenter {
    type Outcome = InventoryOutcome;

    fn input_event(input: DialogInput) -> AreaFormEvent {
        AreaFormEvent::Input(input)
    }

    fn confirm_event() -> AreaFormEvent {
        AreaFormEvent::Confirm
    }

    fn cancel_event() -> AreaFormEvent {
        AreaFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.problem().is_none()
    }

    /// The name, the form's only field and always focused.
    fn text_field(&self) -> Option<TextFieldView> {
        Some(self.name_view())
    }
}

impl AreaFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            msg::inventory_area_field_name(),
            msg::inventory_area_field_name_placeholder(),
            true,
        )
    }

    /// Cancel and confirm, from the Dialog keys.
    fn hints(&self) -> Vec<Hint> {
        vec![
            self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
            self.keys
                .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
        ]
    }

    fn edit_name(&mut self, edit: TextEdit) {
        self.name.edit(edit);
        self.touched();
    }

    fn touched(&mut self) {
        self.touched = true;
        self.refusal = None;
    }

    /// Saves the form through the Interactors, raises the Toast and closes the Dialog; a refusal
    /// stays on the form. A form that can't confirm does nothing.
    fn save(&mut self, router: &mut dyn DialogRouter<InventoryOutcome>) {
        if !self.can_confirm() {
            return;
        }
        let name = self.name.text().trim().to_string();
        let saved = {
            let mut inventory = self.inventory.borrow_mut();
            match self.editing {
                Some(area) => EditArea {
                    area,
                    name: self.name.text().to_owned(),
                }
                .run(&mut *inventory)
                .map(|()| {
                    (
                        area,
                        InventoryChange::AreaSaved,
                        msg::inventory_toast_area_saved(&name),
                    )
                }),
                None => AddArea {
                    location: self.location,
                    name: self.name.text().to_owned(),
                }
                .run(&mut *inventory)
                .map(|area| {
                    (
                        area,
                        InventoryChange::AreaAdded,
                        msg::inventory_toast_area_added(&name),
                    )
                }),
            }
        };
        match saved {
            Ok((area, change, toast)) => {
                router.notify(Notice::Changed(if change == InventoryChange::AreaSaved {
                    msg::inventory_changed_area_edited(&name)
                } else {
                    msg::inventory_changed_area_added(&name)
                }));
                router.notify(Notice::Toast(ToastKind::Success, toast));
                router.close(Some(InventoryOutcome {
                    change,
                    location: self.location,
                    selected: Some(InventoryRow::Area(area)),
                }));
            }
            Err(refusal) => self.refusal = Some(area_refusal_text(refusal)),
        }
    }

    /// What is wrong with the name, if anything. Checked on the Location alone, as the rule is
    /// the Location's: a scratch Inventory of just that row, so the Items aren't copied.
    fn problem(&self) -> Option<NameError> {
        let location = self.inventory.borrow().location(self.location)?;
        let mut scratch = Inventory {
            locations: vec![location],
            items: Vec::new(),
        };
        let result = match self.editing {
            Some(area) => scratch.edit_area(area, self.name.text()),
            None => scratch
                .add_area(self.location, self.name.text())
                .map(|_| ()),
        };
        if let Err(Error::Name(error)) = result {
            Some(error)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample;
    use super::*;
    use crate::fake::{RecordingRouter, RouterCall};
    use crate::protocols::InventoryRepository as _;

    struct Form {
        presenter: AreaFormPresenter,
        router: RecordingRouter,
        inventory: std::rc::Rc<std::cell::RefCell<crate::fake::InMemoryInventory>>,
    }

    impl Form {
        fn add() -> Self {
            let (inventory, shared) = sample();
            let location = inventory.borrow().locations()[0].id;
            Self {
                presenter: AreaFormPresenter::add(&shared, location, DialogKeys::default())
                    .expect("seeded"),
                router: RecordingRouter::default(),
                inventory,
            }
        }

        fn edit() -> Self {
            let (inventory, shared) = sample();
            let area = inventory.borrow().locations()[0].areas[0].id;
            Self {
                presenter: AreaFormPresenter::edit(&shared, area, DialogKeys::default())
                    .expect("seeded"),
                router: RecordingRouter::default(),
                inventory,
            }
        }

        fn send(&mut self, event: AreaFormEvent) -> Vec<RouterCall> {
            self.presenter.handle(event, &mut self.router);
            self.router.take()
        }

        fn view(&self) -> AreaFormViewModel {
            self.presenter.view_model()
        }

        fn type_name(&mut self, name: &str) {
            for edit in std::iter::once(TextEdit::SelectAll)
                .chain((name.is_empty()).then_some(TextEdit::Backspace))
                .chain(lib_viper::typed(name))
            {
                self.send(AreaFormEvent::Input(DialogInput::Text(edit)));
            }
        }

        fn confirm(&mut self) -> Vec<RouterCall> {
            self.presenter
                .handle(AreaFormEvent::Confirm, &mut self.router);
            self.router.take()
        }

        fn areas(&self) -> Vec<String> {
            self.inventory.borrow().locations()[0]
                .areas
                .iter()
                .map(|a| a.name.clone())
                .collect()
        }
    }

    #[test]
    fn a_fresh_add_form_cannot_confirm_and_shows_no_error_until_typed_in() {
        let mut form = Form::add();
        let view = form.view();

        assert!(!view.frame.can_confirm);
        assert_eq!(view.frame.title, "Add area");
        assert_eq!(view.name_error, None);
        assert_eq!(
            view.note,
            "In 12 Elm St contents. Its items stay with it if you rename it."
        );
        assert_eq!(form.confirm(), [], "an empty name confirms nothing");

        form.type_name("");
        assert_eq!(
            form.view().name_error.as_deref(),
            Some("Give the area a name.")
        );
    }

    #[test]
    fn a_name_in_the_locations_other_areas_is_refused_ignoring_case_but_not_its_own() {
        let mut form = Form::add();
        let existing = form.areas()[0].to_uppercase();

        form.type_name(&existing);
        assert!(!form.view().frame.can_confirm);
        assert_eq!(
            form.view().name_error.as_deref(),
            Some("Another area in this location already has that name.")
        );

        let mut edit = Form::edit();
        let own = edit.areas()[0].to_uppercase();
        edit.type_name(&own);
        assert!(edit.view().frame.can_confirm, "an Area keeps its own name");
    }

    #[test]
    fn adding_writes_the_area_last_raises_its_toast_then_closes_on_it() {
        let mut form = Form::add();
        let location = form.inventory.borrow().locations()[0].id;
        form.type_name(" Attic ");

        let calls = form.confirm();

        let areas = form.inventory.borrow().locations()[0].areas.clone();
        let added = areas.last().cloned().expect("the added row");
        assert_eq!(added.name, "Attic");
        assert_eq!(
            calls,
            vec![
                RouterCall::Notice(Notice::Changed("Add area Attic".into())),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Added area \"Attic\"".into()
                )),
                RouterCall::CloseDialog(Some(InventoryOutcome {
                    change: InventoryChange::AreaAdded,
                    location,
                    selected: Some(InventoryRow::Area(added.id)),
                })),
            ]
        );
    }

    #[test]
    fn editing_renames_the_area_in_place() {
        let mut form = Form::edit();
        let before = form.areas();
        assert_eq!(form.view().name.text, before[0]);
        assert_eq!(form.view().frame.title, "Edit area");

        form.type_name("Lounge");
        let calls = form.confirm();

        let after = form.areas();
        assert_eq!(
            (&after[0], after.len()),
            (&"Lounge".to_string(), before.len())
        );
        assert!(matches!(
            calls.last(),
            Some(RouterCall::CloseDialog(Some(InventoryOutcome {
                change: InventoryChange::AreaSaved,
                ..
            })))
        ));
        assert_eq!(
            calls.first(),
            Some(&RouterCall::Notice(Notice::Changed(
                "Edit area Lounge".into()
            )))
        );
        assert_eq!(
            calls.get(1),
            Some(&RouterCall::Notice(Notice::Toast(
                ToastKind::Success,
                "Saved area \"Lounge\"".into()
            )))
        );
    }

    #[test]
    fn an_area_removed_under_the_dialog_is_refused_and_the_form_stays() {
        let mut form = Form::edit();
        form.type_name("Lounge");
        form.inventory.borrow_mut().locations[0].areas.clear();

        assert_eq!(form.confirm(), []);
        assert_eq!(
            form.view().refusal.as_deref(),
            Some("That location or area has gone or changed, so nothing was saved.")
        );
    }

    #[test]
    fn cancel_closes_without_an_outcome() {
        let mut form = Form::add();

        assert_eq!(
            form.send(AreaFormEvent::Cancel),
            [RouterCall::CloseDialog(None)]
        );
    }

    #[test]
    fn the_dialog_for_a_gone_row_is_not_built() {
        let (_, shared) = sample();

        assert!(
            AreaFormPresenter::add(&shared, LocationId::seed(9_999), DialogKeys::default())
                .is_none()
        );
        assert!(
            AreaFormPresenter::edit(&shared, AreaId::seed(9_999), DialogKeys::default()).is_none()
        );
    }

    #[test]
    fn typed_keys_edit_the_name_and_select_confirms_a_valid_one() {
        let mut form = Form::add();
        assert_eq!(form.send(AreaFormEvent::Input(DialogInput::Select)), []);

        for ch in "Atticx".chars() {
            form.send(AreaFormEvent::Input(DialogInput::Text(TextEdit::Insert(
                ch,
            ))));
        }
        form.send(AreaFormEvent::Input(DialogInput::Text(TextEdit::Backspace)));
        form.send(AreaFormEvent::Input(DialogInput::NextField));
        assert_eq!(form.view().name.text, "Attic");
        let calls = form.send(AreaFormEvent::Input(DialogInput::Submit));

        assert!(matches!(
            calls.as_slice(),
            [_changed, _toast, RouterCall::CloseDialog(Some(_))]
        ));
    }

    #[test]
    fn its_text_field_is_the_name_as_typed() {
        let mut form = Form::add();
        let field = form.presenter.text_field().expect("the name is focused");
        assert_eq!(field.label, "Name");
        assert!(field.focused);
        form.type_name("Loft");
        assert_eq!(
            form.presenter
                .text_field()
                .map(|field| field.text)
                .as_deref(),
            Some("Loft")
        );
    }

    #[test]
    fn a_paste_fills_the_name_and_replaces_a_selection() {
        let mut form = Form::add();
        let text = |edit| AreaFormEvent::Input(DialogInput::Text(edit));

        form.send(text(TextEdit::Paste("Attic\n".into())));
        assert_eq!(form.view().name.text, "Attic");
        assert!(form.view().frame.can_confirm);

        form.send(text(TextEdit::SelectAll));
        form.send(text(TextEdit::Paste("Loft".into())));
        let view = form.view();
        assert_eq!(view.name.text, "Loft");
        assert_eq!(view.name.caret, 4);
    }
}
