//! The Add and Edit tag Dialogs (`docs/ux/desktop-mockups/19-tags/README.md`'s 7b and 7c): one
//! form, Edit pre-filled from the Tag.
//!
//! - The fields, in `Tab` order: Name, the Colour swatch row, the free hex box and, on Edit only,
//!   the Active checkbox (#353: a Tag is deactivated and reactivated from Edit).
//! - The hex box is the one source of the colour. Picking a swatch writes its value there and
//!   "none" empties it, so a typed value and a picked one can never disagree. It holds at most
//!   `#` and six digits.
//! - The name is required, needs a letter or a digit, and is unique once case, spaces and
//!   punctuation are ignored (ADR-0015), checked live against every other Tag. An empty name is
//!   not reported, only kept from confirming.
//!
//! The Tag's usage is read when an Edit opens, as the Dialog is modal. Saving raises no Toast: the
//! page selects the Tag instead. Its hints are built from the [`DialogKeys`] it is handed at open,
//! so they follow `[keybindings]`.

use lib_core::{HexColor, TagId};
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, NEXT_FIELD, SELECT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{DialogFrame, Hint, TextFieldView, count};

use super::name_error_text;
use crate::interactor::{AddTag, DeactivateTag, EditTag, ReactivateTag};
use crate::protocols::{SharedPorts, TagChange, TagsOutcome};
use crate::{Error, Tag, TagDraft, msg, name_error, swatches};

/// The form's fields, in `Tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TagField {
    #[default]
    Name,
    /// The swatch row: "none" then the [`swatches`] presets.
    Swatches,
    /// The free hex field beside the swatches.
    Hex,
    /// The Edit Dialog's Active checkbox; Add has none.
    Active,
}

impl TagField {
    const ADD_ORDER: [Self; 3] = [Self::Name, Self::Swatches, Self::Hex];
    const EDIT_ORDER: [Self; 4] = [Self::Name, Self::Swatches, Self::Hex, Self::Active];
}

/// The picker's choices: "none" at 0, then the six presets.
const PICKS: usize = 7;

/// The longest the hex box holds: `#` and six digits, since any more can only be a typo.
const HEX_LEN: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagFormEvent {
    /// A Dialog command or typed key. What it means is the focused field's: `select` and `submit`
    /// confirm a valid form; typing edits a text field and goes nowhere on the swatches or Active;
    /// `←`/`→` step the swatch row, stopping at either end (from a custom colour they start at
    /// "none"); `Space` toggles Active on Edit; the field keys move focus, wrapping.
    Input(DialogInput),
    /// A click on a swatch: 0 for "none", `1..=6` for a preset.
    Pick(usize),
    /// `Space` on, or a click of, the Active checkbox.
    ToggleActive,
    /// A click on a field.
    Focus(TagField),
    /// Saves a valid form and closes the Dialog; a refusal stays on the form.
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// The name's problem, checked live.
    pub name_error: Option<String>,
    pub colour: ColourField,
    /// The Edit Dialog's Active checkbox.
    pub active: Option<ActiveField>,
    /// The note under the fields.
    pub callout: String,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// Edit, rather than Add.
    pub editing: bool,
    pub focused: TagField,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// The Colour field as drawn: a "none" chip, the preset swatches and the hex box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColourField {
    pub label: String,
    pub none: String,
    pub swatches: Vec<Swatch>,
    /// The highlighted pick: 0 for "none", `1..=6` for a preset, `None` for any other colour.
    pub picked: Option<usize>,
    /// Whether the swatch row has keyboard focus.
    pub row_focused: bool,
    pub hex: TextFieldView,
    /// The colour the hex box holds, once it parses.
    pub preview: Option<HexColor>,
    /// Set while the hex box holds something that isn't a colour.
    pub error: Option<String>,
}

/// One preset swatch: its pick index (`1..=6`) and colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swatch {
    pub pick: usize,
    pub color: HexColor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveField {
    pub label: String,
    pub hint: String,
    pub checked: bool,
    pub focused: bool,
}

/// The Tag an Edit saves, as it opened.
struct Editing {
    id: TagId,
    /// The Transactions carrying it, for the callout.
    transactions: usize,
}

