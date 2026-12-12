//! The Add unit and Edit unit Dialogs: one form, Edit pre-filled from the row.
//!
//! The Source select opens with None (priced by hand), a new Unit's default, then offers only the
//! sources able to price the chosen Type, so changing Type re-filters it and falls back to None
//! when the chosen source no longer fits. Add starts Precision on the Type's and follows Type until
//! a Precision is typed; Edit never re-defaults it. A Unit with no source has no Symbol to fill, so
//! that field is hidden and `Tab` skips it; it keeps its Quoted in, the Unit Set price states its
//! price in. The options are copied when the Dialog opens, as the Dialog is modal and nothing
//! changes them under it.

use std::rc::Rc;

use lib_core::{Clock, PriceSourceId, UnitId, UnitKind};
use lib_locale::Label as _;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::select::{AnySelect, Select, SelectEvent, SelectOutcome};
use lib_viper::text_field::{TextField, digit};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectList, SelectView, TextFieldView};

use super::{UnitChange, UnitsOutcome, cycle, unique_label, uses_text};
use crate::interactor::{AddUnit, EditUnit};
use crate::protocols::{SharedPorts, UnitPricing};
use crate::{Error, Precision, PrecisionStep, PriceLink, UnitUse, msg};

/// The form's fields, in `Tab` order: the mockup's reading order, Code and Type, Name and
/// Precision, then the PRICE SOURCE group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnitField {
    #[default]
    Code,
    Type,
    Name,
    Precision,
    Source,
    Symbol,
    Quote,
}