pub struct TagFormPresenter {
    ports: SharedPorts,
    keys: DialogKeys,
    editing: Option<Editing>,
    name: TextField,
    hex: TextField,
    is_active: bool,
    focused: TagField,
    refusal: Option<String>,
}

impl TagFormPresenter {
    /// A fresh Add form: no name and no colour (#352: a new Tag has none). `keys` are the Dialog
    /// keymap's chords, which its hints show.
    pub fn add(ports: SharedPorts, keys: DialogKeys) -> Self {
        Self {
            ports,
            keys,
            editing: None,
            name: TextField::single_line(""),
            hex: TextField::single_line(""),
            is_active: true,
            focused: TagField::Name,
            refusal: None,
        }
    }

    /// The Edit form pre-filled from Tag `id`, or `None` when it is gone.
    pub fn edit(ports: SharedPorts, id: TagId, keys: DialogKeys) -> Option<Self> {
        let (tag, transactions) = {
            let ports = ports.borrow();
            (ports.tag(id)?, ports.tag_usage(id).transactions)
        };
        Some(Self {
            ports,
            keys,
            editing: Some(Editing { id, transactions }),
            name: TextField::single_line(tag.name),
            hex: TextField::single_line(
                tag.color
                    .map(|colour| colour.as_str().to_string())
                    .unwrap_or_default(),
            ),
            is_active: tag.is_active,
            focused: TagField::Name,
            refusal: None,
        })
    }
}

impl Presenter for TagFormPresenter {
    type Event = TagFormEvent;
    type ViewModel = TagFormViewModel;
    type Router<'r> = dyn DialogRouter<TagsOutcome> + 'r;

    fn handle(&mut self, event: TagFormEvent, router: &mut Self::Router<'_>) {
        match event {
            TagFormEvent::Input(input) => self.input(input, router),
            TagFormEvent::Pick(index) => self.pick(index),
            TagFormEvent::ToggleActive => {
                if self.editing.is_some() {
                    self.is_active = !self.is_active;
                }
            }
            TagFormEvent::Focus(field) => {
                if self.order().contains(&field) {
                    self.focused = field;
                }
            }
            TagFormEvent::Confirm => self.save(router),
            TagFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> TagFormViewModel {
        let editing = self.editing.is_some();
        let (title, submit) = match &self.editing {
            Some(_) => (
                msg::tags_edit_title(&self.original_name()),
                msg::tags_edit_submit(),
            ),
            None => (msg::tags_add_title(), msg::tags_add_submit()),
        };
        let colour = self.colour();
        TagFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.can_confirm(),
                destructive: false,
                hints: Vec::new(),
            },
            name: self.name_view(),
            name_error: self.name_problem().map(|error| name_error_text(&error)),
            colour: ColourField {
                label: msg::tags_field_colour(),
                none: msg::tags_colour_none(),
                swatches: swatches()
                    .into_iter()
                    .zip(1..)
                    .map(|(color, pick)| Swatch { pick, color })
                    .collect(),
                picked: self.picked(),
                row_focused: self.focused == TagField::Swatches,
                hex: self.hex_view(),
                preview: colour.clone().ok().flatten(),
                error: colour.is_err().then(msg::tags_error_hex),
            },
            active: editing.then(|| ActiveField {
                label: msg::tags_field_active(),
                hint: msg::tags_active_hint(),
                checked: self.is_active,
                focused: self.focused == TagField::Active,
            }),
            callout: match &self.editing {
                Some(editing) => msg::tags_edit_callout(count(editing.transactions)),
                None => msg::tags_add_callout(),
            },
            refusal: self.refusal.clone(),
            editing,
            focused: self.focused,
            hints: self.hints(),
        }
    }
}

impl DialogPresenter for TagFormPresenter {
    type Outcome = TagsOutcome;

    fn input_event(input: DialogInput) -> TagFormEvent {
        TagFormEvent::Input(input)
    }

    fn confirm_event() -> TagFormEvent {
        TagFormEvent::Confirm
    }

    fn cancel_event() -> TagFormEvent {
        TagFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.problem().is_none() && self.colour().is_ok()
    }