impl UnitField {
    const ORDER: [Self; 7] = [
        Self::Code,
        Self::Type,
        Self::Name,
        Self::Precision,
        Self::Source,
        Self::Symbol,
        Self::Quote,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitFormEvent {
    /// A Dialog command or typed key, as the Desktop sends them. What it means is the focused
    /// field's: `select` confirms a valid form off a select and opens and commits a select's list
    /// on one, and `submit` only confirms; `Space` and the arrows open and step a select; typing
    /// edits a text field and goes nowhere on a select; the field keys move focus, skipping hidden
    /// fields, wrapping and closing an open list.
    Input(DialogInput),
    /// A click on one of the Precision field's arrows: focuses it and steps it a place.
    StepPrecision(PrecisionStep),
    /// A select's value, closing its list: the TUI's step of a closed select, until it moves onto
    /// `Input` in its redesign (#805). A value the select doesn't offer is ignored.
    Kind(UnitKind),
    /// `None` chooses no source.
    Source(Option<PriceSourceId>),
    Quote(UnitId),
    /// A click on a select (Type, Source or Quoted in): on its field, which focuses it and opens or
    /// closes its list, on a row of its open list, or outside that list. A hidden field can't take
    /// focus.
    Select(UnitField, SelectEvent),
    /// `Tab`/`Shift-Tab`, skipping hidden fields and wrapping: the TUI's, which reads its own keys
    /// until its redesign (#805).
    NextField,
    PrevField,
    /// A click on a field, which commits an open list's highlight. A hidden field can't take
    /// focus.
    Focus(UnitField),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitFormViewModel {
    pub frame: DialogFrame,
    pub code: TextFieldView,
    pub kind: SelectView<UnitKind>,
    pub name: TextFieldView,
    /// The decimal places, as typed: valid only as a whole number from 0 to 18.
    pub precision: TextFieldView,
    pub precision_help: String,
    /// The PRICE SOURCE group's heading.
    pub source_group: String,
    /// `None` is the option for no source.
    pub source: SelectView<Option<PriceSourceId>>,
    pub source_help: String,
    /// The Symbol, hidden for a Unit with no source.
    pub symbol: Option<TextFieldView>,
    /// `CoinGecko's id for this unit.`
    pub symbol_help: Option<String>,
    /// Quoted in, shown with or without a source.
    pub quote: SelectView<UnitId>,
    /// The Test price button's label, shown beside a fetching source.
    pub test_price: Option<String>,
    /// The fields on screen, in `Tab` order.
    pub fields: Vec<UnitField>,
    /// The focused select's list: open, and its highlight. Closed on a text field.
    pub list: SelectList,
    /// What names the Unit, for Edit: `Used by 2 accounts, 1 budget.`; `None` for Add.
    pub usage: Option<String>,
    /// Why the last confirm was refused.
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

/// A Price Source as the Source select offers it, or None, the first option.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceOption {
    choice: SourceChoice,
    /// What a link names it by ([`crate::PricingSource::link_key`]); `None` for None, which
    /// leaves the Unit with no link.
    key: Option<String>,
    label: String,
    kinds: Vec<UnitKind>,
}

/// What a Source option is: one of four states, not flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceChoice {
    /// The option for no source.
    None,
    /// A source the edited Unit's link names that this device lacks: kept, marked, as the
    /// current choice, so saving never rewrites the link. Holds the one id the Select matches on.
    NotOnDevice(PriceSourceId),
    /// A Custom source with no request: priced by hand, with no Symbol to ask for.
    ByHand(PriceSourceId),
    /// A source with a request to ask a Symbol of.
    Fetched(PriceSourceId),
}

impl SourceChoice {
    /// The Select's value for this option.
    fn id(self) -> Option<PriceSourceId> {
        match self {
            Self::None => None,
            Self::NotOnDevice(id) | Self::ByHand(id) | Self::Fetched(id) => Some(id),
        }
    }

    /// Whether a Unit on it is priced by hand: None, and a request-less source.
    fn by_hand(self) -> bool {
        matches!(self, Self::None | Self::ByHand(_))
    }
}

pub struct UnitFormPresenter {
    ports: SharedPorts,
    /// The sources on this device, which a link must name.
    pricing: Rc<dyn UnitPricing>,
    clock: Clock,
    keys: DialogKeys,
    /// The Unit an Edit rewrites; `None` for Add.
    editing: Option<UnitId>,
    code: TextField,
    name: TextField,
    kind: Select<UnitKind>,
    /// The Precision as typed, so a half-typed one shows as it is: digits only.
    precision: TextField,
    /// Whether a person has typed a Precision, which stops Add following Type.
    precision_typed: bool,
    /// Offers None, then only the sources able to price the chosen Type.
    source: Select<Option<PriceSourceId>>,
    symbol: TextField,
    quote: Select<UnitId>,
    focused: UnitField,
    sources: Vec<SourceOption>,
    /// What names the Unit being edited, read when the Dialog opens.
    usage: Option<UnitUse>,
    refusal: Option<String>,
}

impl UnitFormPresenter {
    /// An empty Add unit form: the first Kind, with no source, quoted in the base Unit.
    /// `keys` are the Dialog keymap's chords, which its hints show.
    pub fn add(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        keys: DialogKeys,
    ) -> Self {
        let mut form = Self::blank(ports, pricing, clock, keys);
        if let Some(base) = form.base() {
            form.quote.choose_value(&base);
        }
        form
    }

    /// The Edit unit form pre-filled from Unit `id`, or `None` when it is gone. Its source isn't
    /// re-filtered: a stored link whose source can't price the stored Kind stays as it was until
    /// Type changes, so opening and saving never rewrites it.
    pub fn edit(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        id: UnitId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let unit = ports.borrow().units().unit(id)?;
        let mut form = Self::blank(ports, pricing, clock, keys);
        if let Some(quote) = Some(unit.quote)
            .filter(|quote| form.quote.options().iter().any(|c| c.value == *quote))
            .or_else(|| form.base())
        {
            form.quote.choose_value(&quote);
        }
        form.editing = Some(id);
        form.code.set_text(unit.code);
        form.name.set_text(unit.name);
        form.kind.choose_value(&unit.kind);
        form.precision.set_text(unit.precision.to_string());
        let chosen = match &unit.link {
            None => None,
            Some(link) => form
                .pricing
                .linked(link)
                .map(|source| Some(source.id))
                // A link to a source this device lacks keeps its name, marked, as the current
                // choice, an option of its own offered for every Kind (`GLOSSARY.md`'s not on
                // this device).
                .unwrap_or_else(|| {
                    let id = PriceSourceId::new();
                    form.sources.push(SourceOption {
                        choice: SourceChoice::NotOnDevice(id),
                        label: msg::units_source_not_on_device(&link.source),
                        key: Some(link.source.clone()),
                        kinds: UnitKind::all().to_vec(),
                    });
                    Some(id)
                }),
        };
        // Built anew rather than chosen, so a stored source that can't price the Kind shows.
        form.source = Select::new(form.source_options(unit.kind), Some(chosen));
        form.symbol
            .set_text(unit.link.map(|link| link.symbol).unwrap_or_default());
        form.usage = Some(form.ports.borrow().usage().unit_usage(id));
        Some(form)
    }

    fn blank(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        keys: DialogKeys,
    ) -> Self {
        let (sources, quotes) = {
            let ports = ports.borrow();
            let none = msg::units_source_none();
            // None is labelled first so a Custom source named the same takes the suffix.
            let mut seen = vec![none.clone()];
            let sources = std::iter::once(SourceOption {
                choice: SourceChoice::None,
                key: None,
                label: none,
                kinds: UnitKind::all().to_vec(),
            })
            .chain(pricing.sources().iter().map(|source| {
                SourceOption {
                    choice: if source.has_request() {
                        SourceChoice::Fetched(source.id)
                    } else {
                        SourceChoice::ByHand(source.id)
                    },
                    key: Some(source.link_key.clone()),
                    label: unique_label(&source.name, &mut seen),
                    kinds: UnitKind::all()
                        .iter()
                        .copied()
                        .filter(|kind| source.prices(*kind))
                        .collect(),
                }
            }))
            .collect();
            let base = ports.base_unit().base_unit();
            let mut seen = Vec::new();
            let quotes = ports
                .units()
                .units()
                .iter()
                .map(|unit| {
                    let label = if unit.id == base {
                        msg::units_quote_base(&unit.code)
                    } else {
                        unit.code.clone()
                    };
                    Choice {
                        value: unit.id,
                        label: unique_label(&label, &mut seen),
                    }
                })
                .collect();
            (sources, quotes)
        };
        let kinds = UnitKind::all()
            .iter()
            .map(|kind| Choice {
                value: *kind,
                label: kind.label(),
            })
            .collect();
        let mut form = Self {
            ports,
            pricing,
            clock,
            keys,
            editing: None,
            code: TextField::single_line("").transforming(str::to_uppercase),
            name: TextField::single_line(""),
            kind: Select::new(kinds, Some(UnitKind::default())),
            precision: TextField::single_line(Precision::of_kind(UnitKind::default()).to_string())
                .accepting(digit),
            precision_typed: false,
            source: Select::new(Vec::new(), Some(None)),
            symbol: TextField::single_line(""),
            quote: Select::new(quotes, None),
            focused: UnitField::default(),
            sources,
            usage: None,
            refusal: None,
        };
        form.source = Select::new(form.source_options(form.kind()), Some(None));
        form
    }

    /// The Unit a new link is quoted in: the base Unit, or the first while the base is gone.
    fn base(&self) -> Option<UnitId> {
        let base = self.ports.borrow().base_unit().base_unit();
        let quotes = self.quote.options();
        quotes
            .iter()
            .find(|choice| choice.value == base)
            .or(quotes.first())
            .map(|choice| choice.value)
    }
}

impl Presenter for UnitFormPresenter {
    type Event = UnitFormEvent;
    type ViewModel = UnitFormViewModel;
    type Router<'r> = dyn DialogRouter<UnitsOutcome> + 'r;

    fn handle(&mut self, event: UnitFormEvent, router: &mut Self::Router<'_>) {
        match event {
            UnitFormEvent::Input(input) => self.input(input, router),
            UnitFormEvent::Select(field, event) => self.select_event(field, event),
            UnitFormEvent::StepPrecision(step) => {
                self.focus(UnitField::Precision);
                self.step_precision(step);
            }
            UnitFormEvent::Kind(kind) => {
                let outcome = self.kind.choose_value(&kind);
                self.changed(UnitField::Type, outcome);
            }
            UnitFormEvent::Source(id) => {
                let outcome = self.source.choose_value(&id);
                self.changed(UnitField::Source, outcome);
            }
            UnitFormEvent::Quote(id) => {
                self.quote.choose_value(&id);
            }
            UnitFormEvent::NextField | UnitFormEvent::PrevField => {
                self.cycle_focus(event == UnitFormEvent::PrevField);
            }
            UnitFormEvent::Focus(field) => self.focus(field),
            UnitFormEvent::Confirm => self.save(router),
            UnitFormEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> UnitFormViewModel {
        let fetching = self.fetching();
        let (title, submit) = match self.editing {
            Some(_) => (
                msg::units_edit_title(self.code.text()),
                msg::units_edit_submit(),
            ),
            None => (msg::units_add_title(), msg::units_add_submit()),
        };
        UnitFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.is_valid(),
                destructive: false,
                hints: super::form_hints(),
            },
            hints: super::status_legend(&self.keys, &super::form_hints()),
            code: self.code_view(),
            kind: self.kind.view(
                lib_locale::msg::column_type(),
                self.focused == UnitField::Type,
            ),
            name: self.name_view(),
            precision: self.precision_view(),
            precision_help: msg::units_precision_help(),
            source_group: msg::units_group_source(),
            source: self
                .source
                .view(msg::units_field_source(), self.focused == UnitField::Source),
            source_help: msg::units_source_help(),
            symbol: self.symbol_view(),
            symbol_help: fetching.then(|| msg::units_symbol_help(self.source_label())),
            quote: self
                .quote
                .view(msg::units_field_quote(), self.focused == UnitField::Quote),
            // A source not on this device has nothing to test with.
            test_price: (fetching
                && !self
                    .chosen_source()
                    .is_some_and(|source| matches!(source.choice, SourceChoice::NotOnDevice(_))))
            .then(msg::units_test_price),
            list: self
                .focused_select()
                .map(AnySelect::list)
                .unwrap_or_default(),
            fields: UnitField::ORDER
                .into_iter()
                .filter(|field| self.shows(*field))
                .collect(),
            usage: self.usage.map(|uses| {
                if uses.is_used() {
                    msg::units_edit_usage(&uses_text(uses))
                } else {
                    msg::units_edit_usage_none()
                }
            }),
            refusal: self.refusal.clone(),
        }
    }
}

impl DialogPresenter for UnitFormPresenter {
    type Outcome = UnitsOutcome;

    fn input_event(input: DialogInput) -> UnitFormEvent {
        UnitFormEvent::Input(input)
    }

    fn confirm_event() -> UnitFormEvent {
        UnitFormEvent::Confirm
    }

    fn cancel_event() -> UnitFormEvent {
        UnitFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.is_valid()
    }

    fn focused_select(&self) -> Option<&dyn AnySelect> {
        self.select(self.focused)
    }

    /// The focused select, checking first that no other is open: the hook relies on the open
    /// select being the focused one.
    fn focused_select_mut(&mut self) -> Option<&mut dyn AnySelect> {
        debug_assert!(
            UnitField::ORDER
                .into_iter()
                .filter(|field| *field != self.focused)
                .all(|field| !self.select(field).is_some_and(AnySelect::is_open)),
            "only the focused select is open"
        );
        self.select_mut(self.focused)
    }

    /// The focused field, when it is a text field the form shows.
    fn text_field(&self) -> Option<TextFieldView> {
        match self.focused {
            UnitField::Code => Some(self.code_view()),
            UnitField::Name => Some(self.name_view()),
            UnitField::Precision => Some(self.precision_view()),
            UnitField::Symbol => self.symbol_view(),
            UnitField::Type | UnitField::Source | UnitField::Quote => None,
        }
    }
}

impl UnitFormPresenter {
    fn code_view(&self) -> TextFieldView {
        self.code.view(
            lib_locale::msg::column_code(),
            msg::units_code_placeholder(),
            self.focused == UnitField::Code,
        )
    }

    fn name_view(&self) -> TextFieldView {
        self.name.view(
            lib_locale::msg::column_name(),
            msg::units_name_placeholder(),
            self.focused == UnitField::Name,
        )
    }

    fn precision_view(&self) -> TextFieldView {
        self.precision.view(
            msg::units_field_precision(),
            msg::units_precision_placeholder(&Precision::MAX.to_string()),
            self.focused == UnitField::Precision,
        )
    }

    /// The symbol, shown only for a Unit whose price is fetched.
    fn symbol_view(&self) -> Option<TextFieldView> {
        self.fetching().then(|| {
            self.symbol.view(
                msg::units_field_symbol(),
                msg::units_symbol_placeholder(),
                self.focused == UnitField::Symbol,
            )
        })
    }

    /// Reads `input` for the focused field, as the Desktop sends it.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<UnitsOutcome>) {
        let on_select = matches!(
            self.focused,
            UnitField::Type | UnitField::Source | UnitField::Quote
        );
        match input {
            DialogInput::NextField | DialogInput::PreviousField => {
                self.cycle_focus(input == DialogInput::PreviousField);
            }
            DialogInput::Submit => self.save(router),
            // A select swallows typing, so it never reaches a text field.
            _ if on_select => {
                let field = self.focused;
                if let Some(outcome) = self.select_mut(field).map(|select| select.input(input)) {
                    self.changed(field, outcome);
                }
            }
            DialogInput::Select => self.save(router),
            // `↑` and `↓` step the Precision, as its arrows do.
            DialogInput::SelectPrevious if self.focused == UnitField::Precision => {
                self.step_precision(PrecisionStep::Up);
            }
            DialogInput::SelectNext if self.focused == UnitField::Precision => {
                self.step_precision(PrecisionStep::Down);
            }
            input => {
                let DialogInput::Text(edit) = input else {
                    return;
                };
                if let Some(text) = self.text_mut() {
                    text.edit(edit);
                }
                self.typed();
            }
        }
    }

    /// The focused text field's text.
    fn text_mut(&mut self) -> Option<&mut TextField> {
        match self.focused {
            UnitField::Code => Some(&mut self.code),
            UnitField::Name => Some(&mut self.name),
            UnitField::Precision => Some(&mut self.precision),
            UnitField::Symbol => Some(&mut self.symbol),
            UnitField::Type | UnitField::Source | UnitField::Quote => None,
        }
    }

    /// A typed Precision stops Add following Type, as its event does.
    fn typed(&mut self) {
        if self.focused == UnitField::Precision {
            self.precision_typed = true;
        }
    }

    /// Steps the Precision a place, from the Type's when what is typed is no number. A stepped
    /// Precision is a chosen one, so Add stops following Type, as it does for a typed one.
    fn step_precision(&mut self, step: PrecisionStep) {
        let stepped = Precision::step(self.precision.text(), step, Precision::of_kind(self.kind()));
        self.precision.set_text(stepped.to_string());
        self.precision_typed = true;
    }

    fn kind(&self) -> UnitKind {
        self.kind.chosen().copied().unwrap_or_default()
    }

    /// The select `field` is, as the view model's list reads it: `None` for a text field.
    fn select(&self, field: UnitField) -> Option<&dyn AnySelect> {
        match field {
            UnitField::Type => Some(&self.kind),
            UnitField::Source => Some(&self.source),
            UnitField::Quote => Some(&self.quote),
            UnitField::Code | UnitField::Name | UnitField::Precision | UnitField::Symbol => None,
        }
    }

    /// The select `field` is, as `Input` and `Select` reach it: `None` for a text field.
    fn select_mut(&mut self, field: UnitField) -> Option<&mut dyn AnySelect> {
        match field {
            UnitField::Type => Some(&mut self.kind),
            UnitField::Source => Some(&mut self.source),
            UnitField::Quote => Some(&mut self.quote),
            UnitField::Code | UnitField::Name | UnitField::Precision | UnitField::Symbol => None,
        }
    }

    /// A click on `field`'s select. One on its field moves focus there first, committing the
    /// select losing it. A hidden field can't take focus.
    fn select_event(&mut self, field: UnitField, event: SelectEvent) {
        if !self.shows(field) {
            return;
        }
        if event == SelectEvent::Toggle {
            self.focus(field);
        }
        if let Some(outcome) = self.select_mut(field).map(|select| select.event(event)) {
            self.changed(field, outcome);
        }
    }

    /// Focus moves to `field`, committing the select losing it. A hidden field can't take focus.
    fn focus(&mut self, field: UnitField) {
        if !self.shows(field) || field == self.focused {
            return;
        }
        self.leave_field();
        if self.shows(field) {
            self.focused = field;
        }
    }

    /// `Tab` or `Shift-Tab`, skipping hidden fields and wrapping, committing the select left.
    fn cycle_focus(&mut self, backward: bool) {
        self.leave_field();
        self.focused = cycle(&UnitField::ORDER, self.focused, backward, |field| {
            self.shows(field)
        });
    }

    /// Focus leaves the focused select, routing what that did to its side effects.
    fn leave_field(&mut self) {
        let field = self.focused;
        let outcome = self.leave_focused();
        self.changed(field, outcome);
    }

    /// The side effects of `field`'s select changing: a new Type re-defaults an Add's untyped
    /// Precision and re-filters Source, falling back to None, and either may hide the focused
    /// field.
    fn changed(&mut self, field: UnitField, outcome: SelectOutcome) {
        if outcome != SelectOutcome::Changed {
            return;
        }
        if field == UnitField::Type {
            let kind = self.kind();
            if self.editing.is_none() && !self.precision_typed {
                self.precision
                    .set_text(Precision::of_kind(kind).to_string());
            }
            if !self.source.set_options(self.source_options(kind)) {
                self.source.choose_value(&None);
            }
        }
        if !self.shows(self.focused) {
            self.focused = UnitField::Source;
        }
    }

    /// The Source select's options for `kind`: None, then the sources able to price it.
    fn source_options(&self, kind: UnitKind) -> Vec<Choice<Option<PriceSourceId>>> {
        self.sources
            .iter()
            .filter(|source| source.kinds.contains(&kind))
            .map(|source| Choice {
                value: source.choice.id(),
                label: source.label.clone(),
            })
            .collect()
    }

    fn source_label(&self) -> &str {
        self.sources
            .iter()
            .find(|source| Some(&source.choice.id()) == self.source.chosen())
            .map_or("", |source| source.label.as_str())
    }

    /// Whether a source is chosen: anything but None.
    fn has_source(&self) -> bool {
        self.source.chosen().is_some_and(Option::is_some)
    }

    /// The chosen source, as the Source select offers it.
    fn chosen_source(&self) -> Option<&SourceOption> {
        self.sources
            .iter()
            .find(|source| Some(&source.choice.id()) == self.source.chosen())
    }

    /// Whether the chosen source has a request to ask a Symbol of: not None, and not a Custom
    /// source with no request.
    fn fetching(&self) -> bool {
        self.chosen_source()
            .is_some_and(|source| !source.choice.by_hand())
    }

    /// Whether `field` is on screen: None and a request-less source hide the Symbol.
    fn shows(&self, field: UnitField) -> bool {
        self.fetching() || field != UnitField::Symbol
    }

    /// Code, Name and a Precision in range are required, and a source needs a Unit to quote in.
    /// Type always has a value, so it never blocks.
    fn is_valid(&self) -> bool {
        !self.code.text().trim().is_empty()
            && !self.name.text().trim().is_empty()
            && Precision::parse(self.precision.text()).is_some()
            && (!self.has_source() || self.quote.chosen().is_some())
    }

    /// The quote Unit the form describes for Unit `id`: with no Units at all to choose from, which
    /// only a Unit with no source can save with, the Unit is quoted in itself.
    fn quote(&self, id: UnitId) -> UnitId {
        self.quote.chosen().copied().unwrap_or(id)
    }

    /// The link the form describes; `None` for None, which keeps no Symbol.
    fn link(&self) -> Option<PriceLink> {
        let source = self.chosen_source()?.key.clone()?;
        Some(PriceLink {
            source,
            symbol: if self.fetching() {
                self.symbol.text().trim().to_string()
            } else {
                String::new()
            },
        })
    }

    fn save(&mut self, router: &mut dyn DialogRouter<UnitsOutcome>) {
        let Some(precision) = Precision::parse(self.precision.text()).filter(|_| self.is_valid())
        else {
            return;
        };
        let id = self.editing.unwrap_or_else(UnitId::new);
        let (code, name, kind, quote, link) = (
            self.code.text().to_string(),
            self.name.text().to_string(),
            self.kind(),
            self.quote(id),
            self.link(),
        );
        let saved = {
            let mut ports = self.ports.borrow_mut();
            let ports = ports.split_mut();
            match self.editing {
                None => AddUnit {
                    id,
                    code,
                    name,
                    kind,
                    precision,
                    quote,
                    link,
                    created_on: self.clock.now().date_utc(),
                }
                .run(ports.units, &*self.pricing)
                .map_err(refusal_text),
                Some(_) => EditUnit {
                    id,
                    code,
                    name,
                    kind,
                    precision,
                    quote,
                    link,
                }
                .run(ports.units, &*self.pricing)
                .map_err(refusal_text),
            }
        };
        match saved {
            Ok(unit) => {
                self.refusal = None;
                router.close(Some(UnitsOutcome::Unit {
                    change: UnitChange::Saved,
                    code: unit.code,
                }));
            }
            Err(text) => self.refusal = Some(text),
        }
    }
}

/// The Message for an Add or Edit unit refusal. Add never returns `UnitGone`, but the Message is the
/// same either way, so both share this.
fn refusal_text(refusal: Error) -> String {
    match refusal {
        Error::UnitGone => msg::units_refusal_unit_gone(),
        Error::PriceSourceGone => msg::units_refusal_price_source_gone(),
        Error::QuoteGone => msg::units_refusal_quote_gone(),
        refusal => {
            debug_assert!(false, "AddUnit and EditUnit don't return {refusal:?}");
            msg::units_refusal_unit_gone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{hints, pairs, sourced};
    use super::*;
    use crate::fake::{RecordingRouter, RouterCall};
    use lib_core::PriceSourceId;

    /// The built-ins' ids, as `lib-prices` fixes them: the Source select's values.
    const COINGECKO: PriceSourceId = PriceSourceId::seed(1);
    const FRANKFURTER: PriceSourceId = PriceSourceId::seed(3);
    use lib_viper::text_field::TextEdit;

    fn send(form: &mut UnitFormPresenter, events: Vec<UnitFormEvent>) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    /// `field` focused, what it holds selected and deleted, and `text` typed in its place.
    fn typed_into(field: UnitField, text: &str) -> Vec<UnitFormEvent> {
        std::iter::once(UnitFormEvent::Focus(field))
            .chain(
                lib_viper::retyped(text).map(|edit| UnitFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    fn form_day() -> lib_core::Date {
        lib_core::Date::ymd(2026, 9, 19)
    }

    fn form_clock() -> Clock {
        Clock::fixed(form_day())
    }

    fn source_labels(form: &UnitFormPresenter) -> Vec<String> {
        form.view_model()
            .source
            .options
            .into_iter()
            .map(|choice| choice.label)
            .collect()
    }

    /// The label of the Source select's chosen option.
    fn chosen_source(view: &UnitFormViewModel) -> Option<String> {
        view.source
            .options
            .iter()
            .find(|choice| Some(choice.value) == view.source.chosen)
            .map(|choice| choice.label.clone())
    }

    #[test]
    fn a_new_form_has_no_source_quoted_in_the_base_unit_and_hides_the_symbol() {
        let (_, ports, sources) = sourced();
        let form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let view = form.view_model();

        assert_eq!(view.frame.title, "Add unit");
        assert_eq!(view.source.options[0].label, "None (priced by hand)");
        assert_eq!(view.source.chosen, Some(view.source.options[0].value));
        assert_eq!(view.symbol, None);
        assert_eq!(view.symbol_help, None);
        assert_eq!(view.test_price, None);
        assert_eq!(view.quote.chosen, Some(UnitId::SEED_AUD), "the quote stays");
        assert_eq!(
            view.fields,
            [
                UnitField::Code,
                UnitField::Type,
                UnitField::Name,
                UnitField::Precision,
                UnitField::Source,
                UnitField::Quote
            ]
        );
        assert!(!view.frame.can_confirm, "Code and Name are required");
    }

    #[test]
    fn choosing_a_request_less_source_hides_the_symbol() {
        let (_, ports, sources) = sourced();
        let hand = crate::fake::request_less_source("By hand");
        sources.add_source(hand.clone());
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Kind(UnitKind::Crypto),
                UnitFormEvent::Source(Some(COINGECKO)),
            ],
        );
        assert!(form.view_model().symbol.is_some());

        send(&mut form, vec![UnitFormEvent::Source(Some(hand.id))]);
        let view = form.view_model();
        assert_eq!(view.symbol, None);
        assert_eq!(view.symbol_help, None);
        assert_eq!(view.test_price, None);
        assert!(!view.fields.contains(&UnitField::Symbol));
        assert_eq!(
            view.source.chosen,
            Some(Some(hand.id)),
            "the source stays chosen"
        );
    }

    #[test]
    fn choosing_a_source_shows_the_symbol_and_choosing_none_again_hides_it() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Kind(UnitKind::Crypto),
                UnitFormEvent::Source(Some(COINGECKO)),
            ],
        );
        let view = form.view_model();
        assert_eq!(
            view.symbol.map(|symbol| symbol.label).as_deref(),
            Some("Symbol")
        );
        assert!(view.fields.contains(&UnitField::Symbol));

        let none = view.source.options[0].value;
        send(&mut form, vec![UnitFormEvent::Source(none)]);
        let view = form.view_model();
        assert_eq!(
            chosen_source(&view).as_deref(),
            Some("None (priced by hand)")
        );
        assert_eq!(view.symbol, None);
        assert!(!view.fields.contains(&UnitField::Symbol));
        assert!(view.fields.contains(&UnitField::Quote));
    }

    #[test]
    fn its_text_field_follows_the_focus_to_the_symbol_once_it_shows() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let label = |form: &UnitFormPresenter| form.text_field().map(|field| field.label);

        assert_eq!(label(&form).as_deref(), Some("Code"));
        send(&mut form, vec![UnitFormEvent::Focus(UnitField::Type)]);
        assert_eq!(label(&form), None, "the Type is a select");
        send(&mut form, vec![UnitFormEvent::Focus(UnitField::Precision)]);
        let field = form.text_field().expect("the precision is focused");
        assert_eq!(field.label, "Precision");
        assert!(field.focused);

        send(
            &mut form,
            vec![
                UnitFormEvent::Kind(UnitKind::Crypto),
                UnitFormEvent::Source(Some(COINGECKO)),
                UnitFormEvent::Focus(UnitField::Symbol),
            ],
        );
        assert_eq!(label(&form).as_deref(), Some("Symbol"));
    }