    /// The name or the hex field, whichever is focused.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            TagField::Name => Some(self.name_view()),
            TagField::Hex => Some(self.hex_view()),
            TagField::Swatches | TagField::Active => None,
        }
    }
}

impl TagFormPresenter {
    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::tags_name_placeholder(),
            self.focused == TagField::Name,
        )
    }

    fn hex_view(&self) -> TextFieldView {
        self.hex.view(
            msg::tags_field_colour(),
            msg::tags_hex_placeholder(),
            self.focused == TagField::Hex,
        )
    }

    /// Reads `input` for the focused field.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<TagsOutcome>) {
        match input {
            DialogInput::NextField => self.cycle(false),
            DialogInput::PreviousField => self.cycle(true),
            DialogInput::Select | DialogInput::Submit => self.save(router),
            DialogInput::SelectNext | DialogInput::SelectPrevious => {}
            DialogInput::Left | DialogInput::Right => {
                if self.focused == TagField::Swatches {
                    self.step_pick(input == DialogInput::Right);
                }
            }
            DialogInput::Text(TextEdit::Insert(' ')) if self.focused == TagField::Active => {
                self.is_active = !self.is_active;
            }
            DialogInput::Text(edit) => self.edit_text(edit),
        }
    }

    /// Edits the focused text field; the swatch row and Active take no text.
    fn edit_text(&mut self, edit: TextEdit) {
        match self.focused {
            TagField::Name => {
                self.name.edit(edit);
                self.refusal = None;
            }
            TagField::Hex => {
                self.hex.edit(edit);
                // A colour is at most `HEX_LEN` characters, typed or pasted.
                if self.hex.text().chars().count() > HEX_LEN {
                    let capped: String = self.hex.text().chars().take(HEX_LEN).collect();
                    self.hex.set_text(capped);
                }
            }
            TagField::Swatches | TagField::Active => {}
        }
    }

    /// Steps the pick one along, stopping at either end; from a custom colour it starts at "none".
    fn step_pick(&mut self, forward: bool) {
        let next = match (self.picked(), forward) {
            (None, _) => 0,
            (Some(index), true) => (index + 1).min(PICKS - 1),
            (Some(index), false) => index.saturating_sub(1),
        };
        self.pick(next);
    }

    /// Saves the form through the Interactors and closes the Dialog; a refusal stays on the form.
    /// A form that can't confirm does nothing.
    fn save(&mut self, router: &mut dyn DialogRouter<TagsOutcome>) {
        let Some(draft) = self.draft().filter(|_| self.can_confirm()) else {
            return;
        };
        let saved = {
            let mut ports = self.ports.borrow_mut();
            let tags: &mut dyn crate::TagRepository = &mut *ports;
            match &self.editing {
                Some(editing) => EditTag {
                    id: editing.id,
                    draft,
                }
                .run(&mut *tags)
                .and_then(|tag| match (tag.is_active, self.is_active) {
                    (true, false) => DeactivateTag(tag.id).run(&mut *tags),
                    (false, true) => ReactivateTag(tag.id).run(&mut *tags),
                    _ => Ok(tag),
                }),
                None => AddTag(draft).run(&mut *tags),
            }
        };
        match saved {
            Ok(tag) => {
                router.notify(Notice::Changed(if self.editing.is_some() {
                    msg::tags_changed_edited(&tag.name)
                } else {
                    msg::tags_changed_added(&tag.name)
                }));
                router.close(Some(TagsOutcome {
                    change: TagChange::Saved,
                    id: tag.id,
                    name: tag.name,
                }));
            }
            Err(refusal) => self.refusal = Some(name_error_text(&refusal)),
        }
    }

    /// The Tag's name before this edit, for the title.
    fn original_name(&self) -> String {
        self.editing
            .as_ref()
            .and_then(|editing| self.ports.borrow().tag(editing.id))
            .map(|tag: Tag| tag.name)
            .unwrap_or_else(|| self.name.text().to_string())
    }

    fn order(&self) -> &'static [TagField] {
        if self.editing.is_some() {
            &TagField::EDIT_ORDER
        } else {
            &TagField::ADD_ORDER
        }
    }

    fn cycle(&mut self, backward: bool) {
        let order = self.order();
        let at = order
            .iter()
            .position(|field| *field == self.focused)
            .unwrap_or(0);
        let next = if backward {
            at + order.len() - 1
        } else {
            at + 1
        };
        self.focused = order[next % order.len()];
    }

    /// The colour the hex box holds: `Ok(None)` when blank, `Err` while it isn't `#RRGGBB`.
    fn colour(&self) -> Result<Option<HexColor>, lib_core::HexColorError> {
        if self.hex.text().trim().is_empty() {
            return Ok(None);
        }
        HexColor::parse(self.hex.text()).map(Some)
    }

    /// The highlighted pick: 0 for "none", `1..=6` for a preset, `None` for any other colour.
    fn picked(&self) -> Option<usize> {
        match self.colour() {
            Ok(None) => Some(0),
            Ok(Some(colour)) => swatches()
                .iter()
                .position(|preset| *preset == colour)
                .map(|index| index + 1),
            Err(_) => None,
        }
    }

    /// Picks "none" (0) or a preset (`1..=6`); anything else is ignored.
    fn pick(&mut self, index: usize) {
        match index {
            0 => self.hex.set_text(""),
            _ => {
                if let Some(preset) = swatches().get(index - 1) {
                    self.hex.set_text(preset.as_str());
                }
            }
        }
    }

    /// What the Dialog submits, or `None` while the hex box is invalid.
    fn draft(&self) -> Option<TagDraft> {
        Some(TagDraft {
            name: self.name.text().to_string(),
            color: self.colour().ok()?,
        })
    }

    fn own_id(&self) -> Option<TagId> {
        self.editing.as_ref().map(|editing| editing.id)
    }

    /// The name's problem against every other Tag, an empty name included.
    fn problem(&self) -> Option<Error> {
        name_error(&self.ports.borrow().tags(), self.own_id(), self.name.text())
    }

    /// The name's problem to show: none while it is empty.
    fn name_problem(&self) -> Option<Error> {
        if self.name.text().trim().is_empty() {
            return None;
        }
        self.problem()
    }

    /// Cancel and confirm, then the keys the form adds: the next field, the swatch row and, on
    /// Edit, Active. The swatch row's arrows and Active's `space` are no Dialog command, so their
    /// chords are the keys themselves.
    fn hints(&self) -> Vec<Hint> {
        let mut hints = vec![
            self.keys.hint(BACK, lib_locale::msg::dialog_hint_cancel()),
            self.keys
                .hint(SELECT, lib_locale::msg::dialog_hint_confirm()),
            self.keys
                .hint(NEXT_FIELD, lib_locale::msg::dialog_hint_next_field()),
            Hint::new("\u{2190}/\u{2192}", msg::tags_hint_colour()),
        ];
        if self.editing.is_some() {
            hints.push(Hint::new("space", msg::tags_hint_toggle_active()));
        }
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{dialog_keys, sample};
    use super::*;

    /// One event or several, so a typed field and plain events share one list.
    trait Steps {
        fn steps(self) -> Vec<TagFormEvent>;
    }

    impl Steps for TagFormEvent {
        fn steps(self) -> Vec<TagFormEvent> {
            vec![self]
        }
    }

    impl Steps for Vec<TagFormEvent> {
        fn steps(self) -> Vec<TagFormEvent> {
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
    use crate::TagRepository as _;
    use crate::fake::{RecordingRouter, RouterCall};

    const SHARED: TagId = TagId::seed(2);
    const BALI: TagId = TagId::seed(8);

    fn input(form: &mut TagFormPresenter, inputs: &[DialogInput]) -> Vec<RouterCall> {
        send(
            form,
            inputs.iter().cloned().map(TagFormEvent::Input).collect(),
        )
    }

    fn type_text(form: &mut TagFormPresenter, text: &str) {
        for ch in text.chars() {
            input(form, &[DialogInput::Text(TextEdit::Insert(ch))]);
        }
    }

    fn send(form: &mut TagFormPresenter, events: Vec<TagFormEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    /// `text` typed over the whole of `field`, as a person clicks it, selects all and types.
    fn typed_in(field: TagField, text: &str) -> Vec<TagFormEvent> {
        let cleared = text.is_empty().then_some(TextEdit::Backspace);
        std::iter::once(TagFormEvent::Focus(field))
            .chain(
                std::iter::once(TextEdit::SelectAll)
                    .chain(cleared)
                    .chain(lib_viper::typed(text))
                    .map(|edit| TagFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    fn name(text: &str) -> Vec<TagFormEvent> {
        typed_in(TagField::Name, text)
    }

    fn hex(text: &str) -> Vec<TagFormEvent> {
        typed_in(TagField::Hex, text)
    }

    fn confirm(form: &mut TagFormPresenter) -> Vec<RouterCall> {
        send(form, events![TagFormPresenter::confirm_event()])
    }

    #[test]
    fn its_text_field_follows_the_focus_between_the_name_and_the_hex() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        let label = |form: &TagFormPresenter| form.text_field().map(|field| field.label);

        type_text(&mut form, "bali");
        assert_eq!(label(&form).as_deref(), Some("Name"));
        assert_eq!(
            form.text_field().map(|field| field.text).as_deref(),
            Some("bali")
        );
        send(&mut form, events![TagFormEvent::Focus(TagField::Swatches)]);
        assert_eq!(label(&form), None, "the swatches are no text field");
        send(&mut form, events![TagFormEvent::Focus(TagField::Hex)]);
        let field = form.text_field().expect("the hex is focused");
        assert_eq!(field.label, "Colour");
        assert!(field.focused);
    }

    #[test]
    fn a_new_form_has_no_name_no_colour_and_cannot_confirm() {
        let (_, shared) = sample();
        let view = TagFormPresenter::add(shared, DialogKeys::default()).view_model();

        assert_eq!(view.frame.title, "Add tag");
        assert_eq!(view.frame.submit, "Add tag");
        assert!(!view.frame.can_confirm);
        assert!(!view.frame.destructive);
        assert_eq!(view.name_error, None, "an empty name is kept, not reported");
        assert_eq!(view.colour.picked, Some(0));
        assert_eq!(view.colour.swatches.len(), 6);
        assert_eq!(view.active, None);
        assert!(view.callout.contains("matched ignoring case"));
        assert_eq!(view.focused, TagField::Name);
    }

    #[test]
    fn the_name_rule_is_a_form_error_checked_live() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        let error = |form: &TagFormPresenter| form.view_model().name_error;

        send(&mut form, events![name("Tax Deductible")]);
        assert_eq!(
            error(&form).as_deref(),
            Some("tax-deductible already exists")
        );
        assert!(!form.view_model().frame.can_confirm);
        send(&mut form, events![name("- !")]);
        assert_eq!(
            error(&form).as_deref(),
            Some("A tag name needs a letter or a digit")
        );
        assert!(!form.view_model().frame.can_confirm);
        send(&mut form, events![name("bali-2025")]);
        assert_eq!(
            error(&form).as_deref(),
            Some("Bali 2025 already exists"),
            "an inactive Tag's name stays taken"
        );
        send(&mut form, events![name("holiday")]);
        assert_eq!(error(&form), None);
        assert!(form.view_model().frame.can_confirm);
    }

    #[test]
    fn a_swatch_fills_the_hex_box_and_none_empties_it() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());

        send(&mut form, events![TagFormEvent::Pick(4)]);
        let view = form.view_model();
        assert_eq!(view.colour.hex.text, "#4A7C9E");
        assert_eq!(view.colour.picked, Some(4));
        assert_eq!(view.colour.preview, Some(swatches()[3].clone()));
        send(&mut form, events![TagFormEvent::Pick(0)]);
        assert_eq!(form.view_model().colour.hex.text, "");
        send(&mut form, events![TagFormEvent::Pick(99)]);
        assert_eq!(form.view_model().colour.picked, Some(0), "no such pick");
    }

    #[test]
    fn stepping_the_pick_stops_at_either_end_and_restarts_from_a_custom_colour() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        let step = |form: &mut TagFormPresenter, forward| {
            let arrow = if forward {
                DialogInput::Right
            } else {
                DialogInput::Left
            };
            send(form, events![TagFormEvent::Focus(TagField::Swatches)]);
            input(form, &[arrow]);
            form.view_model().colour.picked
        };

        assert_eq!(step(&mut form, false), Some(0));
        for _ in 0..10 {
            step(&mut form, true);
        }
        assert_eq!(form.view_model().colour.picked, Some(PICKS - 1));
        send(&mut form, events![hex("#123456")]);
        assert_eq!(form.view_model().colour.picked, None);
        assert_eq!(step(&mut form, true), Some(0));
    }

    #[test]
    fn typing_edits_the_focused_text_field_and_backspace_removes() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());

        type_text(&mut form, "holidxx");
        input(
            &mut form,
            &[
                DialogInput::Text(TextEdit::Backspace),
                DialogInput::Text(TextEdit::Backspace),
            ],
        );
        type_text(&mut form, "ay");
        assert_eq!(form.view_model().name.text, "holiday");
        input(&mut form, &[DialogInput::NextField, DialogInput::NextField]);
        type_text(&mut form, "#1234567890");
        assert_eq!(form.view_model().colour.hex.text, "#123456", "stops at 7");
        assert_eq!(form.view_model().name.text, "holiday");
    }

    #[test]
    fn a_paste_and_a_selection_replace_edit_the_name_and_the_hex_stops_at_its_length() {
        use lib_viper::text_field::TextEdit;

        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        let text = |edit| DialogInput::Text(edit);

        input(&mut form, &[text(TextEdit::Paste("holiday\n".into()))]);
        input(
            &mut form,
            &[
                text(TextEdit::SelectAll),
                text(TextEdit::Paste(" gift ".into())),
            ],
        );
        assert_eq!(form.view_model().name.text, "gift");

        input(&mut form, &[DialogInput::NextField, DialogInput::NextField]);
        input(&mut form, &[text(TextEdit::Paste("#1234567890".into()))]);
        assert_eq!(form.view_model().colour.hex.text, "#123456", "stops at 7");
    }

    #[test]
    fn typing_on_the_swatches_goes_nowhere_and_the_arrows_step_the_pick() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        input(&mut form, &[DialogInput::NextField]);

        type_text(&mut form, "xyz");
        assert_eq!(form.view_model().name.text, "");
        assert_eq!(form.view_model().colour.hex.text, "");
        input(&mut form, &[DialogInput::Right, DialogInput::Right]);
        assert_eq!(form.view_model().colour.picked, Some(2));
        input(&mut form, &[DialogInput::Left]);
        assert_eq!(form.view_model().colour.picked, Some(1));
        input(&mut form, &[DialogInput::NextField]);
        input(&mut form, &[DialogInput::Left]);
        assert_eq!(
            form.view_model().colour.picked,
            Some(1),
            "the hex box takes no arrows"
        );
    }

    #[test]
    fn space_toggles_active_on_an_edit_and_nothing_else_types_there() {
        let (_, shared) = sample();
        let mut form =
            TagFormPresenter::edit(shared, SHARED, DialogKeys::default()).expect("a sample Tag");
        send(&mut form, events![TagFormEvent::Focus(TagField::Active)]);

        type_text(&mut form, "x");
        assert!(form.view_model().active.is_some_and(|a| a.checked));
        input(&mut form, &[DialogInput::Text(TextEdit::Insert(' '))]);
        assert!(form.view_model().active.is_some_and(|a| !a.checked));
        assert_eq!(form.view_model().name.text, "shared");
    }

    #[test]
    fn select_and_submit_confirm_a_valid_form_from_any_field_and_only_that() {
        let (ports, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());

        assert_eq!(input(&mut form, &[DialogInput::Select]), [], "no name yet");
        assert_eq!(input(&mut form, &[DialogInput::Submit]), []);
        type_text(&mut form, "holiday");
        input(&mut form, &[DialogInput::NextField]);
        let calls = input(&mut form, &[DialogInput::Submit]);

        assert!(matches!(
            calls.as_slice(),
            [RouterCall::Notice(_), RouterCall::CloseDialog(Some(outcome))] if outcome.name == "holiday"
        ));
        assert!(
            ports
                .borrow()
                .tags
                .tags()
                .iter()
                .any(|t| t.name == "holiday")
        );
    }

    #[test]
    fn a_typed_hex_is_any_colour_and_an_unfinished_one_blocks_confirming() {
        let (_, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        send(&mut form, events![name("camping")]);

        send(&mut form, events![hex("#12")]);
        let view = form.view_model();
        assert_eq!(
            view.colour.error.as_deref(),
            Some("A colour is # and six hex digits, e.g. #4A7C9E")
        );
        assert!(!view.frame.can_confirm);
        send(&mut form, events![hex("#123456")]);
        let view = form.view_model();
        assert_eq!(view.colour.error, None);
        assert!(view.colour.preview.is_some());
        assert!(view.frame.can_confirm);
        send(&mut form, events![hex("#1234567890")]);
        assert_eq!(
            form.view_model().colour.hex.text,
            "#123456",
            "the box stops at # and six digits"
        );
    }

    #[test]
    fn tab_cycles_the_fields_and_only_edit_reaches_active() {
        let (_, shared) = sample();
        let mut add = TagFormPresenter::add(shared.clone(), DialogKeys::default());
        let mut edit =
            TagFormPresenter::edit(shared, SHARED, DialogKeys::default()).expect("a sample Tag");
        let walk = |form: &mut TagFormPresenter, event: TagFormEvent, times| {
            let mut seen = Vec::new();
            for _ in 0..times {
                send(form, events![event.clone()]);
                seen.push(form.view_model().focused);
            }
            seen
        };

        assert_eq!(
            walk(&mut add, TagFormEvent::Input(DialogInput::NextField), 4),
            [
                TagField::Swatches,
                TagField::Hex,
                TagField::Name,
                TagField::Swatches
            ]
        );
        assert_eq!(
            walk(&mut edit, TagFormEvent::Input(DialogInput::NextField), 4),
            [
                TagField::Swatches,
                TagField::Hex,
                TagField::Active,
                TagField::Name
            ]
        );
        assert_eq!(
            walk(
                &mut edit,
                TagFormEvent::Input(DialogInput::PreviousField),
                1
            ),
            [TagField::Active]
        );
        send(&mut add, events![TagFormEvent::Focus(TagField::Active)]);
        assert_eq!(
            add.view_model().focused,
            TagField::Swatches,
            "Add has no Active"
        );
        send(&mut add, events![TagFormEvent::ToggleActive]);
        assert_eq!(add.view_model().active, None);
    }

    #[test]
    fn an_edit_is_pre_filled_and_may_keep_its_own_name_but_not_take_anothers() {
        let (ports, shared) = sample();
        ports.borrow_mut().usage.uses.insert(
            SHARED,
            crate::TagUse {
                transactions: 9,
                ..crate::TagUse::default()
            },
        );
        let mut form = TagFormPresenter::edit(shared.clone(), SHARED, DialogKeys::default())
            .expect("a sample Tag");

        let view = form.view_model();
        assert_eq!(view.frame.title, "Edit tag \u{2014} shared");
        assert_eq!(view.frame.submit, "Save");
        assert_eq!(view.name.text, "shared");
        assert_eq!(view.colour.hex.text, "#4A7C9E");
        assert_eq!(view.colour.picked, Some(4));
        assert_eq!(
            view.active,
            Some(ActiveField {
                label: "Active".into(),
                hint: "inactive tags aren't offered when tagging a split".into(),
                checked: true,
                focused: false,
            })
        );
        assert!(view.callout.starts_with("Used by 9 transactions."));
        assert!(view.frame.can_confirm);
        send(&mut form, events![name("Shared")]);
        assert_eq!(form.view_model().name_error, None);
        send(&mut form, events![name("gift!")]);
        assert_eq!(
            form.view_model().name_error.as_deref(),
            Some("gift already exists")
        );
        assert!(TagFormPresenter::edit(shared, TagId::seed(999), DialogKeys::default()).is_none());
    }

    #[test]
    fn confirming_an_add_writes_the_tag_active_and_closes_with_it() {
        let (ports, shared) = sample();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());
        send(
            &mut form,
            events![
                name("  holiday "),
                TagFormEvent::Pick(2),
                TagFormEvent::Cancel,
            ],
        );

        let calls = confirm(&mut form);

        let added = ports
            .borrow()
            .tags
            .tags()
            .into_iter()
            .find(|tag| tag.name == "holiday")
            .expect("the Tag was written");
        assert!(added.is_active);
        assert_eq!(added.color, Some(swatches()[1].clone()));
        assert_eq!(
            calls,
            [
                RouterCall::Notice(Notice::Changed("Add tag holiday".into())),
                RouterCall::CloseDialog(Some(TagsOutcome {
                    change: TagChange::Saved,
                    id: added.id,
                    name: "holiday".into(),
                }))
            ],
            "a save raises no Toast"
        );
    }

    #[test]
    fn a_form_that_cannot_confirm_writes_nothing() {
        let (ports, shared) = sample();
        let before = ports.borrow().tags.clone();
        let mut form = TagFormPresenter::add(shared, DialogKeys::default());

        assert_eq!(confirm(&mut form), []);
        send(&mut form, events![name("holiday"), hex("#12")]);
        assert_eq!(confirm(&mut form), []);
        assert_eq!(ports.borrow().tags, before);
    }

    #[test]
    fn confirming_an_edit_renames_recolours_and_deactivates_together() {
        let (ports, shared) = sample();
        let mut form =
            TagFormPresenter::edit(shared, SHARED, DialogKeys::default()).expect("a sample Tag");
        send(
            &mut form,
            events![
                name("Shared costs"),
                TagFormEvent::Pick(0),
                TagFormEvent::ToggleActive,
            ],
        );

        let calls = confirm(&mut form);

        let saved = ports.borrow().tags.tag(SHARED).expect("still there");
        assert_eq!(
            (saved.name.as_str(), saved.color, saved.is_active),
            ("Shared costs", None, false)
        );
        assert_eq!(
            calls,
            [
                RouterCall::Notice(Notice::Changed("Edit tag Shared costs".into())),
                RouterCall::CloseDialog(Some(TagsOutcome {
                    change: TagChange::Saved,
                    id: SHARED,
                    name: "Shared costs".into(),
                }))
            ]
        );
    }

    #[test]
    fn an_edit_reactivates_an_inactive_tag() {
        let (ports, shared) = sample();
        let mut form =
            TagFormPresenter::edit(shared, BALI, DialogKeys::default()).expect("a sample Tag");
        assert!(
            !form
                .view_model()
                .active
                .is_some_and(|active| active.checked)
        );

        send(&mut form, events![TagFormEvent::ToggleActive]);
        confirm(&mut form);

        assert!(
            ports
                .borrow()
                .tags
                .tag(BALI)
                .is_some_and(|tag| tag.is_active)
        );
    }

    #[test]
    fn a_tag_gone_under_the_dialog_is_refused_and_cancel_closes() {
        let (ports, shared) = sample();
        let mut form =
            TagFormPresenter::edit(shared, SHARED, DialogKeys::default()).expect("a sample Tag");
        ports.borrow_mut().tags.tags.retain(|tag| tag.id != SHARED);

        assert_eq!(confirm(&mut form), []);
        assert_eq!(
            form.view_model().refusal.as_deref(),
            Some("This tag has since been removed.")
        );
        assert_eq!(
            send(&mut form, events![TagFormEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
    }

    #[test]
    fn the_legend_reads_the_dialog_keys_and_only_edit_offers_active() {
        let (_, shared) = sample();
        let legend = |form: TagFormPresenter| {
            form.view_model()
                .hints
                .into_iter()
                .map(|hint| format!("{} {}", hint.chord, hint.action))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            legend(TagFormPresenter::add(shared.clone(), dialog_keys())),
            [
                "esc cancel",
                "enter confirm",
                "tab next field",
                "\u{2190}/\u{2192} colour"
            ]
        );
        let edit = TagFormPresenter::edit(shared, SHARED, dialog_keys()).expect("a sample Tag");
        assert_eq!(
            legend(edit).last().map(String::as_str),
            Some("space toggle active")
        );
    }
}