    #[test]
    fn the_source_list_holds_only_sources_that_price_the_kind() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());

        send(&mut form, vec![UnitFormEvent::Kind(UnitKind::Crypto)]);
        assert_eq!(source_labels(&form), ["None (priced by hand)", "CoinGecko"]);
        send(&mut form, vec![UnitFormEvent::Kind(UnitKind::Currency)]);
        assert_eq!(
            source_labels(&form),
            ["None (priced by hand)", "Frankfurter"]
        );
        send(&mut form, vec![UnitFormEvent::Source(Some(COINGECKO))]);
        assert_eq!(
            chosen_source(&form.view_model()).as_deref(),
            Some("None (priced by hand)"),
            "a source that can't price the Kind is not taken"
        );
    }

    #[test]
    fn a_fetching_source_shows_symbol_and_changing_type_falls_back_to_none() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Kind(UnitKind::Crypto),
                UnitFormEvent::Source(Some(COINGECKO)),
                UnitFormEvent::Focus(UnitField::Symbol),
            ],
        );
        let view = form.view_model();
        assert_eq!(
            view.symbol_help.as_deref(),
            Some("CoinGecko's id for this unit.")
        );
        assert_eq!(view.quote.chosen, Some(UnitId::SEED_AUD));
        assert_eq!(view.quote.options[0].label, "AUD (base unit)");

        send(&mut form, vec![UnitFormEvent::Kind(UnitKind::Equity)]);

        let view = form.view_model();
        assert_eq!(
            chosen_source(&view).as_deref(),
            Some("None (priced by hand)")
        );
        assert_eq!(view.symbol, None);
        assert!(
            view.source.focused,
            "focus leaves the hidden Symbol for Source"
        );
        assert!(source_labels(&form).contains(&"Yahoo Finance".to_string()));
    }

    #[test]
    fn tab_skips_the_symbol_none_hides_and_wraps() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(&mut form, vec![UnitFormEvent::Focus(UnitField::Symbol)]);
        assert!(
            form.view_model().code.focused,
            "a hidden field can't take focus"
        );

        send(
            &mut form,
            vec![
                UnitFormEvent::Focus(UnitField::Source),
                UnitFormEvent::NextField,
            ],
        );
        assert!(
            form.view_model().quote.focused,
            "the hidden Symbol is skipped"
        );
        send(&mut form, vec![UnitFormEvent::NextField]);
        assert!(form.view_model().code.focused);
        send(&mut form, vec![UnitFormEvent::PrevField]);
        assert!(form.view_model().quote.focused);
    }

    #[test]
    fn adding_a_unit_saves_its_link_and_closes_with_its_code() {
        let (ports, shared, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default());

        let calls = send(
            &mut form,
            [
                typed_into(UnitField::Code, "ETH"),
                typed_into(UnitField::Name, "Ethereum"),
                vec![UnitFormEvent::Kind(UnitKind::Crypto)],
                vec![UnitFormEvent::Source(Some(COINGECKO))],
                typed_into(UnitField::Symbol, " ethereum "),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                change: UnitChange::Saved,
                code: "ETH".into()
            }))]
        );
        let ports = ports.borrow();
        let added = ports.units.units.last().expect("ETH was added");
        assert_eq!(
            (added.quote, &added.link),
            (
                UnitId::SEED_AUD,
                &Some(PriceLink {
                    source: "coingecko".into(),
                    symbol: "ethereum".into(),
                })
            )
        );
        assert_eq!(added.created_on, Some(form_day()));
    }

    #[test]
    fn an_invalid_form_does_not_confirm() {
        let (ports, shared, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default());

        let calls = send(
            &mut form,
            [
                typed_into(UnitField::Code, "ETH"),
                typed_into(UnitField::Name, "  "),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(calls, []);
        assert_eq!(ports.borrow().units.units.len(), 3);
    }

    #[test]
    fn editing_shows_the_real_usage_counts_and_adding_shows_none() {
        let (ports, shared, sources) = sourced();
        let form = UnitFormPresenter::edit(
            shared.clone(),
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .unwrap();
        assert_eq!(
            form.view_model().usage.as_deref(),
            Some("Nothing uses this unit yet.")
        );

        ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            UnitUse {
                accounts: 2,
                budgets: 1,
                ..UnitUse::default()
            },
        );
        let form = UnitFormPresenter::edit(
            shared.clone(),
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .unwrap();
        assert_eq!(
            form.view_model().usage.as_deref(),
            Some("Used by 2 accounts, 1 budget.")
        );
        assert_eq!(
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default())
                .view_model()
                .usage,
            None
        );
    }

    #[test]
    fn editing_prefills_the_row_keeps_an_unfitting_stored_source_and_saves_under_its_id() {
        let (ports, shared, sources) = sourced();
        ports.borrow_mut().units.units[1].kind = UnitKind::Currency;
        let mut form = UnitFormPresenter::edit(
            shared,
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .expect("BTC is seeded");
        let view = form.view_model();
        assert_eq!(view.frame.title, "Edit unit — BTC");
        assert_eq!(view.code.text, "BTC");
        assert_eq!(
            view.source.chosen,
            Some(Some(COINGECKO)),
            "opening doesn't rewrite the link"
        );

        let calls = send(
            &mut form,
            [
                typed_into(UnitField::Code, "XBT"),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(UnitsOutcome::Unit {
                change: UnitChange::Saved,
                code: "XBT".into()
            }))]
        );
        let edited = ports.borrow().units.units[1].clone();
        assert_eq!(
            (
                edited.code.as_str(),
                edited.link.map(|link| link.source).as_deref()
            ),
            ("XBT", Some("coingecko"))
        );
    }

    #[test]
    fn editing_a_unit_not_on_this_device_keeps_its_source_marked_as_the_choice_and_its_link() {
        let (ports, shared, sources) = sourced();
        if let Some(link) = &mut ports.borrow_mut().units.units[1].link {
            link.source = "Broker".into();
        }
        let mut form = UnitFormPresenter::edit(
            shared,
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .expect("BTC is seeded");
        let view = form.view_model();
        let chosen = view
            .source
            .options
            .iter()
            .find(|choice| Some(choice.value) == view.source.chosen)
            .expect("the missing source is the current choice");
        assert_eq!(chosen.label, "Broker · not on this device");
        assert!(view.symbol.is_some(), "its symbol and quote stay");
        assert_eq!(view.test_price, None, "nothing to test with");

        send(
            &mut form,
            [
                typed_into(UnitField::Name, "Bitcoin core"),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        let edited = ports.borrow().units.units[1].clone();
        assert_eq!(edited.name, "Bitcoin core");
        assert_eq!(
            edited.link.map(|link| link.source).as_deref(),
            Some("Broker"),
            "never rewritten"
        );
    }

    #[test]
    fn a_unit_or_source_removed_under_the_dialog_is_refused_as_text_and_it_stays_open() {
        let (ports, shared, sources) = sourced();
        let mut edit = UnitFormPresenter::edit(
            shared.clone(),
            sources.clone(),
            form_clock(),
            UnitId::SEED_VAS,
            DialogKeys::default(),
        )
        .unwrap();
        ports.borrow_mut().units.units.remove(2);
        assert_eq!(send(&mut edit, vec![UnitFormEvent::Confirm]), []);
        assert_eq!(
            edit.view_model().refusal.as_deref(),
            Some("This unit was removed while the dialog was open.")
        );

        let custom = crate::fake::custom_source("Broker", "https://broker.example");
        sources.add_source(custom.clone());
        let mut add =
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut add,
            [
                typed_into(UnitField::Code, "x"),
                typed_into(UnitField::Name, "x"),
                vec![UnitFormEvent::Source(Some(custom.id))],
            ]
            .concat(),
        );
        sources.remove_source("Broker");
        assert_eq!(send(&mut add, vec![UnitFormEvent::Confirm]), []);
        assert_eq!(
            add.view_model().refusal.as_deref(),
            Some("That price source was removed while the dialog was open.")
        );
    }

    #[test]
    fn a_fetching_source_needs_a_quote_unit_to_be_valid() {
        let (ports, shared, sources) = sourced();
        ports.borrow_mut().units.units.clear();
        let mut form =
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            [
                typed_into(UnitField::Code, "x"),
                typed_into(UnitField::Name, "x"),
                vec![UnitFormEvent::Kind(UnitKind::Currency)],
            ]
            .concat(),
        );
        assert!(
            form.view_model().frame.can_confirm,
            "a Unit with no source with no Unit to quote in is quoted in itself"
        );

        send(&mut form, vec![UnitFormEvent::Source(Some(FRANKFURTER))]);
        assert!(!form.view_model().frame.can_confirm);
    }

    #[test]
    fn a_quote_unit_removed_under_the_dialog_is_refused_as_text_and_nothing_is_written() {
        let (ports, shared, sources) = sourced();
        let mut add = UnitFormPresenter::add(
            shared.clone(),
            sources.clone(),
            form_clock(),
            DialogKeys::default(),
        );
        send(
            &mut add,
            [
                typed_into(UnitField::Code, "x"),
                typed_into(UnitField::Name, "x"),
            ]
            .concat(),
        );
        let mut edit = UnitFormPresenter::edit(
            shared,
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .unwrap();
        ports.borrow_mut().units.units.remove(0);
        let before = ports.borrow().clone();

        for form in [&mut add, &mut edit] {
            assert_eq!(send(form, vec![UnitFormEvent::Confirm]), []);
            assert_eq!(
                form.view_model().refusal.as_deref(),
                Some("The unit it's quoted in was removed while the dialog was open."),
                "AUD, the quote, is gone"
            );
        }
        assert_eq!(*ports.borrow(), before, "a refused save writes nothing");
    }

    #[test]
    fn the_first_unit_on_an_empty_ledger_is_quoted_in_itself() {
        let (ports, shared, sources) = sourced();
        ports.borrow_mut().units.units.clear();
        let mut form =
            UnitFormPresenter::add(shared, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            [
                typed_into(UnitField::Code, "x"),
                typed_into(UnitField::Name, "x"),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        let added = ports.borrow().units.units.clone();
        assert_eq!(added.len(), 1, "{:?}", form.view_model().refusal);
        assert_eq!(added[0].quote, added[0].id);
    }

    #[test]
    fn the_arrow_keys_and_arrows_step_the_precision_which_then_stops_following_the_type() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![UnitFormEvent::StepPrecision(PrecisionStep::Up)],
        );
        assert!(
            form.view_model().precision.focused,
            "an arrow focuses the field"
        );
        assert_eq!(form.view_model().precision.text, "3");

        send(
            &mut form,
            vec![
                UnitFormEvent::Input(DialogInput::SelectNext),
                UnitFormEvent::Input(DialogInput::SelectNext),
                UnitFormEvent::Kind(UnitKind::Crypto),
            ],
        );
        assert_eq!(
            form.view_model().precision.text,
            "1",
            "down twice, kept by Type"
        );
    }

    #[test]
    fn a_new_units_precision_follows_its_type_until_one_is_typed() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        assert_eq!(form.view_model().precision.text, "2", "Currency's");

        send(&mut form, vec![UnitFormEvent::Kind(UnitKind::Crypto)]);
        assert_eq!(form.view_model().precision.text, "8");

        send(
            &mut form,
            [
                typed_into(UnitField::Precision, "6"),
                vec![UnitFormEvent::Kind(UnitKind::Currency)],
            ]
            .concat(),
        );
        assert_eq!(
            form.view_model().precision.text,
            "6",
            "a typed Precision stays"
        );
    }

    #[test]
    fn editing_prefills_the_precision_and_a_type_change_keeps_it() {
        let (_, shared, sources) = sourced();
        let mut form = UnitFormPresenter::edit(
            shared,
            sources.clone(),
            form_clock(),
            UnitId::SEED_AUD,
            DialogKeys::default(),
        )
        .expect("AUD is seeded");
        assert_eq!(form.view_model().precision.text, "2");

        send(&mut form, vec![UnitFormEvent::Kind(UnitKind::Crypto)]);

        assert_eq!(form.view_model().precision.text, "2");
    }

    #[test]
    fn precision_sits_after_name_in_tab_order() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Focus(UnitField::Name),
                UnitFormEvent::NextField,
            ],
        );
        let view = form.view_model();
        assert!(view.precision.focused);
        assert_eq!(
            view.fields,
            [
                UnitField::Code,
                UnitField::Type,
                UnitField::Name,
                UnitField::Precision,
                UnitField::Source,
                UnitField::Quote
            ]
        );
    }

    #[test]
    fn a_precision_outside_0_to_18_does_not_confirm_and_one_inside_is_saved() {
        let (ports, shared, sources) = sourced();
        let mut form = UnitFormPresenter::edit(
            shared,
            sources.clone(),
            form_clock(),
            UnitId::SEED_BTC,
            DialogKeys::default(),
        )
        .expect("BTC is seeded");

        // The digit rule refuses the point of "2.5", leaving 25.
        for refused in ["", "19", "2.5"] {
            let calls = send(
                &mut form,
                [
                    typed_into(UnitField::Precision, refused),
                    vec![UnitFormEvent::Confirm],
                ]
                .concat(),
            );
            assert_eq!(calls, [], "{refused:?}");
            assert!(!form.view_model().frame.can_confirm, "{refused:?}");
        }
        send(
            &mut form,
            [
                typed_into(UnitField::Precision, "18"),
                vec![UnitFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(
            ports.borrow().units.units[1].precision,
            Precision::new(18).expect("in range")
        );
    }

    #[test]
    fn cancel_closes_with_no_outcome() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        assert_eq!(
            send(&mut form, vec![UnitFormEvent::Cancel]),
            [RouterCall::CloseDialog(None)]
        );
    }

    #[test]
    fn the_form_takes_next_field_choose_and_cancel() {
        let (_, ports, sources) = sourced();
        let view =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default())
                .view_model();

        assert_eq!(
            hints(&view.frame),
            pairs(&[
                ("next_field", "next field"),
                ("select_previous/select_next", "choose"),
                ("back", "cancel")
            ])
        );
    }

    #[test]
    fn dialog_input_types_into_the_focused_field_and_tab_leaving_a_select_closes_its_list() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Input(DialogInput::Text(TextEdit::Insert('a'))),
                UnitFormEvent::Input(DialogInput::Text(TextEdit::Insert('x'))),
                UnitFormEvent::Input(DialogInput::Text(TextEdit::Backspace)),
                UnitFormEvent::Input(DialogInput::NextField),
                UnitFormEvent::Input(DialogInput::Text(TextEdit::Insert(' '))),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.code.text, "A", "the code types upper case");
        assert!(
            view.kind.focused && view.list.is_open(),
            "Space opens Type's list"
        );

        send(
            &mut form,
            vec![UnitFormEvent::Input(DialogInput::NextField)],
        );
        let view = form.view_model();
        assert!(view.name.focused);
        assert!(!view.list.is_open(), "Tab off a select closes its list");
    }

    #[test]
    fn dialog_input_steps_an_open_list_and_select_commits_it_rather_than_confirming() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let before = form.view_model().kind.chosen;
        let calls = send(
            &mut form,
            vec![
                UnitFormEvent::Select(UnitField::Type, SelectEvent::Toggle),
                UnitFormEvent::Input(DialogInput::SelectNext),
                UnitFormEvent::Input(DialogInput::Select),
            ],
        );

        assert_eq!(calls, [], "Enter on an open list commits it");
        let view = form.view_model();
        assert!(!view.list.is_open());
        assert_ne!(view.kind.chosen, before);
    }

    #[test]
    fn a_click_on_a_select_focuses_it_and_a_row_click_picks_with_its_side_effects() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let crypto = UnitKind::all()
            .iter()
            .position(|kind| *kind == UnitKind::Crypto)
            .expect("Crypto is a Kind");
        send(
            &mut form,
            vec![UnitFormEvent::Select(UnitField::Type, SelectEvent::Toggle)],
        );
        let view = form.view_model();
        assert!(view.kind.focused && view.list.is_open());

        send(
            &mut form,
            vec![UnitFormEvent::Select(
                UnitField::Type,
                SelectEvent::Choose(crypto),
            )],
        );
        let view = form.view_model();
        assert_eq!(view.kind.chosen, Some(UnitKind::Crypto));
        assert!(!view.list.is_open());
        assert_eq!(view.precision.text, "8", "Precision follows Type");
        assert_eq!(source_labels(&form), ["None (priced by hand)", "CoinGecko"]);

        send(
            &mut form,
            vec![
                UnitFormEvent::Select(UnitField::Source, SelectEvent::Toggle),
                UnitFormEvent::Select(UnitField::Source, SelectEvent::Choose(1)),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.source.chosen, Some(Some(COINGECKO)));
        assert!(view.symbol.is_some(), "a source shows the Symbol");
    }

    #[test]
    fn a_hidden_field_takes_no_click_and_a_click_away_closes_without_picking() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(&mut form, vec![UnitFormEvent::Focus(UnitField::Symbol)]);
        assert!(form.view_model().code.focused, "None hides the Symbol");

        send(
            &mut form,
            vec![
                UnitFormEvent::Select(UnitField::Type, SelectEvent::Toggle),
                UnitFormEvent::Input(DialogInput::SelectNext),
                UnitFormEvent::Select(UnitField::Type, SelectEvent::Dismiss),
            ],
        );
        let view = form.view_model();
        assert!(!view.list.is_open());
        assert_eq!(view.kind.chosen, Some(UnitKind::default()));
    }

    #[test]
    fn leaving_an_open_type_list_commits_it_and_re_filters_the_source() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Select(UnitField::Type, SelectEvent::Toggle),
                UnitFormEvent::Input(DialogInput::SelectNext),
                UnitFormEvent::Focus(UnitField::Name),
            ],
        );

        let view = form.view_model();
        assert!(view.name.focused);
        assert_eq!(
            view.kind.chosen,
            Some(UnitKind::Crypto),
            "the highlight, Currency's next, was committed"
        );
        assert_eq!(view.precision.text, "8", "Precision follows Type");
        assert_eq!(source_labels(&form), ["None (priced by hand)", "CoinGecko"]);
    }

    #[test]
    fn esc_closes_whichever_select_is_open_and_j_k_step_it_meanwhile() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        send(
            &mut form,
            vec![
                UnitFormEvent::Kind(UnitKind::Crypto),
                UnitFormEvent::Source(Some(COINGECKO)),
                UnitFormEvent::Select(UnitField::Quote, SelectEvent::Toggle),
            ],
        );
        assert!(form.steps_list());

        assert!(form.close_open_select());
        assert!(!form.view_model().list.is_open());
        assert!(!form.steps_list());
    }

    #[test]
    fn precision_takes_only_digits_from_a_paste_and_typing() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let text = |edit| UnitFormEvent::Input(DialogInput::Text(edit));
        send(
            &mut form,
            vec![
                UnitFormEvent::Focus(UnitField::Precision),
                text(TextEdit::SelectAll),
                text(TextEdit::Paste("12a".into())),
                text(TextEdit::Insert('x')),
            ],
        );

        assert_eq!(form.view_model().precision.text, "12");
    }

    #[test]
    fn a_paste_and_a_selection_replace_reach_each_text_field_the_code_upper_case() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let text = |edit| UnitFormEvent::Input(DialogInput::Text(edit));
        send(
            &mut form,
            vec![
                text(TextEdit::Paste(" vas.ax\n".into())),
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Left { extend: true }),
                text(TextEdit::Paste("us".into())),
                UnitFormEvent::Focus(UnitField::Name),
                text(TextEdit::Paste("Vanguard Aus".into())),
                text(TextEdit::WordLeft { extend: true }),
                text(TextEdit::Insert('A')),
            ],
        );

        let view = form.view_model();
        assert_eq!(view.code.text, "VAS.US", "pasted upper case, AX replaced");
        assert_eq!(view.code.caret, 6);
        assert_eq!(view.name.text, "Vanguard A");
        assert_eq!(view.name.caret, 10);
    }

    #[test]
    fn a_sharp_s_typed_or_pasted_into_the_code_shows_as_two_capitals() {
        let (_, ports, sources) = sourced();
        let mut form =
            UnitFormPresenter::add(ports, sources.clone(), form_clock(), DialogKeys::default());
        let text = |edit| UnitFormEvent::Input(DialogInput::Text(edit));
        send(
            &mut form,
            vec![
                text(TextEdit::Insert('\u{df}')),
                text(TextEdit::Paste("\u{df}".into())),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.code.text, "SSSS");
        assert_eq!(view.code.caret, 4);
    }
}
