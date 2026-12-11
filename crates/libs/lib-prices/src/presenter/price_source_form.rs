//! The Add and Edit price source Dialogs. A Custom source is a name, an optional note and an
//! optional [`Endpoint`], so its form (16z·custom) has every field: the request's fields are left
//! empty together, for a source priced by hand that never fetches, or filled in together, and a
//! part-filled request is refused naming the field it lacks. A built-in's endpoint is code (ADR-0043), so its form (16z·edit)
//! holds only the name and Updates a Ledger stores for it, and shows the endpoint read-only.
//!
//! The API key field is always masked, a Custom source's and an optional-keyed built-in's (CoinGecko)
//! alike. A saved key shows only as the field's placeholder; blank keeps it, typed text replaces it
//! and Remove key clears it, written in the Save's commit through the [`crate::PriceSourceKeys`]
//! port, which `lib-database` encrypts (ADR-0043).
//!
//! With the Client's fetching, the form tests its source inline (#1393, #1857): Test prices the
//! Symbol field with the fields as they stand, saved or not, and reads no Units, so it runs with no
//! Ledger open. A built-in's Symbol starts on a popular one from its table, a Custom source's
//! empty; a typed symbol is for the test only and never saved. A test is quoted in the Open
//! Ledger's base Unit, or with no Ledger open in the Locale's Currency, as a new Ledger's base Unit
//! is picked. The result shows under the button, a Custom source's response in a disclosure that
//! opens by itself where it helps fix the Price path. A test writes nothing, and closing the form
//! drops one still out.
//!
//! A Custom source's form has a History section under the price request (ADR-0043's amendment "a
//! Custom source's history request"): an optional request, the shape of its series (a list of
//! points or an object keyed by date, never the built-in table's columns) and the JSON pointers
//! to the series and each point's date and close. A test of a source with a history request asks
//! it for the last 14 days once the price passes, and shows how many points came back.

use lib_core::{Clock, PriceSourceId, UnitId};
use lib_toast::Notice;
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{Choice, DialogFrame, Hint, SelectView, TextFieldView, count};
use secrecy::{ExposeSecret as _, SecretString};

use super::price_source_test::{PriceSourceTest, TestResultView};
use super::{PriceSourcesOutcome, cycle, step, updates_choices};
use crate::fetching::SharedFetching;
use crate::interactor::{
    AddPriceSource, EditPriceSource, KeyChange, SavePriceSourceKey, TestPriceSource,
};
use crate::protocols::{SharedPorts, SharedPriceSources};
use crate::{
    Endpoint, Error, HistoryEndpoint, HistoryRef, KeyPlacement, KeyState, PriceSourceAuth,
    RequestHeader, SeriesShape, SourceOrigin, Updates, msg,
};

/// The Authentication control's value: whether the source needs a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuthChoice {
    #[default]
    None,
    ApiKey,
}

/// The History section's Series control: the shapes a person can type (ADR-0043's amendment "a
/// Custom source's history request").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryShape {
    /// An array of points, each read at the date and close paths.
    #[default]
    Points,
    /// An object keyed by date, each value read at the close path.
    Keyed,
}

/// A field of the price source forms, in `Tab` order. The built-in form has Name and Updates only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PriceSourceField {
    #[default]
    Name,
    /// A Custom source's optional note: where a person looks its price up.
    Note,
    Updates,
    Address,
    Request,
    PricePath,
    /// A Custom source's fixed request headers, `Name: value` pairs with `|` between them.
    Headers,
    Auth,
    KeyParam,
    ApiKey,
    /// The eye welded to the API key box, which shows or hides what was typed in it.
    ShowKey,
    /// The Remove key button beside the API key, while a saved key can be removed.
    RemoveKey,
    /// A Custom source's optional history request, with `{from}`/`{to}` or `{from_unix}`/
    /// `{to_unix}`.
    HistoryRequest,
    /// Its series' [`HistoryShape`].
    SeriesShape,
    SeriesPath,
    /// Relative to each point; blank on a keyed series for the key.
    DatePath,
    /// Relative to each point, its close.
    HistoryPricePath,
    /// The symbol Test prices, never saved.
    Symbol,
    /// Test, while it can run.
    Test,
    /// A Custom source's test response disclosure, once one came back.
    Response,
}

/// The [`PriceSourceField`]s that are plain text fields, so each draws from one table. The API
/// key is not one: it is hidden, and its placeholder depends on a saved key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextSlot {
    Name,
    Note,
    Address,
    Request,
    PricePath,
    Headers,
    KeyParam,
    HistoryRequest,
    SeriesPath,
    DatePath,
    HistoryPricePath,
    Symbol,
}

impl TextSlot {
    fn of(field: PriceSourceField) -> Option<Self> {
        Some(match field {
            PriceSourceField::Name => Self::Name,
            PriceSourceField::Note => Self::Note,
            PriceSourceField::Address => Self::Address,
            PriceSourceField::Request => Self::Request,
            PriceSourceField::PricePath => Self::PricePath,
            PriceSourceField::Headers => Self::Headers,
            PriceSourceField::KeyParam => Self::KeyParam,
            PriceSourceField::HistoryRequest => Self::HistoryRequest,
            PriceSourceField::SeriesPath => Self::SeriesPath,
            PriceSourceField::DatePath => Self::DatePath,
            PriceSourceField::HistoryPricePath => Self::HistoryPricePath,
            PriceSourceField::Symbol => Self::Symbol,
            PriceSourceField::Updates
            | PriceSourceField::Auth
            | PriceSourceField::ApiKey
            | PriceSourceField::ShowKey
            | PriceSourceField::RemoveKey
            | PriceSourceField::SeriesShape
            | PriceSourceField::Test
            | PriceSourceField::Response => return None,
        })
    }

    fn field(self) -> PriceSourceField {
        match self {
            Self::Name => PriceSourceField::Name,
            Self::Note => PriceSourceField::Note,
            Self::Address => PriceSourceField::Address,
            Self::Request => PriceSourceField::Request,
            Self::PricePath => PriceSourceField::PricePath,
            Self::Headers => PriceSourceField::Headers,
            Self::KeyParam => PriceSourceField::KeyParam,
            Self::HistoryRequest => PriceSourceField::HistoryRequest,
            Self::SeriesPath => PriceSourceField::SeriesPath,
            Self::DatePath => PriceSourceField::DatePath,
            Self::HistoryPricePath => PriceSourceField::HistoryPricePath,
            Self::Symbol => PriceSourceField::Symbol,
        }
    }
}

impl PriceSourceField {
    const CUSTOM_ORDER: [Self; 20] = [
        Self::Name,
        Self::Note,
        Self::Updates,
        Self::Address,
        Self::Request,
        Self::PricePath,
        Self::Headers,
        Self::Auth,
        Self::KeyParam,
        Self::ApiKey,
        Self::ShowKey,
        Self::RemoveKey,
        Self::HistoryRequest,
        Self::SeriesShape,
        Self::SeriesPath,
        Self::DatePath,
        Self::HistoryPricePath,
        Self::Symbol,
        Self::Test,
        Self::Response,
    ];
    const BUILT_IN_ORDER: [Self; 7] = [
        Self::Name,
        Self::Updates,
        Self::ApiKey,
        Self::ShowKey,
        Self::RemoveKey,
        Self::Symbol,
        Self::Test,
    ];
}

/// Not `PartialEq`: [`Self::ApiKey`] holds a secret, which can't be compared or printed.
#[derive(Debug, Clone)]
pub enum PriceSourceFormEvent {
    /// A Dialog command or typed key, as the Desktop sends them. What it means is the focused
    /// field's: `select` and `submit` confirm a valid form; `Left`/`Right` step Updates and
    /// Authentication, which swallow typing; typing edits a text field, the API key included, held
    /// as a secret; the field keys move focus, wrapping and skipping hidden fields.
    Input(DialogInput),
    /// Remove key: the saved key goes on Save, and the field empties.
    RemoveKey,
    Updates(Updates),
    Auth(AuthChoice),
    /// The History section's Series.
    Shape(HistoryShape),
    /// `Left`/`Right` on the focused control (`-1`/`1`), stopping at either end; with
    /// `NextField` and `PrevField`, the TUI's, which reads its own keys until its redesign (#805).
    Step(isize),
    NextField,
    PrevField,
    Focus(PriceSourceField),
    /// Test: prices the Symbol field while it can run.
    Test,
    /// Opens or closes the test's Response.
    ToggleResponse,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceSourceFormViewModel {
    pub frame: DialogFrame,
    pub name: TextFieldView,
    /// Whether Name is read-only: a Custom source's name is fixed once added (renaming is Delete
    /// and Add), and Add price source… for a Unit not on this device fills in the name its link
    /// names.
    pub name_read_only: bool,
    pub name_help: String,
    /// A Custom source's note field; `None` for a built-in.
    pub note: Option<TextFieldView>,
    /// What the note is for.
    pub note_help: String,
    pub updates: SelectView<Updates>,
    /// A Custom source's endpoint fields; `None` for a built-in.
    pub endpoint: Option<EndpointFields>,
    /// A built-in's endpoint as read-only facts, `(label, value)`; empty for a Custom source.
    pub built_in_facts: Vec<(String, String)>,
    /// A built-in's note that its address isn't edited here.
    pub built_in_help: Option<String>,
    /// For an edit with a Ledger open: `Values 1 unit: BTC.`, its active Units only.
    pub usage: Option<String>,
    /// The API key field: a Custom source's with API key authentication, or a built-in's that takes
    /// a key.
    pub api_key: Option<ApiKeyView>,
    /// The test's button, symbol and result; `None` without the Client's fetching.
    pub test: Option<TestView>,
    /// The fields on screen, in `Tab` order.
    pub fields: Vec<PriceSourceField>,
    /// The field with focus, so a Client never works it out from the fields' own flags.
    pub focused: PriceSourceField,
    pub refusal: Option<String>,
    /// The status line's legend while the Dialog is open.
    pub hints: Vec<Hint>,
}

impl PriceSourceFormViewModel {
    /// `field`'s text field, while it shows; `None` for a select, a button, the Response or the
    /// API key, whose text a Client holds as a secret.
    pub fn text_field(&self, field: PriceSourceField) -> Option<&TextFieldView> {
        let endpoint = self.endpoint.as_ref();
        match field {
            PriceSourceField::Name => Some(&self.name),
            PriceSourceField::Note => self.note.as_ref(),
            PriceSourceField::Symbol => Some(&self.test.as_ref()?.symbol),
            PriceSourceField::Address => Some(&endpoint?.address),
            PriceSourceField::Request => Some(&endpoint?.request),
            PriceSourceField::PricePath => Some(&endpoint?.price_path),
            PriceSourceField::Headers => Some(&endpoint?.headers),
            PriceSourceField::KeyParam => endpoint?.key_param.as_ref(),
            PriceSourceField::HistoryRequest => Some(&endpoint?.history.request),
            PriceSourceField::SeriesPath => Some(&endpoint?.history.series_path),
            PriceSourceField::DatePath => Some(&endpoint?.history.date_path),
            PriceSourceField::HistoryPricePath => Some(&endpoint?.history.price_path),
            PriceSourceField::Updates
            | PriceSourceField::Auth
            | PriceSourceField::ApiKey
            | PriceSourceField::ShowKey
            | PriceSourceField::RemoveKey
            | PriceSourceField::SeriesShape
            | PriceSourceField::Test
            | PriceSourceField::Response => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointFields {
    pub address: TextFieldView,
    pub request: TextFieldView,
    pub request_help: String,
    pub price_path: TextFieldView,
    pub price_path_help: String,
    /// The fixed headers as one line, `Accept: application/json | X-Client: ledger`.
    pub headers: TextFieldView,
    pub headers_help: String,
    pub auth: SelectView<AuthChoice>,
    /// The key parameter's name, shown only with API key authentication; the key itself is the
    /// form's [`PriceSourceFormViewModel::api_key`].
    pub key_param: Option<TextFieldView>,
    pub history: HistoryFields,
}

/// A Custom source's History section, under the price request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFields {
    /// *History*, which each Client sets as the section's heading.
    pub heading: String,
    pub request: TextFieldView,
    /// That it is optional, and its date placeholders.
    pub request_help: String,
    pub shape: SelectView<HistoryShape>,
    pub series_path: TextFieldView,
    pub series_path_help: String,
    pub date_path: TextFieldView,
    pub price_path: TextFieldView,
    /// What the date and close paths are relative to, and the dates a point may carry.
    pub point_paths_help: String,
}

/// The masked API key field, which never shows a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyView {
    /// Its text is the typed key masked, one `•` per character; with nothing typed over a saved
    /// key, its placeholder says *Key saved · leave blank to keep it*.
    pub field: TextFieldView,
    /// Off when a file above the user's sets the source (an Override): it takes no typing.
    pub enabled: bool,
    /// The eye welded to the box, while the key is writable here.
    pub eye: KeyEyeView,
    /// Remove key's label, while there is a saved key to remove.
    pub remove: Option<String>,
    pub remove_focused: bool,
    /// Where the key is kept, or why the field is off.
    pub note: String,
    /// How to get a built-in source's key, while the key is writable here.
    pub help: Option<KeyHelpView>,
}

/// The eye beside the API key box. Shown, the box draws only what was typed in this Dialog: a
/// saved key is never decrypted into the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEyeView {
    /// *Show API key* or *Hide API key*, its label and tooltip.
    pub label: String,
    pub shown: bool,
    pub focused: bool,
}

/// A built-in source's steps to get its API key, and a link to the provider's page for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHelpView {
    pub steps: String,
    pub link: String,
    pub url: &'static str,
}

/// Test, the Symbol it prices, and what the last test came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestView {
    /// The button's label: *Testing…* while one is out.
    pub button: String,
    /// Off while one is out, or the form lacks what a test needs.
    pub enabled: bool,
    pub focused: bool,
    /// The symbol to test with, for this test only.
    pub symbol: TextFieldView,
    /// What it is quoted in (`Quoted in AUD, the base unit.`), or why it is off.
    pub help: String,
    pub result: Option<TestResultView>,
    /// *A test writes nothing.*, for the footer.
    pub note: String,
}

/// Why the test is off, or the test ready to send.
enum Readiness {
    Ready(Box<TestPriceSource>),
    Off(TestOff),
}

enum TestOff {
    /// No Client fetching to send through.
    NoFeed,
    Testing,
    NeedsField(PriceSourceField),
    FixField(PriceSourceField),
    NeedsSymbol,
    NeedsKey,
}

/// The source's fields as the Edit form opened on them, so a test can say it ran on unsaved
/// changes.
#[derive(Clone, PartialEq)]
struct Opened {
    name: String,
    updates: Updates,
    endpoint: Option<Endpoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    AddCustom,
    EditCustom(PriceSourceId),
    EditBuiltIn(PriceSourceId),
}

impl Mode {
    /// The source edited, `None` while adding one.
    fn id(self) -> Option<PriceSourceId> {
        match self {
            Self::AddCustom => None,
            Self::EditCustom(id) | Self::EditBuiltIn(id) => Some(id),
        }
    }
}

pub struct PriceSourceFormPresenter {
    /// The Open Ledger's Units, `None` with no Ledger open.
    ports: Option<SharedPorts>,
    sources: SharedPriceSources,
    keys: DialogKeys,
    mode: Mode,
    name: TextField,
    note: TextField,
    updates: Updates,
    address: TextField,
    request: TextField,
    price_path: TextField,
    headers: TextField,
    auth: AuthChoice,
    key_param: TextField,
    history_request: TextField,
    shape: HistoryShape,
    series_path: TextField,
    date_path: TextField,
    history_price_path: TextField,
    /// Typed over any saved key, stored on Save only when not blank: a hidden field, so the View
    /// draws only its dots and a copy never reads it (ADR-0063).
    api_key: TextField,
    /// What the device held for the source's key when the form opened.
    saved_key: KeyState,
    /// Remove key was pressed: the saved key goes on Save.
    remove_key: bool,
    /// Whether this device may write the source's key: not when a file above the user's sets the
    /// source, an Override.
    keys_writable: bool,
    /// The file that sets the source, an Override, which refuses its Save.
    overridden_by: Option<String>,
    /// Where the key travels. The form names only a parameter, so a new source puts it there and
    /// an edited one keeps what it had.
    placement: KeyPlacement,
    focused: PriceSourceField,
    refusal: Option<String>,
    /// The test through the Client's fetching; `None` offers no test.
    test: Option<PriceSourceTest>,
    symbol: TextField,
    /// An edited Custom source as stored.
    opened: Option<Opened>,
    /// Add price source… for a Unit not on this device: the name its link names, filled in and
    /// read-only, so the source added is the one the link names.
    name_given: bool,
}

impl PriceSourceFormPresenter {
    /// An empty Add price source form, for a Custom source: the built-ins are always listed, so
    /// there is none to add. `ports` are the Open Ledger's, `None` with none open.
    /// `keys` are the Dialog keymap's chords, which its hints show.
    pub fn add(ports: Option<SharedPorts>, sources: SharedPriceSources, keys: DialogKeys) -> Self {
        Self {
            ports,
            sources,
            keys,
            mode: Mode::AddCustom,
            name: TextField::single_line(""),
            note: TextField::single_line(""),
            updates: Updates::Daily,
            address: TextField::single_line(""),
            request: TextField::single_line(""),
            price_path: TextField::single_line(""),
            headers: TextField::single_line(""),
            auth: AuthChoice::None,
            key_param: TextField::single_line(""),
            history_request: TextField::single_line(""),
            shape: HistoryShape::Points,
            series_path: TextField::single_line(""),
            date_path: TextField::single_line(""),
            history_price_path: TextField::single_line(""),
            api_key: TextField::hidden(SecretString::default()),
            saved_key: KeyState::NotSet,
            remove_key: false,
            keys_writable: true,
            overridden_by: None,
            placement: KeyPlacement::Param,
            focused: PriceSourceField::Name,
            refusal: None,
            test: None,
            symbol: TextField::single_line(""),
            opened: None,
            name_given: false,
        }
    }

    /// The Add price source form for Unit `unit`, whose link names a source this device lacks:
    /// the name filled in and read-only, so once added the Unit reads it. `None` when the Unit is
    /// gone or its source is on this device after all.
    pub fn add_for(
        ports: SharedPorts,
        sources: SharedPriceSources,
        unit: UnitId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let name = {
            let unit = ports.borrow().units().unit(unit)?;
            let link = unit.link?;
            if sources.catalogue().linked(&link).is_some() {
                return None;
            }
            link.source
        };
        let mut form = Self::add(Some(ports), sources, keys);
        form.name.set_text(name);
        form.name_given = true;
        form.focused = PriceSourceField::Updates;
        Some(form)
    }

    /// The form testing through `fetching`, the Client's for its open Ledger, timed by `clock`;
    /// `None` for a Client with no price feed.
    #[must_use]
    pub fn with_testing(mut self, fetching: Option<SharedFetching>, clock: Clock) -> Self {
        self.test = fetching.map(|fetching| PriceSourceTest::new(fetching, clock));
        self
    }

    /// The form with its Symbol focused, ready for a symbol to test: `t` on a Custom source no Unit
    /// uses opens its Edit Dialog so. A form with no test keeps its focus.
    #[must_use]
    pub fn on_symbol(mut self) -> Self {
        if self.test.is_some() {
            self.focused = PriceSourceField::Symbol;
        }
        self
    }

    /// The Edit form for source `id`: a built-in's name, Updates and any key it takes, or a Custom
    /// source's every field, its key only as whether one is saved. `ports` are the Open Ledger's,
    /// `None` with none open. `None` for a source that is gone.
    pub fn edit(
        ports: Option<SharedPorts>,
        sources: SharedPriceSources,
        id: PriceSourceId,
        keys: DialogKeys,
    ) -> Option<Self> {
        let catalogue = sources.catalogue();
        let mut form = Self::add(ports, sources, keys);
        let source = catalogue.source(id)?;
        form.name.set_text(source.name.to_string());
        form.updates = source.updates;
        form.saved_key = catalogue.key_state(id);
        form.overridden_by = catalogue
            .overridden_by(id)
            .map(|path| path.display().to_string());
        form.keys_writable = form.overridden_by.is_none();
        match source.origin {
            SourceOrigin::BuiltIn(built_in) => {
                form.mode = Mode::EditBuiltIn(id);
                let (_, quote) = form.quote();
                form.symbol
                    .set_text(built_in.test_symbol(&quote).to_string());
            }
            SourceOrigin::Custom(custom) => {
                form.mode = Mode::EditCustom(id);
                form.focused = PriceSourceField::Updates;
                form.note.set_text(custom.note.clone().unwrap_or_default());
                form.opened = Some(form.snapshot());
                let Some(endpoint) = &custom.endpoint else {
                    return Some(form);
                };
                form.address.set_text(endpoint.address.to_string());
                form.request.set_text(endpoint.request.to_string());
                form.price_path.set_text(endpoint.price_path.to_string());
                form.headers.set_text(headers_text(&endpoint.headers));
                if let PriceSourceAuth::ApiKey {
                    placement, name, ..
                } = &endpoint.auth
                {
                    form.auth = AuthChoice::ApiKey;
                    form.key_param.set_text(name.to_string());
                    form.placement = *placement;
                }
                if let Some(history) = endpoint.history.as_deref() {
                    form.history_request.set_text(history.request.to_string());
                    form.series_path.set_text(history.series_path.to_string());
                    form.date_path.set_text(history.date_path.to_string());
                    form.history_price_path
                        .set_text(history.price_path.to_string());
                    // A Custom source never holds the columns shape, which the form doesn't offer.
                    form.shape = match history.shape {
                        SeriesShape::Keyed => HistoryShape::Keyed,
                        SeriesShape::Points | SeriesShape::Columns { .. } => HistoryShape::Points,
                    };
                }
                form.opened = Some(form.snapshot());
            }
        }
        Some(form)
    }
}

impl Presenter for PriceSourceFormPresenter {
    type Event = PriceSourceFormEvent;
    type ViewModel = PriceSourceFormViewModel;
    type Router<'r> = dyn DialogRouter<PriceSourcesOutcome> + 'r;

    fn handle(&mut self, event: PriceSourceFormEvent, router: &mut Self::Router<'_>) {
        self.handle_event(event, router);
        // A shown key never outlives focus on the box and its eye (ADR-0063).
        if !matches!(
            self.focused,
            PriceSourceField::ApiKey | PriceSourceField::ShowKey
        ) {
            self.api_key.hide();
        }
    }

    fn view_model(&self) -> PriceSourceFormViewModel {
        let text = |slot| self.slot_view(slot);
        let (title, submit) = match self.mode {
            Mode::AddCustom => (
                msg::prices_price_source_add_title(),
                msg::prices_price_source_add_submit(),
            ),
            Mode::EditCustom(_) | Mode::EditBuiltIn(_) => (
                msg::prices_price_source_edit_title(self.name.text()),
                msg::prices_price_source_edit_submit(),
            ),
        };
        let keyed = self.auth == AuthChoice::ApiKey;
        let api_key = self.keyed().then(|| self.api_key_view());
        let endpoint = self.is_custom().then(|| EndpointFields {
            address: text(TextSlot::Address),
            request: text(TextSlot::Request),
            request_help: msg::prices_price_source_request_help(),
            price_path: text(TextSlot::PricePath),
            price_path_help: msg::prices_price_source_price_path_help(),
            headers: text(TextSlot::Headers),
            headers_help: msg::prices_price_source_headers_help(),
            auth: SelectView {
                label: msg::prices_price_source_field_auth(),
                options: vec![
                    Choice {
                        value: AuthChoice::None,
                        label: msg::prices_price_source_auth_none(),
                    },
                    Choice {
                        value: AuthChoice::ApiKey,
                        label: msg::prices_price_source_auth_api_key(),
                    },
                ],
                chosen: Some(self.auth),
                focused: self.focused == PriceSourceField::Auth,
            },
            key_param: keyed.then(|| text(TextSlot::KeyParam)),
            history: HistoryFields {
                heading: msg::prices_price_source_history_heading(),
                request: text(TextSlot::HistoryRequest),
                request_help: msg::prices_price_source_history_help(),
                shape: SelectView {
                    label: msg::prices_price_source_field_series_shape(),
                    options: vec![
                        Choice {
                            value: HistoryShape::Points,
                            label: msg::prices_price_source_series_points(),
                        },
                        Choice {
                            value: HistoryShape::Keyed,
                            label: msg::prices_price_source_series_keyed(),
                        },
                    ],
                    chosen: Some(self.shape),
                    focused: self.focused == PriceSourceField::SeriesShape,
                },
                series_path: text(TextSlot::SeriesPath),
                series_path_help: msg::prices_price_source_series_path_help(),
                date_path: text(TextSlot::DatePath),
                price_path: text(TextSlot::HistoryPricePath),
                point_paths_help: msg::prices_price_source_point_paths_help(),
            },
        });
        let (built_in_facts, built_in_help) = match self.mode {
            Mode::EditBuiltIn(id) => (
                self.built_in_facts(id),
                Some(msg::prices_price_source_built_in_help()),
            ),
            Mode::AddCustom | Mode::EditCustom(_) => (Vec::new(), None),
        };
        PriceSourceFormViewModel {
            frame: DialogFrame {
                title,
                submit,
                can_confirm: self.is_valid(),
                destructive: false,
                hints: super::form_hints(),
            },
            hints: self.hints(),
            name: text(TextSlot::Name),
            name_read_only: self.name_fixed(),
            name_help: msg::prices_price_source_name_help(),
            note: self.is_custom().then(|| text(TextSlot::Note)),
            note_help: msg::prices_price_source_note_help(),
            updates: SelectView {
                label: lib_units::msg::units_price_source_field_updates(),
                options: updates_choices(),
                chosen: Some(self.updates),
                focused: self.focused == PriceSourceField::Updates,
            },
            endpoint,
            built_in_facts,
            built_in_help,
            usage: self.usage(),
            api_key,
            test: self.test_view(),
            fields: self
                .order()
                .iter()
                .copied()
                .filter(|field| self.focusable(*field))
                .collect(),
            focused: self.focused,
            refusal: self.refusal.clone(),
        }
    }
}

impl DialogPresenter for PriceSourceFormPresenter {
    type Outcome = PriceSourcesOutcome;

    fn input_event(input: DialogInput) -> PriceSourceFormEvent {
        PriceSourceFormEvent::Input(input)
    }

    fn confirm_event() -> PriceSourceFormEvent {
        PriceSourceFormEvent::Confirm
    }

    fn cancel_event() -> PriceSourceFormEvent {
        PriceSourceFormEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        self.is_valid()
    }

    /// The focused text field while it shows, the API key's only while it takes typing here.
    fn text_field(&self) -> Option<TextFieldView> {
        if self.focused == PriceSourceField::ApiKey {
            return (self.keyed() && self.keys_writable).then(|| self.api_key_field());
        }
        let slot = TextSlot::of(self.focused)?;
        let shown = match slot {
            TextSlot::Name => !self.name_fixed(),
            TextSlot::Symbol => self.test.is_some(),
            TextSlot::KeyParam => self.is_custom() && self.auth == AuthChoice::ApiKey,
            TextSlot::Note
            | TextSlot::Address
            | TextSlot::Request
            | TextSlot::PricePath
            | TextSlot::Headers
            | TextSlot::HistoryRequest
            | TextSlot::SeriesPath
            | TextSlot::DatePath
            | TextSlot::HistoryPricePath => self.is_custom(),
        };
        shown.then(|| self.slot_view(slot))
    }
}

impl PriceSourceFormPresenter {
    /// `slot` as drawn, whether or not the form shows it.
    fn slot_view(&self, slot: TextSlot) -> TextFieldView {
        let (label, text, placeholder) = match slot {
            TextSlot::Name => (
                lib_locale::msg::column_name(),
                &self.name,
                msg::prices_price_source_name_placeholder(),
            ),
            TextSlot::Note => (
                msg::prices_price_source_field_note(),
                &self.note,
                msg::prices_price_source_note_placeholder(),
            ),
            TextSlot::Address => (
                msg::prices_price_source_field_address(),
                &self.address,
                msg::prices_price_source_address_placeholder(),
            ),
            TextSlot::Request => (
                msg::prices_price_source_field_request(),
                &self.request,
                msg::prices_price_source_request_placeholder(),
            ),
            TextSlot::PricePath => (
                msg::prices_price_source_field_price_path(),
                &self.price_path,
                msg::prices_price_source_price_path_placeholder(),
            ),
            TextSlot::Headers => (
                msg::prices_price_source_field_headers(),
                &self.headers,
                msg::prices_price_source_headers_placeholder(),
            ),
            TextSlot::KeyParam => (
                msg::prices_price_source_field_key_param(),
                &self.key_param,
                msg::prices_price_source_key_param_placeholder(),
            ),
            TextSlot::HistoryRequest => (
                msg::prices_price_source_field_history_request(),
                &self.history_request,
                msg::prices_price_source_history_request_placeholder(),
            ),
            TextSlot::SeriesPath => (
                msg::prices_price_source_field_series_path(),
                &self.series_path,
                msg::prices_price_source_series_path_placeholder(),
            ),
            TextSlot::DatePath => (
                msg::prices_price_source_field_date_path(),
                &self.date_path,
                msg::prices_price_source_date_path_placeholder(),
            ),
            TextSlot::HistoryPricePath => (
                msg::prices_price_source_field_history_price_path(),
                &self.history_price_path,
                msg::prices_price_source_history_price_path_placeholder(),
            ),
            TextSlot::Symbol => (
                msg::prices_price_source_field_symbol(),
                &self.symbol,
                msg::prices_price_source_symbol_placeholder(),
            ),
        };
        text.view(label, placeholder, self.focused == slot.field())
    }

    /// The masked API key, its placeholder saying a saved key is kept when nothing is typed.
    fn api_key_field(&self) -> TextFieldView {
        self.api_key.view(
            msg::prices_price_source_field_api_key(),
            if self.key_kept() {
                msg::prices_price_source_key_saved_placeholder()
            } else {
                String::new()
            },
            self.focused == PriceSourceField::ApiKey,
        )
    }

    /// `event`, before [`Presenter::handle`] hides a shown key that lost focus.
    fn handle_event(
        &mut self,
        event: PriceSourceFormEvent,
        router: &mut dyn DialogRouter<PriceSourcesOutcome>,
    ) {
        match event {
            PriceSourceFormEvent::Input(input) => self.input(input, router),
            PriceSourceFormEvent::RemoveKey => self.remove_key(),
            PriceSourceFormEvent::Updates(updates) => self.updates = updates,
            PriceSourceFormEvent::Auth(auth) if self.is_custom() => self.set_auth(auth),
            PriceSourceFormEvent::Auth(_) => {}
            PriceSourceFormEvent::Shape(shape) if self.is_custom() => self.shape = shape,
            PriceSourceFormEvent::Shape(_) => {}
            PriceSourceFormEvent::Step(delta) => self.step_focused(delta),
            // The TUI draws no eye, so its field keys pass over it.
            PriceSourceFormEvent::NextField => self.cycle_focus_past_eye(false),
            PriceSourceFormEvent::PrevField => self.cycle_focus_past_eye(true),
            PriceSourceFormEvent::Focus(field) => {
                if self.focusable(field) {
                    self.focused = field;
                }
            }
            PriceSourceFormEvent::Test => self.run_test(),
            PriceSourceFormEvent::ToggleResponse => self.toggle_response(),
            PriceSourceFormEvent::Confirm => self.save(router),
            PriceSourceFormEvent::Cancel => {
                self.api_key.hide();
                router.close(None);
            }
        }
    }

    /// Reads `input` for the focused field, as the Desktop sends it.
    fn input(&mut self, input: DialogInput, router: &mut dyn DialogRouter<PriceSourcesOutcome>) {
        match (input, self.focused) {
            (DialogInput::NextField, _) => self.cycle_focus(false),
            (DialogInput::PreviousField, _) => self.cycle_focus(true),
            (DialogInput::Select, PriceSourceField::RemoveKey) => self.remove_key(),
            (input, PriceSourceField::ShowKey)
                if input == DialogInput::Select
                    || matches!(
                        input,
                        DialogInput::Text(TextEdit::Insert(' ') | TextEdit::Reveal)
                    ) =>
            {
                self.api_key.edit(TextEdit::Reveal);
            }
            (DialogInput::Select, PriceSourceField::Symbol | PriceSourceField::Test) => {
                self.run_test();
            }
            (DialogInput::Select, PriceSourceField::Response) => self.toggle_response(),
            (DialogInput::Select | DialogInput::Submit, _) => self.save(router),
            (DialogInput::Left, _) => self.step_focused(-1),
            (DialogInput::Right, _) => self.step_focused(1),
            (input, PriceSourceField::ApiKey) => {
                if let DialogInput::Text(edit) = input {
                    self.edit_key(edit, router);
                }
            }
            // A control swallows typing, so it never reaches a text field.
            (input, field) => {
                if let DialogInput::Text(edit) = input
                    && let Some(text) = self.text_mut(field)
                {
                    text.edit(edit);
                }
            }
        }
    }

    /// `edit` to the API key. A hidden key refuses a cut, and the Client sends a copy of one as a
    /// cut too, so the one refusal says why for both.
    fn edit_key(&mut self, edit: TextEdit, router: &mut dyn DialogRouter<PriceSourcesOutcome>) {
        if edit == TextEdit::Cut && self.api_key.is_hidden() {
            router.notify(Notice::Status(msg::prices_price_source_key_hidden_copy()));
            return;
        }
        self.api_key.edit(edit);
    }

    /// The typed key, trimmed: what Save stores and a test sends.
    fn typed_key(&self) -> &str {
        self.api_key
            .secret()
            .map_or("", |key| key.expose_secret().trim())
    }

    /// The Dialog's legend, led while the eye has focus by what its `space` does.
    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if self.focused == PriceSourceField::ShowKey {
            hints.push(Hint::new(
                "space",
                if self.api_key.is_hidden() {
                    msg::prices_price_source_hint_show_key()
                } else {
                    msg::prices_price_source_hint_hide_key()
                },
            ));
        }
        hints.extend(super::status_legend(&self.keys, &super::form_hints()));
        hints
    }

    /// `delta` on the focused control, stopping at either end.
    fn step_focused(&mut self, delta: isize) {
        match self.focused {
            PriceSourceField::Updates => {
                let options: Vec<_> = updates_choices().iter().map(|c| c.value).collect();
                self.updates = step(&options, self.updates, delta);
            }
            PriceSourceField::Auth => {
                let auth = step(&[AuthChoice::None, AuthChoice::ApiKey], self.auth, delta);
                self.set_auth(auth);
            }
            PriceSourceField::SeriesShape => {
                self.shape = step(
                    &[HistoryShape::Points, HistoryShape::Keyed],
                    self.shape,
                    delta,
                );
            }
            _ => {}
        }
    }

    fn cycle_focus(&mut self, backward: bool) {
        self.focused = cycle(self.order(), self.focused, backward, |f| self.focusable(f));
    }

    fn cycle_focus_past_eye(&mut self, backward: bool) {
        self.focused = cycle(self.order(), self.focused, backward, |f| {
            f != PriceSourceField::ShowKey && self.focusable(f)
        });
    }

    fn is_custom(&self) -> bool {
        !matches!(self.mode, Mode::EditBuiltIn(_))
    }

    fn order(&self) -> &'static [PriceSourceField] {
        if self.is_custom() {
            &PriceSourceField::CUSTOM_ORDER
        } else {
            &PriceSourceField::BUILT_IN_ORDER
        }
    }

    /// Whether the source takes a key: a Custom source with API key authentication chosen, or a
    /// built-in whose endpoint names one (CoinGecko's optional Demo key).
    fn keyed(&self) -> bool {
        match self.mode {
            Mode::AddCustom | Mode::EditCustom(_) => self.auth == AuthChoice::ApiKey,
            Mode::EditBuiltIn(id) => crate::built_in(id).is_some_and(|source| {
                matches!(source.endpoint.auth, PriceSourceAuth::ApiKey { .. })
            }),
        }
    }

    /// Whether a saved key would still be there after Save, as the form stands.
    fn key_kept(&self) -> bool {
        self.saved_key != KeyState::NotSet && !self.remove_key
    }

    /// Whether `field` is drawn: the key parameter only while a Custom source's API key
    /// authentication is chosen, the key while the source takes one, and Remove key while a saved
    /// key can be removed.
    fn shows(&self, field: PriceSourceField) -> bool {
        if !self.order().contains(&field) {
            return false;
        }
        match field {
            PriceSourceField::KeyParam => self.auth == AuthChoice::ApiKey,
            PriceSourceField::ApiKey | PriceSourceField::ShowKey => self.keyed(),
            PriceSourceField::RemoveKey => self.keyed() && self.key_kept(),
            PriceSourceField::Symbol | PriceSourceField::Test => self.test.is_some(),
            PriceSourceField::Response => self.response().is_some(),
            _ => true,
        }
    }

    /// Whether `field` takes focus: drawn, for the key and Remove key writable here, and for Test
    /// able to run.
    fn focusable(&self, field: PriceSourceField) -> bool {
        if field == PriceSourceField::Name && self.name_fixed() {
            return false;
        }
        if field == PriceSourceField::Test && !matches!(self.readiness(), Readiness::Ready(_)) {
            return false;
        }
        self.shows(field)
            && (self.keys_writable
                || !matches!(
                    field,
                    PriceSourceField::ApiKey
                        | PriceSourceField::ShowKey
                        | PriceSourceField::RemoveKey
                ))
    }

    fn set_auth(&mut self, auth: AuthChoice) {
        self.auth = auth;
        if !self.focusable(self.focused) {
            self.focused = PriceSourceField::Auth;
        }
    }

    /// Marks the saved key to go on Save and empties the field, focus moving onto it.
    fn remove_key(&mut self) {
        if !self.focusable(PriceSourceField::RemoveKey) {
            return;
        }
        self.remove_key = true;
        self.api_key.set_text("");
        self.focused = PriceSourceField::ApiKey;
    }

    fn api_key_view(&self) -> ApiKeyView {
        let note = if let Some(path) = &self.overridden_by {
            msg::prices_refusal_source_overridden(path)
        } else if let Mode::EditBuiltIn(id) = self.mode {
            msg::prices_price_source_key_optional_note(
                crate::built_in(id).map_or("", |source| source.name),
            )
        } else {
            msg::prices_price_source_key_note()
        };
        let help = match self.mode {
            Mode::EditBuiltIn(id) if self.keys_writable => crate::built_in(id)
                .and_then(|source| source.key_help)
                .map(|help| KeyHelpView {
                    steps: (help.steps)(),
                    link: (help.link)(),
                    url: help.url,
                }),
            _ => None,
        };
        ApiKeyView {
            field: self.api_key_field(),
            enabled: self.keys_writable,
            eye: KeyEyeView {
                label: if self.api_key.is_hidden() {
                    msg::prices_price_source_show_key()
                } else {
                    msg::prices_price_source_hide_key()
                },
                shown: !self.api_key.is_hidden(),
                focused: self.focused == PriceSourceField::ShowKey,
            },
            remove: self
                .focusable(PriceSourceField::RemoveKey)
                .then(msg::prices_price_source_remove_key),
            remove_focused: self.focused == PriceSourceField::RemoveKey,
            note,
            help,
        }
    }

    /// What Save does to the key: none taken removes any saved one (a Custom source switched to
    /// no authentication), typed text replaces it, Remove key removes it, and blank keeps it.
    fn key_change(&self) -> KeyChange {
        let typed = self.typed_key();
        if !self.keyed() {
            KeyChange::Remove
        } else if !typed.is_empty() && self.keys_writable {
            KeyChange::Replace(SecretString::from(typed.to_string()))
        } else if self.remove_key {
            KeyChange::Remove
        } else {
            KeyChange::Keep
        }
    }

    /// Whether Name takes no typing: a Custom source's, once added, and one Add price source…
    /// filled in.
    fn name_fixed(&self) -> bool {
        self.name_given || matches!(self.mode, Mode::EditCustom(_))
    }

    fn text_mut(&mut self, field: PriceSourceField) -> Option<&mut TextField> {
        if !self.shows(field) || (field == PriceSourceField::Name && self.name_fixed()) {
            return None;
        }
        Some(match field {
            PriceSourceField::Name => &mut self.name,
            PriceSourceField::Note => &mut self.note,
            PriceSourceField::Address => &mut self.address,
            PriceSourceField::Request => &mut self.request,
            PriceSourceField::PricePath => &mut self.price_path,
            PriceSourceField::Headers => &mut self.headers,
            PriceSourceField::KeyParam => &mut self.key_param,
            PriceSourceField::HistoryRequest => &mut self.history_request,
            PriceSourceField::SeriesPath => &mut self.series_path,
            PriceSourceField::DatePath => &mut self.date_path,
            PriceSourceField::HistoryPricePath => &mut self.history_price_path,
            PriceSourceField::Symbol => &mut self.symbol,
            PriceSourceField::ApiKey
            | PriceSourceField::ShowKey
            | PriceSourceField::RemoveKey
            | PriceSourceField::Test
            | PriceSourceField::Response
            | PriceSourceField::Updates
            | PriceSourceField::Auth
            | PriceSourceField::SeriesShape => {
                return None;
            }
        })
    }

    /// The History section's first field left blank that its request needs: the Close path, and
    /// on a list of points the Date path. `None` with no history request, or none missing.
    fn history_needs(&self) -> Option<PriceSourceField> {
        let blank = |text: &TextField| text.text().trim().is_empty();
        if blank(&self.history_request) {
            return None;
        }
        if self.shape == HistoryShape::Points && blank(&self.date_path) {
            return Some(PriceSourceField::DatePath);
        }
        blank(&self.history_price_path).then_some(PriceSourceField::HistoryPricePath)
    }

    /// Whether every field of a Custom source's request is empty, so it saves request-less: its
    /// Address, Request, Price path, Headers and History request blank and no authentication
    /// chosen. A history path or key parameter counts only with its request or authentication.
    fn request_blank(&self) -> bool {
        let blank = |text: &TextField| text.text().trim().is_empty();
        self.auth == AuthChoice::None
            && [
                &self.address,
                &self.request,
                &self.price_path,
                &self.headers,
                &self.history_request,
            ]
            .into_iter()
            .all(blank)
    }

    /// Name is required; a Custom source with any of its request filled in also needs its Address,
    /// Request and Price path, any Headers well formed, any history request's paths, and with API
    /// key authentication the Key parameter and, on a new source on a Ledger this device can write
    /// keys to, the key itself. A Custom source with its request empty needs only its name.
    fn is_valid(&self) -> bool {
        let filled = |text: &TextField| !text.text().trim().is_empty();
        if !filled(&self.name) {
            return false;
        }
        if !self.is_custom() || self.request_blank() {
            return true;
        }
        if self.endpoint_problem().is_some() {
            return false;
        }
        match self.auth {
            AuthChoice::None => true,
            AuthChoice::ApiKey => {
                matches!(self.mode, Mode::EditCustom(_))
                    || !self.keys_writable
                    || !self.typed_key().is_empty()
            }
        }
    }

    /// The first field, in the order they show, a Custom source's endpoint still lacks or must
    /// fix: its Address, Request and Price path, the Key parameter with API key authentication,
    /// well formed Headers and any history request's paths.
    fn endpoint_problem(&self) -> Option<TestOff> {
        let blank = |text: &TextField| text.text().trim().is_empty();
        let mut needed = vec![
            (PriceSourceField::Address, &self.address),
            (PriceSourceField::Request, &self.request),
            (PriceSourceField::PricePath, &self.price_path),
        ];
        if self.auth == AuthChoice::ApiKey {
            needed.push((PriceSourceField::KeyParam, &self.key_param));
        }
        if let Some((field, _)) = needed.into_iter().find(|(_, text)| blank(text)) {
            return Some(TestOff::NeedsField(field));
        }
        if parse_headers(self.headers.text()).is_none() {
            return Some(TestOff::FixField(PriceSourceField::Headers));
        }
        self.history_needs().map(TestOff::NeedsField)
    }

    /// The name, update interval and endpoint as the fields hold them, to tell an edit from the
    /// source as opened.
    fn snapshot(&self) -> Opened {
        Opened {
            name: self.name.text().to_string(),
            updates: self.updates,
            endpoint: self.endpoint(),
        }
    }

    /// The note as typed, trimmed; `None` while blank.
    fn note(&self) -> Option<String> {
        let note = self.note.text().trim();
        (!note.is_empty()).then(|| note.to_string())
    }

    /// The endpoint the fields describe, `None` while the request is empty. The API key is not
    /// part of it.
    fn endpoint(&self) -> Option<Endpoint> {
        if self.request_blank() {
            return None;
        }
        let trimmed = |text: &TextField| text.text().trim().to_string().into();
        Some(Endpoint {
            address: trimmed(&self.address),
            request: trimmed(&self.request),
            price_path: trimmed(&self.price_path),
            auth: match self.auth {
                AuthChoice::None => PriceSourceAuth::None,
                AuthChoice::ApiKey => PriceSourceAuth::ApiKey {
                    placement: self.placement,
                    name: trimmed(&self.key_param),
                    optional: false,
                },
            },
            // Saving checks they parse first.
            headers: parse_headers(self.headers.text())
                .unwrap_or_default()
                .into(),
            batch: None,
            history: self.history_endpoint().map(HistoryRef::from),
        })
    }

    /// The history request the History section describes, `None` while its request is blank.
    fn history_endpoint(&self) -> Option<HistoryEndpoint> {
        let request = self.history_request.text().trim();
        (!request.is_empty()).then(|| HistoryEndpoint {
            request: request.to_string().into(),
            series_path: self.series_path.text().trim().to_string().into(),
            date_path: self.date_path.text().trim().to_string().into(),
            price_path: self.history_price_path.text().trim().to_string().into(),
            shape: match self.shape {
                HistoryShape::Points => SeriesShape::Points,
                HistoryShape::Keyed => SeriesShape::Keyed,
            },
        })
    }

    fn built_in_facts(&self, id: PriceSourceId) -> Vec<(String, String)> {
        let Some(source) = crate::built_in(id) else {
            return Vec::new();
        };
        let endpoint = &source.endpoint;
        vec![
            (
                lib_units::msg::units_column_source(),
                msg::prices_price_source_built_in(source.name),
            ),
            (
                msg::prices_price_source_field_address(),
                endpoint.address.to_string(),
            ),
            (
                msg::prices_price_source_field_request(),
                endpoint.request.to_string(),
            ),
            (
                msg::prices_price_source_field_price_path(),
                endpoint.price_path.to_string(),
            ),
        ]
    }

    /// The Open Ledger's active Units an edited source values, by code; `None` with no Ledger
    /// open.
    fn usage(&self) -> Option<String> {
        let id = self.mode.id()?;
        let ports = self.ports.as_ref()?.borrow();
        let catalogue = self.sources.catalogue();
        let source = catalogue.source(id)?;
        let codes: Vec<String> = ports
            .units()
            .units()
            .into_iter()
            .filter(|unit| unit.is_active && source.links(unit))
            .map(|unit| unit.code)
            .collect();
        Some(msg::prices_price_source_usage(
            count(codes.len()),
            &codes.join(", "),
        ))
    }

    /// The key a test sends: the typed one, else the stored one unless Remove key was pressed.
    fn test_key(&self) -> Option<SecretString> {
        let typed = self.typed_key();
        if !typed.is_empty() {
            return Some(SecretString::from(typed.to_string()));
        }
        let id = self.mode.id()?;
        (!self.remove_key)
            .then(|| self.sources.catalogue().key(id))
            .flatten()
    }

    /// What a test is quoted in: the Open Ledger's base Unit, or with no Ledger open the Locale's
    /// Currency, which no Unit holds.
    fn quote(&self) -> (Option<UnitId>, String) {
        match &self.ports {
            Some(ports) => {
                let ports = ports.borrow();
                let base = ports.base_unit().base_unit();
                let code = ports
                    .units()
                    .unit(base)
                    .map(|unit| unit.code)
                    .unwrap_or_default();
                (Some(base), code)
            }
            None => (None, lib_locale::locale().currency().code().to_string()),
        }
    }

    /// The test the form would send now, or why it can't: what it lacks, in the order the fields
    /// show. It prices the Symbol field and reads no Units.
    fn readiness(&self) -> Readiness {
        let Some(test) = &self.test else {
            return Readiness::Off(TestOff::NoFeed);
        };
        if test.testing() {
            return Readiness::Off(TestOff::Testing);
        }
        let (source, endpoint) = match self.mode {
            Mode::EditBuiltIn(id) => {
                let Some(built_in) = crate::built_in(id) else {
                    return Readiness::Off(TestOff::NoFeed);
                };
                (Some(id), built_in.endpoint.clone())
            }
            Mode::AddCustom | Mode::EditCustom(_) => {
                if let Some(off) = self.endpoint_problem() {
                    return Readiness::Off(off);
                }
                let Some(endpoint) = self.endpoint() else {
                    return Readiness::Off(TestOff::NeedsField(PriceSourceField::Address));
                };
                (self.mode.id(), endpoint)
            }
        };
        let symbol = self.symbol.text().trim();
        if symbol.is_empty() {
            return Readiness::Off(TestOff::NeedsSymbol);
        }
        let key = self.test_key();
        if endpoint.needs_key() && key.is_none() {
            return Readiness::Off(TestOff::NeedsKey);
        }
        let (quote, quote_code) = self.quote();
        let unsaved = self
            .opened
            .as_ref()
            .is_some_and(|opened| *opened != self.snapshot() || !self.typed_key().is_empty());
        Readiness::Ready(Box::new(TestPriceSource {
            source,
            source_name: self.source_name(),
            endpoint,
            symbol: symbol.to_string(),
            quote,
            quote_code,
            key,
            toast: false,
            unsaved,
        }))
    }

    /// The name a failure's detail gives the source: its Name, or its Address while that is blank.
    fn source_name(&self) -> String {
        let name = self.name.text().trim();
        if name.is_empty() {
            self.address.text().trim().to_string()
        } else {
            name.to_string()
        }
    }

    /// Hands the module the test, while it can run. Writes nothing.
    fn run_test(&mut self) {
        let Readiness::Ready(ready) = self.readiness() else {
            return;
        };
        let Some(test) = &mut self.test else {
            return;
        };
        test.run(*ready);
        if !self.focusable(self.focused) {
            self.focused = PriceSourceField::Symbol;
        }
    }

    fn toggle_response(&mut self) {
        if !self.is_custom() {
            return;
        }
        if let Some(test) = &mut self.test {
            test.toggle_response();
        }
    }

    /// A Custom source's last response; a built-in's price path is code, so it shows none.
    fn response(&self) -> Option<super::price_source_test::ResponseView> {
        if !self.is_custom() {
            return None;
        }
        self.test
            .as_ref()?
            .response(self.focused == PriceSourceField::Response)
    }

    fn test_view(&self) -> Option<TestView> {
        let test = self.test.as_ref()?;
        let readiness = self.readiness();
        let testing = matches!(readiness, Readiness::Off(TestOff::Testing));
        let label = field_label;
        let help = match &readiness {
            Readiness::Ready(_) | Readiness::Off(TestOff::Testing | TestOff::NoFeed) => {
                let (quote, code) = self.quote();
                if quote.is_some() {
                    msg::prices_price_source_test_quoted(&code)
                } else {
                    msg::prices_price_source_test_quoted_locale(&code)
                }
            }
            Readiness::Off(TestOff::NeedsField(field)) => {
                msg::prices_price_source_test_needs_field(&label(*field))
            }
            Readiness::Off(TestOff::FixField(field)) => {
                msg::prices_price_source_test_fix_field(&label(*field))
            }
            Readiness::Off(TestOff::NeedsSymbol) => msg::prices_price_source_test_needs_symbol(),
            Readiness::Off(TestOff::NeedsKey) => msg::prices_price_source_test_needs_key(),
        };
        let button = if testing {
            msg::prices_price_source_testing()
        } else {
            msg::prices_price_source_test()
        };
        let ports = self.ports.as_ref().map(|ports| ports.borrow());
        let result: Option<TestResultView> = test.view(ports.as_deref(), self.response());
        Some(TestView {
            button,
            enabled: matches!(readiness, Readiness::Ready(_)),
            focused: self.focused == PriceSourceField::Test,
            symbol: self.slot_view(TextSlot::Symbol),
            help,
            result,
            note: msg::prices_price_source_test_writes_nothing(),
        })
    }

    /// Saves the source, then its key, into the device's configuration file. A key the file refuses
    /// leaves the Dialog open on the saved source, as an Edit, so trying again doesn't add the
    /// source twice.
    fn save(&mut self, router: &mut dyn DialogRouter<PriceSourcesOutcome>) {
        if !self.is_valid() {
            // A part-filled request is refused naming the first field it lacks, so a person knows
            // to fill it in or empty the rest; an unfixed field is named by Test's help.
            if self.is_custom()
                && !self.request_blank()
                && let Some(TestOff::NeedsField(field)) = self.endpoint_problem()
            {
                self.refusal = Some(msg::prices_refusal_request_part_filled(&field_label(field)));
            }
            return;
        }
        let name = self.name.text().trim().to_string();
        let change = self.key_change();
        let saved = {
            let price_sources = &*self.sources;
            let source = match self.mode {
                Mode::AddCustom => {
                    let added = AddPriceSource {
                        name: name.clone(),
                        endpoint: self.endpoint(),
                        note: self.note(),
                        updates: self.updates,
                    }
                    .run(price_sources);
                    added.map(|added| {
                        self.mode = Mode::EditCustom(added.id);
                        added.id
                    })
                }
                Mode::EditCustom(id) | Mode::EditBuiltIn(id) => EditPriceSource {
                    id,
                    name: name.clone(),
                    updates: self.updates,
                    endpoint: self.is_custom().then(|| self.endpoint()).flatten(),
                    note: self.is_custom().then(|| self.note()).flatten(),
                }
                .run(price_sources)
                .map(|_| id),
            };
            source.and_then(|source| {
                SavePriceSourceKey { source, change }
                    .run(price_sources)
                    .map(|stored| stored.then_some(source))
            })
        };
        self.refusal = match saved {
            Ok(key_stored) => {
                self.api_key.hide();
                router.close(Some(PriceSourcesOutcome::SourceSaved { name, key_stored }));
                None
            }
            Err(Error::BuiltInEndpoint) => Some(msg::prices_refusal_built_in_endpoint()),
            Err(Error::PriceSourceGone) => Some(lib_units::msg::units_refusal_price_source_gone()),
            Err(Error::SourceOverridden) => Some(msg::prices_refusal_source_overridden(
                self.overridden_by.as_deref().unwrap_or_default(),
            )),
            Err(Error::SourcesFileRefused) => Some(msg::prices_refusal_sources_file_refused()),
            Err(Error::NoSourcesFile) => Some(msg::prices_refusal_no_sources_file()),
            Err(Error::SourcesNotWritten) => Some(msg::prices_refusal_sources_not_written()),
            Err(Error::SourceNameTaken) => Some(msg::prices_refusal_source_name_taken()),
            Err(Error::SourceNameBuiltIn) => Some(msg::prices_refusal_source_name_built_in()),
            Err(Error::SourceNameFixed) => Some(msg::prices_refusal_source_name_fixed()),
            Err(
                error @ (Error::UnitGone
                | Error::QuoteGone
                | Error::DeleteBuiltIn
                | Error::NotFetched
                | Error::KeyMissing
                | Error::AlreadyFetching),
            ) => {
                debug_assert!(false, "saving a price source doesn't return {error:?}");
                tracing::error!(
                    error = ?error,
                    "Saving a price source was refused with an error it never returns"
                );
                Some(lib_units::msg::units_refusal_price_source_gone())
            }
        };
    }
}

/// The label of a field a Custom source's request needs or must fix, as Test's help and a
/// part-filled request's refusal name it.
fn field_label(field: PriceSourceField) -> String {
    match field {
        PriceSourceField::Address => msg::prices_price_source_field_address(),
        PriceSourceField::Request => msg::prices_price_source_field_request(),
        PriceSourceField::PricePath => msg::prices_price_source_field_price_path(),
        PriceSourceField::Headers => msg::prices_price_source_field_headers(),
        PriceSourceField::DatePath => msg::prices_price_source_field_date_path(),
        PriceSourceField::HistoryPricePath => msg::prices_price_source_field_history_price_path(),
        _ => msg::prices_price_source_field_key_param(),
    }
}

/// Between two headers in the Headers field: rarely in a header's value, unlike `;` and `,`, which
/// a `User-Agent` or `Accept` holds.
const HEADER_SEPARATOR: char = '|';

/// The Headers field's text as headers, or `None` when a pair has no `:` or its name is blank or
/// holds a space. Blank text is no headers.
fn parse_headers(text: &str) -> Option<Vec<RequestHeader>> {
    text.split(HEADER_SEPARATOR)
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once(':')?;
            let name = name.trim();
            (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| RequestHeader {
                name: name.to_string().into(),
                value: value.trim().to_string().into(),
            })
        })
        .collect()
}

/// `headers` as the Headers field shows them.
fn headers_text(headers: &[RequestHeader]) -> String {
    headers
        .iter()
        .map(|header| format!("{}: {}", header.name, header.value))
        .collect::<Vec<_>>()
        .join(&format!(" {HEADER_SEPARATOR} "))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{hints, pairs, sourced};
    use super::*;

    use std::rc::Rc;

    use crate::fake::{InMemoryPorts, InMemoryPriceSourcesFile, RecordingRouter, RouterCall};
    use crate::{BuiltInOverride, COINGECKO, CustomSource, PriceSourceRecord};
    use lib_toast::Notice;
    use lib_viper::view::SecretView;

    fn send(
        form: &mut PriceSourceFormPresenter,
        events: Vec<PriceSourceFormEvent>,
    ) -> Vec<RouterCall> {
        let mut router = RecordingRouter::default();
        for event in events {
            form.handle(event, &mut router);
        }
        router.calls
    }

    /// `field` focused, what it holds selected and deleted, and `text` typed in its place.
    fn typed(field: PriceSourceField, text: &str) -> Vec<PriceSourceFormEvent> {
        std::iter::once(PriceSourceFormEvent::Focus(field))
            .chain(
                lib_viper::retyped(text)
                    .map(|edit| PriceSourceFormEvent::Input(DialogInput::Text(edit))),
            )
            .collect()
    }

    /// The API key typed in, as [`typed`] types a field.
    fn key_typed(text: &str) -> Vec<PriceSourceFormEvent> {
        typed(PriceSourceField::ApiKey, text)
    }

    /// The fields a Custom source needs, in order.
    const FILLED: [(PriceSourceField, &str); 4] = [
        (PriceSourceField::Name, " Alpha Vantage "),
        (PriceSourceField::Address, "https://www.alphavantage.co"),
        (PriceSourceField::Request, "/query?symbol={symbol}"),
        (PriceSourceField::PricePath, "/Global Quote/05. price"),
    ];

    fn filled() -> Vec<PriceSourceFormEvent> {
        FILLED
            .iter()
            .flat_map(|(field, text)| typed(*field, text))
            .collect()
    }

    fn custom_records(sources: &InMemoryPriceSourcesFile) -> Vec<CustomSource> {
        sources
            .records()
            .iter()
            .filter_map(|record| match record {
                PriceSourceRecord::Custom(source) => Some(source.clone()),
                PriceSourceRecord::BuiltIn(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_custom_source_needs_its_name_address_request_and_price_path_and_saves_trimmed() {
        let (_ports, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        assert!(!form.view_model().frame.can_confirm);
        assert_eq!(form.view_model().frame.title, "Add price source");

        send(
            &mut form,
            FILLED[..3]
                .iter()
                .flat_map(|(field, text)| typed(*field, text))
                .collect(),
        );
        assert!(
            !form.view_model().frame.can_confirm,
            "Price path is still blank"
        );
        let mut events = filled();
        events.push(PriceSourceFormEvent::Confirm);
        let calls = send(&mut form, events);

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Alpha Vantage".into(),
                    key_stored: None,
                }
            ))]
        );
        let saved = custom_records(&sources);
        assert_eq!(saved[0].name, "Alpha Vantage");
        assert_eq!(
            saved[0].endpoint.as_ref().expect("a request").auth,
            PriceSourceAuth::None
        );
    }

    #[test]
    fn a_name_another_source_has_or_a_built_ins_is_refused_as_text_and_nothing_is_added() {
        let (_ports, shared, sources) = sourced();
        let mut first = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        let mut events = filled();
        events.push(PriceSourceFormEvent::Confirm);
        send(&mut first, events);

        for (name, refusal) in [
            (
                "alpha vantage",
                "Another price source on this device is already named that.",
            ),
            (
                "CoinGecko",
                "A custom price source can't take a built-in source's name.",
            ),
        ] {
            let mut form = PriceSourceFormPresenter::add(
                Some(shared.clone()),
                sources.clone(),
                DialogKeys::default(),
            );
            let mut events = filled();
            events.extend(typed(PriceSourceField::Name, name));
            events.push(PriceSourceFormEvent::Confirm);
            assert_eq!(send(&mut form, events), [], "{name}");
            assert_eq!(form.view_model().refusal.as_deref(), Some(refusal));
        }
        assert_eq!(custom_records(&sources).len(), 1);
    }

    #[test]
    fn a_source_with_its_request_empty_saves_request_less_with_its_note() {
        let (_ports, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        let view = form.view_model();
        assert_eq!(
            view.fields[..3],
            [
                PriceSourceField::Name,
                PriceSourceField::Note,
                PriceSourceField::Updates
            ]
        );
        let note = view.note.expect("a Custom source's form has a note");
        assert_eq!(note.label, "Note");
        assert_eq!(
            view.note_help,
            "Optional. Where you look this source's prices up, as text or a link."
        );

        let calls = send(
            &mut form,
            [
                typed(PriceSourceField::Name, " House "),
                typed(PriceSourceField::Note, " The council's valuation "),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "House".into(),
                    key_stored: None,
                }
            ))]
        );
        let saved = custom_records(&sources);
        assert_eq!(saved[0].endpoint, None);
        assert_eq!(saved[0].note.as_deref(), Some("The council's valuation"));
    }

    #[test]
    fn several_request_less_sources_each_take_their_own_name() {
        let (_ports, shared, sources) = sourced();
        for name in ["House", "Broker statement"] {
            let mut form = PriceSourceFormPresenter::add(
                Some(shared.clone()),
                sources.clone(),
                DialogKeys::default(),
            );
            send(
                &mut form,
                [
                    typed(PriceSourceField::Name, name),
                    vec![PriceSourceFormEvent::Confirm],
                ]
                .concat(),
            );
        }
        let names: Vec<_> = custom_records(&sources)
            .into_iter()
            .map(|source| (source.name, source.endpoint))
            .collect();
        assert_eq!(
            names,
            [("House".into(), None), ("Broker statement".into(), None)]
        );
    }

    #[test]
    fn filling_only_the_address_is_refused_naming_the_empty_field() {
        let (_ports, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(
            &mut form,
            [
                typed(PriceSourceField::Name, "House"),
                typed(PriceSourceField::Address, "https://valuer.example"),
            ]
            .concat(),
        );
        assert!(!form.view_model().frame.can_confirm);

        assert_eq!(send(&mut form, vec![PriceSourceFormEvent::Confirm]), []);

        assert_eq!(
            form.view_model().refusal.as_deref(),
            Some(
                "Fill in Request, or empty every request field to price this source's units by hand."
            )
        );
        assert!(custom_records(&sources).is_empty());
    }

    #[test]
    fn editing_a_request_in_and_clearing_it_out_both_save() {
        let (_ports, shared, sources) = sourced();
        let house = sources.add_custom("House".into(), None, Updates::Daily);
        let edit = || {
            PriceSourceFormPresenter::edit(
                Some(shared.clone()),
                sources.clone(),
                house.id,
                DialogKeys::default(),
            )
            .expect("a Custom source")
        };

        let mut form = edit();
        assert_eq!(form.view_model().endpoint.expect("custom").address.text, "");
        let mut events: Vec<_> = FILLED[1..]
            .iter()
            .flat_map(|(field, text)| typed(*field, text))
            .collect();
        events.extend(typed(PriceSourceField::Note, "their API"));
        events.push(PriceSourceFormEvent::Confirm);
        send(&mut form, events);
        let saved = custom_records(&sources);
        assert_eq!(
            saved[0]
                .endpoint
                .as_ref()
                .map(|endpoint| endpoint.address.as_ref()),
            Some("https://www.alphavantage.co")
        );
        assert_eq!(saved[0].note.as_deref(), Some("their API"));

        let mut form = edit();
        assert_eq!(
            form.view_model().note.expect("custom").text,
            "their API",
            "prefilled"
        );
        let mut events: Vec<_> = FILLED[1..]
            .iter()
            .flat_map(|(field, _)| typed(*field, ""))
            .collect();
        events.push(PriceSourceFormEvent::Confirm);
        let calls = send(&mut form, events);
        assert!(
            matches!(calls[..], [RouterCall::CloseDialog(Some(_))]),
            "{calls:?}"
        );
        let saved = custom_records(&sources);
        assert_eq!(saved[0].endpoint, None, "it stops fetching");
        assert_eq!(saved[0].note.as_deref(), Some("their API"));
    }

    #[test]
    fn add_for_a_unit_not_on_this_device_fills_its_links_name_read_only() {
        let (ports, shared, sources) = sourced();
        ports.borrow_mut().units.units[1]
            .link
            .as_mut()
            .expect("the unit has a link")
            .source = "Alpha Vantage".into();
        assert!(
            PriceSourceFormPresenter::add_for(
                shared.clone(),
                sources.clone(),
                UnitId::SEED_AUD,
                DialogKeys::default()
            )
            .is_none(),
            "aud's source is on every device"
        );
        let btc = ports.borrow().units.units[1].id;
        let mut form =
            PriceSourceFormPresenter::add_for(shared, sources.clone(), btc, DialogKeys::default())
                .unwrap();
        let view = form.view_model();
        assert_eq!(view.name.text, "Alpha Vantage");
        assert!(view.name_read_only);
        assert!(!view.fields.contains(&PriceSourceField::Name));

        let mut events = typed(PriceSourceField::Name, "Other");
        events.extend(
            FILLED[1..]
                .iter()
                .flat_map(|(field, text)| typed(*field, text)),
        );
        events.push(PriceSourceFormEvent::Confirm);
        let calls = send(&mut form, events);

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Alpha Vantage".into(),
                    key_stored: None,
                }
            ))]
        );
        let ports = ports.borrow();
        let catalogue = sources.catalogue();
        let linked = catalogue.linked(
            ports.units.units[1]
                .link
                .as_ref()
                .expect("the unit has a link"),
        );
        assert_eq!(linked.map(|source| source.name), Some("Alpha Vantage"));
    }

    #[test]
    fn a_custom_sources_headers_are_saved_as_entered_and_prefill_its_edit_form() {
        let (_ports, shared, sources) = sourced();
        let mut form = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        let mut events = filled();
        events.extend(typed(
            PriceSourceField::Headers,
            " Accept: application/json | X-Client: ledger; v1 ",
        ));
        events.push(PriceSourceFormEvent::Confirm);
        let calls = send(&mut form, events);

        assert_eq!(calls.len(), 1, "saved");
        let saved = custom_records(&sources);
        let header = |name: &str, value: &str| RequestHeader {
            name: name.to_string().into(),
            value: value.to_string().into(),
        };
        assert_eq!(
            saved[0]
                .endpoint
                .as_ref()
                .expect("a request")
                .headers
                .as_ref(),
            [
                header("Accept", "application/json"),
                header("X-Client", "ledger; v1")
            ]
        );

        let edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            saved[0].id,
            DialogKeys::default(),
        )
        .expect("a Custom source");
        assert_eq!(
            edit.view_model().endpoint.expect("custom").headers.text,
            "Accept: application/json | X-Client: ledger; v1"
        );
    }

    #[test]
    fn a_custom_sources_history_request_is_optional_and_saves_either_shape() {
        let (_ports, shared, sources) = sourced();
        let mut form = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        send(&mut form, filled());
        assert!(form.view_model().frame.can_confirm, "history is optional");
        let history = form.view_model().endpoint.expect("custom").history;
        assert_eq!(history.heading, "History");
        assert_eq!(history.shape.chosen, Some(HistoryShape::Points));
        assert_eq!(
            history
                .shape
                .options
                .iter()
                .map(|choice| choice.value)
                .collect::<Vec<_>>(),
            [HistoryShape::Points, HistoryShape::Keyed],
            "never the columns shape"
        );

        send(
            &mut form,
            typed(
                PriceSourceField::HistoryRequest,
                " /history/{symbol}?from={from_unix}&to={to_unix} ",
            ),
        );
        assert!(!form.view_model().frame.can_confirm, "Close path is blank");
        send(
            &mut form,
            [
                typed(PriceSourceField::SeriesPath, "/prices"),
                typed(PriceSourceField::HistoryPricePath, "/1"),
            ]
            .concat(),
        );
        assert!(
            !form.view_model().frame.can_confirm,
            "a list of points needs its date path"
        );
        send(&mut form, typed(PriceSourceField::DatePath, "/0"));
        assert!(form.view_model().frame.can_confirm);
        send(&mut form, vec![PriceSourceFormEvent::Confirm]);

        let saved = custom_records(&sources);
        assert_eq!(
            saved[0]
                .endpoint
                .as_ref()
                .expect("a request")
                .history
                .as_deref(),
            Some(&HistoryEndpoint {
                request: "/history/{symbol}?from={from_unix}&to={to_unix}".into(),
                series_path: "/prices".into(),
                date_path: "/0".into(),
                price_path: "/1".into(),
                shape: SeriesShape::Points,
            })
        );

        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared.clone()),
            sources.clone(),
            saved[0].id,
            DialogKeys::default(),
        )
        .expect("a Custom source");
        let history = edit.view_model().endpoint.expect("custom").history;
        assert_eq!(history.date_path.text, "/0", "prefilled");
        send(
            &mut edit,
            [
                vec![PriceSourceFormEvent::Focus(PriceSourceField::SeriesShape)],
                vec![PriceSourceFormEvent::Step(1)],
                typed(PriceSourceField::DatePath, ""),
            ]
            .concat(),
        );
        assert!(
            edit.view_model().frame.can_confirm,
            "a blank date path on a keyed series reads the key"
        );
        send(&mut edit, vec![PriceSourceFormEvent::Confirm]);
        let saved = custom_records(&sources);
        let history = saved[0]
            .endpoint
            .as_ref()
            .expect("a request")
            .history
            .clone()
            .expect("kept");
        assert_eq!(
            (history.shape.clone(), history.date_path.as_ref()),
            (SeriesShape::Keyed, "")
        );

        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            saved[0].id,
            DialogKeys::default(),
        )
        .expect("a Custom source");
        send(
            &mut edit,
            [
                typed(PriceSourceField::HistoryRequest, " "),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );
        assert_eq!(
            custom_records(&sources)[0]
                .endpoint
                .as_ref()
                .expect("a request")
                .history,
            None,
            "a blank history request is none"
        );
    }

    #[test]
    fn tab_walks_the_history_section_after_the_price_request() {
        let (_, shared, sources) = sourced();
        let form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        let fields = form.view_model().fields;
        let at = |field| fields.iter().position(|f| *f == field).expect("shown");
        assert!(at(PriceSourceField::Auth) < at(PriceSourceField::HistoryRequest));
        assert_eq!(
            fields[at(PriceSourceField::HistoryRequest)..],
            [
                PriceSourceField::HistoryRequest,
                PriceSourceField::SeriesShape,
                PriceSourceField::SeriesPath,
                PriceSourceField::DatePath,
                PriceSourceField::HistoryPricePath,
            ]
        );
    }

    #[test]
    fn a_header_with_no_name_or_no_colon_keeps_the_form_from_saving() {
        let (_, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(&mut form, filled());
        assert!(form.view_model().frame.can_confirm, "headers are optional");

        for bad in ["Accept", ": json", "Bad Name: x", "Accept: json | nope"] {
            send(&mut form, typed(PriceSourceField::Headers, bad));
            assert!(!form.view_model().frame.can_confirm, "{bad}");
        }
    }

    #[test]
    fn api_key_authentication_shows_the_key_fields_and_needs_them_on_a_new_source() {
        let (_ports, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(&mut form, filled());
        assert!(form.view_model().endpoint.unwrap().key_param.is_none());

        send(
            &mut form,
            [
                vec![PriceSourceFormEvent::Focus(PriceSourceField::Auth)],
                vec![PriceSourceFormEvent::Step(1)],
                typed(PriceSourceField::KeyParam, "apikey"),
            ]
            .concat(),
        );
        let view = form.view_model();
        assert!(!view.frame.can_confirm, "a new source needs the key itself");
        assert!(view.fields.contains(&PriceSourceField::ApiKey));

        send(
            &mut form,
            [key_typed("secret"), vec![PriceSourceFormEvent::Confirm]].concat(),
        );
        assert_eq!(form.view_model().api_key.unwrap().field.drawn(), "••••••");
        let saved = custom_records(&sources);
        assert_eq!(
            sources.exposed().get(&saved[0].id).map(String::as_str),
            Some("secret"),
            "the key goes into the device's file, in the same Save"
        );
        assert_eq!(
            saved[0].endpoint.as_ref().expect("a request").auth,
            PriceSourceAuth::ApiKey {
                placement: KeyPlacement::Param,
                name: "apikey".into(),
                optional: false,
            },
            "only the key's parameter name is stored"
        );
    }

    #[test]
    fn tab_skips_the_hidden_key_fields_and_choosing_none_moves_focus_off_them() {
        let (_, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::Auth)],
        );
        send(&mut form, vec![PriceSourceFormEvent::NextField]);
        assert!(
            form.view_model()
                .endpoint
                .expect("custom")
                .history
                .request
                .focused,
            "the hidden key fields are skipped, onto the History section"
        );

        send(
            &mut form,
            vec![
                PriceSourceFormEvent::Auth(AuthChoice::ApiKey),
                PriceSourceFormEvent::Focus(PriceSourceField::ApiKey),
                PriceSourceFormEvent::Auth(AuthChoice::None),
            ],
        );
        assert!(form.view_model().endpoint.unwrap().auth.focused);
    }

    #[test]
    fn editing_a_built_in_saves_only_its_name_and_updates_and_shows_its_endpoint_read_only() {
        let (ports, shared, sources) = sourced();
        ports.borrow_mut().units.units[1]
            .link
            .as_mut()
            .expect("the unit has a link")
            .source = "coingecko".into();
        let mut form = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        let view = form.view_model();
        assert_eq!(view.frame.title, "Edit price source — CoinGecko");
        assert_eq!(view.endpoint, None);
        assert_eq!(
            view.fields,
            [
                PriceSourceField::Name,
                PriceSourceField::Updates,
                PriceSourceField::ApiKey,
                PriceSourceField::ShowKey
            ],
            "and its optional Demo key"
        );
        assert_eq!(view.built_in_facts[0].1, "CoinGecko · built-in");
        assert_eq!(view.usage.as_deref(), Some("Values 1 unit: BTC."));

        send(
            &mut form,
            [
                typed(PriceSourceField::Name, "Coins"),
                vec![PriceSourceFormEvent::Focus(PriceSourceField::Updates)],
                vec![PriceSourceFormEvent::Step(-1)],
                vec![PriceSourceFormEvent::Step(-1)],
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(
            sources.records(),
            [PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: COINGECKO,
                name: "Coins".into(),
                updates: Updates::Every15Minutes,
            })],
            "Every 15 min is the first option, so stepping stops there"
        );
    }

    #[test]
    fn editing_a_keyed_custom_source_shows_its_saved_key_only_as_the_placeholder_and_blank_keeps_it()
     {
        let (_ports, shared, sources) = sourced();
        let mut add = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        let mut events = filled();
        events.extend(
            [
                vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
                typed(PriceSourceField::KeyParam, "apikey"),
                key_typed("secret"),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );
        send(&mut add, events);
        let id = custom_records(&sources)[0].id;

        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            id,
            DialogKeys::default(),
        )
        .unwrap();
        let view = edit.view_model();
        let endpoint = view.endpoint.unwrap();
        assert_eq!(endpoint.address.text, "https://www.alphavantage.co");
        assert_eq!(endpoint.key_param.unwrap().text, "apikey");
        let key = view.api_key.expect("a keyed source");
        assert_eq!(key.field.text, "", "the saved key is never shown");
        assert_eq!(key.field.placeholder, "Key saved · leave blank to keep it");
        assert_eq!(key.remove.as_deref(), Some("Remove key"));
        assert!(view.frame.can_confirm);
        assert!(
            view.name_read_only,
            "a Custom source's name is fixed once added"
        );

        let calls = send(
            &mut edit,
            [
                typed(PriceSourceField::Name, "AV"),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );
        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Alpha Vantage".into(),
                    key_stored: None,
                }
            ))]
        );
        assert_eq!(
            sources.exposed().get(&id).map(String::as_str),
            Some("secret"),
            "blank keeps the saved key"
        );
    }

    /// A Custom source on API key authentication with key `k3y` saved, and its id.
    fn keyed_source(sources: &Rc<InMemoryPriceSourcesFile>, shared: &SharedPorts) -> PriceSourceId {
        let mut add = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        let mut events = filled();
        events.extend(
            [
                vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
                typed(PriceSourceField::KeyParam, "apikey"),
                key_typed("k3y"),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );
        send(&mut add, events);
        custom_records(sources)[0].id
    }

    #[test]
    fn typed_text_replaces_a_saved_key_on_save_and_says_a_key_was_stored() {
        let (_ports, shared, sources) = sourced();
        let id = keyed_source(&sources, &shared);
        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            id,
            DialogKeys::default(),
        )
        .unwrap();

        let calls = send(
            &mut edit,
            [key_typed(" n3w "), vec![PriceSourceFormEvent::Confirm]].concat(),
        );

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Alpha Vantage".into(),
                    key_stored: Some(id),
                }
            ))]
        );
        assert_eq!(sources.exposed()[&id], "n3w");
    }

    #[test]
    fn remove_key_empties_the_field_and_save_removes_the_key() {
        let (_ports, shared, sources) = sourced();
        let id = keyed_source(&sources, &shared);
        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            id,
            DialogKeys::default(),
        )
        .unwrap();
        send(
            &mut edit,
            vec![
                PriceSourceFormEvent::Focus(PriceSourceField::RemoveKey),
                PriceSourceFormEvent::Input(DialogInput::Select),
            ],
        );

        let key = edit.view_model().api_key.unwrap();
        assert_eq!(key.field.placeholder, "", "no key is kept now");
        assert_eq!(key.remove, None);
        assert!(key.field.focused, "focus moves onto the emptied field");
        assert_eq!(sources.exposed().len(), 1, "nothing is removed before Save");

        send(&mut edit, vec![PriceSourceFormEvent::Confirm]);
        assert!(sources.exposed().is_empty());
    }

    #[test]
    fn switching_a_custom_source_to_no_authentication_removes_its_key_on_save() {
        let (_ports, shared, sources) = sourced();
        let id = keyed_source(&sources, &shared);
        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            id,
            DialogKeys::default(),
        )
        .unwrap();

        send(
            &mut edit,
            vec![
                PriceSourceFormEvent::Auth(AuthChoice::None),
                PriceSourceFormEvent::Confirm,
            ],
        );

        assert!(sources.exposed().is_empty());
        assert_eq!(
            custom_records(&sources)[0]
                .endpoint
                .as_ref()
                .expect("a request")
                .auth,
            PriceSourceAuth::None
        );
    }

    #[test]
    fn coingeckos_edit_dialog_takes_its_optional_demo_key() {
        let (_ports, shared, sources) = sourced();
        let mut form = PriceSourceFormPresenter::edit(
            Some(shared.clone()),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        let view = form.view_model();
        assert_eq!(
            view.fields,
            [
                PriceSourceField::Name,
                PriceSourceField::Updates,
                PriceSourceField::ApiKey,
                PriceSourceField::ShowKey
            ]
        );
        let key = view.api_key.expect("CoinGecko takes a key");
        assert_eq!(key.field.placeholder, "");
        assert_eq!(
            key.note,
            "Optional. Without a key CoinGecko is asked keyless, at a lower call limit."
        );
        let help = key.help.expect("CoinGecko says how to get its key");
        assert_eq!(
            help.url,
            "https://www.coingecko.com/en/developers/dashboard"
        );
        assert_eq!(help.link, "Open CoinGecko's Developer Dashboard");

        let mut events = vec![PriceSourceFormEvent::Focus(PriceSourceField::ApiKey)];
        events.extend(
            "CG-1"
                .chars()
                .map(|ch| PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert(ch)))),
        );
        events.push(PriceSourceFormEvent::Input(DialogInput::Submit));
        let calls = send(&mut form, events);

        assert_eq!(
            calls,
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "CoinGecko".into(),
                    key_stored: Some(COINGECKO),
                }
            ))]
        );
        assert_eq!(sources.exposed()[&COINGECKO], "CG-1");
        let reopened = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap()
        .view_model();
        assert_eq!(
            reopened.api_key.unwrap().field.placeholder,
            "Key saved · leave blank to keep it"
        );
        assert!(
            PriceSourceFormPresenter::edit(
                Some(sourced().1),
                sourced().2,
                crate::YAHOO_FINANCE,
                DialogKeys::default()
            )
            .unwrap()
            .view_model()
            .api_key
            .is_none(),
            "a built-in that takes no key has no key field"
        );
    }

    #[test]
    fn an_overridden_sources_key_field_is_off_and_its_save_is_refused_naming_the_file() {
        let (_, shared, sources) = sourced();
        let coins = PriceSourceRecord::BuiltIn(BuiltInOverride {
            id: COINGECKO,
            name: "Coins".into(),
            updates: Updates::Daily,
        });
        sources.override_with(coins.clone(), "/etc/personal-ledger/personal-ledger.conf");
        let mut form = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();

        send(
            &mut form,
            [
                vec![PriceSourceFormEvent::Focus(PriceSourceField::ApiKey)],
                key_typed("mine"),
            ]
            .concat(),
        );
        let view = form.view_model();
        let key = view.api_key.unwrap();
        assert!(!key.enabled);
        assert!(!key.field.focused, "it takes no focus");
        assert_eq!(key.field.text, "", "nor typing");
        assert_eq!(key.remove, None);
        assert_eq!(
            key.note,
            "/etc/personal-ledger/personal-ledger.conf sets this price source, so it isn't changed here."
        );
        assert!(!view.fields.contains(&PriceSourceField::ApiKey));

        assert_eq!(send(&mut form, vec![PriceSourceFormEvent::Confirm]), []);
        assert_eq!(
            form.view_model().refusal.as_deref(),
            Some(
                "/etc/personal-ledger/personal-ledger.conf sets this price source, so it isn't changed here."
            )
        );
        assert_eq!(sources.records(), vec![coins], "the file is left as it was");
        assert!(sources.exposed().is_empty());
    }

    #[test]
    fn a_file_that_cant_be_written_keeps_the_dialog_open_and_a_retry_adds_the_source_once() {
        let (_, shared, sources) = sourced();
        let unwritable = Rc::new(InMemoryPriceSourcesFile {
            unwritable: true,
            ..InMemoryPriceSourcesFile::default()
        });
        let mut add =
            PriceSourceFormPresenter::add(Some(shared.clone()), unwritable, DialogKeys::default());
        let mut events = filled();
        events.extend(
            [
                vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
                typed(PriceSourceField::KeyParam, "apikey"),
                key_typed("k3y"),
                vec![PriceSourceFormEvent::Confirm],
            ]
            .concat(),
        );

        assert_eq!(send(&mut add, events.clone()), []);
        assert_eq!(
            add.view_model().refusal.as_deref(),
            Some("Nothing was saved: this device's personal-ledger.conf couldn't be written.")
        );

        let mut add =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        let calls = send(&mut add, events);
        assert_eq!(calls.len(), 1, "saved");
        assert_eq!(custom_records(&sources).len(), 1);
        assert_eq!(
            sources
                .exposed()
                .get(&custom_records(&sources)[0].id)
                .map(String::as_str),
            Some("k3y")
        );
    }

    #[test]
    fn a_source_removed_under_an_edit_form_is_refused_as_text() {
        let (_ports, shared, sources) = sourced();
        let mut add = PriceSourceFormPresenter::add(
            Some(shared.clone()),
            sources.clone(),
            DialogKeys::default(),
        );
        let mut events = filled();
        events.push(PriceSourceFormEvent::Confirm);
        send(&mut add, events);
        let id = custom_records(&sources)[0].id;
        let mut edit = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            id,
            DialogKeys::default(),
        )
        .unwrap();
        sources.device.borrow_mut().sources.clear();

        assert_eq!(send(&mut edit, vec![PriceSourceFormEvent::Confirm]), []);
        assert_eq!(
            edit.view_model().refusal.as_deref(),
            Some("That price source was removed while the dialog was open.")
        );
    }

    #[test]
    fn the_form_takes_next_field_choose_and_cancel() {
        let (_, shared, sources) = sourced();
        let view =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default())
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
    fn dialog_input_types_into_a_text_field_and_left_right_step_updates_swallowing_typing() {
        let (_, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(
            &mut form,
            vec![
                PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert('F'))),
                PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert('x'))),
                PriceSourceFormEvent::Focus(PriceSourceField::Updates),
            ],
        );
        let before = form.view_model().updates.chosen;
        send(
            &mut form,
            vec![
                PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert('z'))),
                PriceSourceFormEvent::Input(DialogInput::Left),
            ],
        );
        let view = form.view_model();
        assert_eq!(view.name.text, "Fx", "a control swallows typing");
        assert_ne!(view.updates.chosen, before);
    }

    #[test]
    fn a_typed_api_key_is_held_and_saved_but_never_shown() {
        let (_ports, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        let mut events = filled();
        events.push(PriceSourceFormEvent::Auth(AuthChoice::ApiKey));
        events.extend(typed(PriceSourceField::KeyParam, "apikey"));
        events.push(PriceSourceFormEvent::Focus(PriceSourceField::ApiKey));
        events.extend(
            "k3y"
                .chars()
                .map(|ch| PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert(ch)))),
        );
        events.push(PriceSourceFormEvent::Input(DialogInput::Submit));
        let calls = send(&mut form, events);

        assert!(matches!(
            calls.as_slice(),
            [RouterCall::CloseDialog(Some(
                PriceSourcesOutcome::SourceSaved { .. }
            ))]
        ));
        assert!(!format!("{:?}", form.view_model()).contains("k3y"));
        let saved = custom_records(&sources);
        assert!(matches!(
            saved[0].endpoint.as_ref().expect("a request").auth,
            PriceSourceAuth::ApiKey { .. }
        ));
    }

    /// CoinGecko's Edit form with its key field focused.
    fn coingecko_key_focused() -> (Rc<InMemoryPriceSourcesFile>, PriceSourceFormPresenter) {
        let (_, shared, sources) = sourced();
        let mut form = PriceSourceFormPresenter::edit(
            Some(shared),
            sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::ApiKey)],
        );
        (sources, form)
    }

    fn edit(edit: TextEdit) -> PriceSourceFormEvent {
        PriceSourceFormEvent::Input(DialogInput::Text(edit))
    }

    fn type_key(text: &str) -> Vec<PriceSourceFormEvent> {
        text.chars()
            .map(|ch| PriceSourceFormEvent::Input(DialogInput::Text(TextEdit::Insert(ch))))
            .collect()
    }

    fn key_field(form: &PriceSourceFormPresenter) -> TextFieldView {
        form.view_model().api_key.expect("a keyed source").field
    }

    fn saved_key(
        sources: &Rc<InMemoryPriceSourcesFile>,
        form: &mut PriceSourceFormPresenter,
    ) -> String {
        send(form, vec![PriceSourceFormEvent::Input(DialogInput::Submit)]);
        sources.exposed()[&COINGECKO].clone()
    }

    const DOT: &str = "\u{2022}";

    #[test]
    fn the_key_types_at_a_caret_drawn_among_its_dots() {
        let (sources, mut form) = coingecko_key_focused();
        let mut events = type_key("CG1");
        events.push(edit(TextEdit::Left { extend: false }));
        events.extend(type_key("x"));
        send(&mut form, events);

        let field = key_field(&form);
        assert_eq!(field.text, "", "the key never reaches the view model");
        assert_eq!(field.drawn(), DOT.repeat(4));
        assert_eq!(field.caret, 3 * DOT.len(), "after the inserted x");
        send(&mut form, vec![edit(TextEdit::Left { extend: true })]);
        assert_eq!(
            key_field(&form).selection(),
            Some(2 * DOT.len()..3 * DOT.len())
        );
        assert_eq!(saved_key(&sources, &mut form), "CGx1");
    }

    #[test]
    fn a_pasted_key_arrives_without_its_trailing_newline_and_spaces() {
        let (sources, mut form) = coingecko_key_focused();
        send(
            &mut form,
            vec![edit(TextEdit::Paste("  CG-demo \n".into()))],
        );

        assert_eq!(key_field(&form).drawn(), DOT.repeat(7));
        assert_eq!(saved_key(&sources, &mut form), "CG-demo");
    }

    #[test]
    fn select_all_then_a_paste_replaces_the_whole_key() {
        let (sources, mut form) = coingecko_key_focused();
        let mut events = type_key("old");
        events.push(edit(TextEdit::SelectAll));
        events.push(edit(TextEdit::Paste("CG-new".into())));
        send(&mut form, events);

        assert_eq!(saved_key(&sources, &mut form), "CG-new");
    }

    #[test]
    fn a_word_delete_over_a_hidden_key_clears_it_to_the_start() {
        let (_, mut form) = coingecko_key_focused();
        let mut events = type_key("CG-ab_cd.ef");
        events.push(edit(TextEdit::DeleteWordBack));
        send(&mut form, events);

        assert_eq!(key_field(&form).drawn(), "");
    }

    #[test]
    fn a_cut_of_a_hidden_key_is_refused_on_the_status_line_and_keeps_the_key() {
        let (sources, mut form) = coingecko_key_focused();
        let mut events = type_key("CG1");
        events.push(edit(TextEdit::SelectAll));
        events.push(edit(TextEdit::Cut));
        let calls = send(&mut form, events);

        assert_eq!(
            calls,
            [RouterCall::Notice(Notice::Status(
                "The API key is hidden: show it to copy or cut.".to_string()
            ))]
        );
        assert_eq!(key_field(&form).drawn(), DOT.repeat(3));
        assert_eq!(saved_key(&sources, &mut form), "CG1");
    }

    /// The text field the form draws focused on `form`'s focused field: the API key's while it
    /// takes typing, else the view model's own.
    fn drawn_text_field(form: &PriceSourceFormPresenter) -> Option<TextFieldView> {
        let view = form.view_model();
        if view.focused == PriceSourceField::ApiKey {
            return view
                .api_key
                .filter(|key| key.enabled && key.field.focused)
                .map(|key| key.field);
        }
        view.text_field(view.focused).cloned()
    }

    #[test]
    fn its_text_field_is_the_focused_one_as_drawn_on_every_field_of_both_forms() {
        let (_, shared, sources) = sourced();
        let mut custom =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(
            &mut custom,
            vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
        );
        let (_, coingecko) = coingecko_key_focused();

        for mut form in [custom, coingecko] {
            let fields = form.view_model().fields;
            assert!(fields.len() > 2, "both forms have fields past the name");
            for field in fields {
                send(&mut form, vec![PriceSourceFormEvent::Focus(field)]);
                assert_eq!(form.text_field(), drawn_text_field(&form), "{field:?}");
            }
        }
    }

    #[test]
    fn its_text_field_names_the_focused_field_and_none_for_a_select() {
        let (_, shared, sources) = sourced();
        let mut form =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        let field = form.text_field().expect("the name opens focused");
        assert_eq!(field.label, "Name");
        assert!(field.focused);
        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::Updates)],
        );
        assert_eq!(form.text_field(), None);
        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::Address)],
        );
        assert_eq!(
            form.text_field().map(|field| field.label).as_deref(),
            Some("Address")
        );

        let (_, coingecko) = coingecko_key_focused();
        let key = coingecko.text_field().expect("the API key is focused");
        assert!(key.secret.is_some(), "the key is a hidden field");
    }

    #[test]
    fn a_paste_replaces_the_selection_in_every_text_field_and_drops_a_trailing_newline() {
        let (_, mut form) = coingecko_key_focused();
        send(
            &mut form,
            vec![
                PriceSourceFormEvent::Focus(PriceSourceField::Name),
                edit(TextEdit::SelectAll),
                edit(TextEdit::Paste("Gecko\n".into())),
                edit(TextEdit::Insert('!')),
            ],
        );
        let name = form.view_model().name;
        assert_eq!(name.text, "Gecko!");
        assert_eq!(name.caret, 6);

        let (_, shared, sources) = sourced();
        let mut custom =
            PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
        send(
            &mut custom,
            vec![
                PriceSourceFormEvent::Focus(PriceSourceField::PricePath),
                edit(TextEdit::Paste("/data/close".into())),
                edit(TextEdit::WordLeft { extend: true }),
                edit(TextEdit::Paste("price ".into())),
            ],
        );
        let endpoint = custom.view_model().endpoint.expect("a Custom form");
        assert_eq!(endpoint.price_path.text, "/data/price", "close replaced");
    }

    /// CoinGecko's Edit form over a saved key, so Remove key shows, its key field focused.
    fn coingecko_over_a_saved_key() -> PriceSourceFormPresenter {
        let (_, mut form) = coingecko_key_focused();
        let mut events = type_key("CG-saved");
        events.push(PriceSourceFormEvent::Input(DialogInput::Submit));
        send(&mut form, events);
        let mut form = PriceSourceFormPresenter::edit(
            form.ports.clone(),
            form.sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::ApiKey)],
        );
        form
    }

    fn input(input: DialogInput) -> PriceSourceFormEvent {
        PriceSourceFormEvent::Input(input)
    }

    fn eye(form: &PriceSourceFormPresenter) -> KeyEyeView {
        form.view_model().api_key.expect("a keyed source").eye
    }

    fn shown(form: &PriceSourceFormPresenter) -> bool {
        key_field(form).secret == Some(SecretView::Shown)
    }

    #[test]
    fn tab_runs_from_the_key_box_to_its_eye_then_remove_key() {
        let mut form = coingecko_over_a_saved_key();
        let fields = form.view_model().fields;
        let at = fields
            .iter()
            .position(|field| *field == PriceSourceField::ApiKey)
            .unwrap();
        assert_eq!(
            fields[at..at + 3],
            [
                PriceSourceField::ApiKey,
                PriceSourceField::ShowKey,
                PriceSourceField::RemoveKey
            ]
        );

        send(&mut form, vec![input(DialogInput::NextField)]);
        assert_eq!(form.view_model().focused, PriceSourceField::ShowKey);
        assert!(eye(&form).focused);
        assert!(!key_field(&form).focused);
        send(&mut form, vec![input(DialogInput::NextField)]);
        assert_eq!(form.view_model().focused, PriceSourceField::RemoveKey);
        send(&mut form, vec![input(DialogInput::PreviousField)]);
        assert_eq!(form.view_model().focused, PriceSourceField::ShowKey);
    }

    #[test]
    fn space_or_enter_on_the_eye_shows_the_typed_key_and_a_shown_key_cuts() {
        let (sources, mut form) = coingecko_key_focused();
        let mut events = type_key("CG1");
        events.push(input(DialogInput::NextField));
        events.push(input(DialogInput::Text(TextEdit::Insert(' '))));
        send(&mut form, events);

        assert!(shown(&form));
        assert!(eye(&form).shown);
        assert_eq!(key_field(&form).text, "CG1");
        assert_eq!(key_field(&form).drawn(), "CG1");

        send(&mut form, vec![input(DialogInput::Select)]);
        assert!(!shown(&form), "Enter hides it again");
        assert_eq!(key_field(&form).text, "");
        assert_eq!(form.view_model().focused, PriceSourceField::ShowKey);

        send(
            &mut form,
            vec![
                input(DialogInput::Select),
                input(DialogInput::PreviousField),
                edit(TextEdit::SelectAll),
                edit(TextEdit::Cut),
            ],
        );
        assert_eq!(key_field(&form).drawn(), "", "a shown key cuts");
        type_and_save(&sources, &mut form, "CG2");
    }

    /// Types `text` into the focused key box and saves, checking what Save stored.
    fn type_and_save(
        sources: &Rc<InMemoryPriceSourcesFile>,
        form: &mut PriceSourceFormPresenter,
        text: &str,
    ) {
        send(form, type_key(text));
        assert_eq!(saved_key(sources, form), text);
    }

    #[test]
    fn a_click_on_the_eye_shows_the_key_and_another_hides_it() {
        let (_, mut form) = coingecko_key_focused();
        let click = || {
            vec![
                PriceSourceFormEvent::Focus(PriceSourceField::ShowKey),
                edit(TextEdit::Reveal),
            ]
        };
        let mut events = type_key("CG1");
        events.push(PriceSourceFormEvent::Focus(PriceSourceField::Name));
        events.extend(click());
        send(&mut form, events);
        assert!(shown(&form));
        assert_eq!(form.view_model().focused, PriceSourceField::ShowKey);

        send(&mut form, click());
        assert!(!shown(&form));
    }

    #[test]
    fn moving_between_the_key_box_and_its_eye_keeps_the_key_shown() {
        let (_, mut form) = coingecko_key_focused();
        let mut events = type_key("CG1");
        events.push(input(DialogInput::NextField));
        events.push(input(DialogInput::Text(TextEdit::Insert(' '))));
        events.push(input(DialogInput::PreviousField));
        send(&mut form, events);
        assert!(shown(&form), "back on the box");
        assert_eq!(key_field(&form).text, "CG1");

        send(
            &mut form,
            vec![PriceSourceFormEvent::Focus(PriceSourceField::ShowKey)],
        );
        assert!(shown(&form), "clicked onto the eye");
    }

    #[test]
    fn leaving_the_key_box_and_its_eye_hides_the_key_again() {
        let mut form = coingecko_over_a_saved_key();
        let show = vec![
            PriceSourceFormEvent::Focus(PriceSourceField::ShowKey),
            input(DialogInput::Text(TextEdit::Insert(' '))),
        ];
        for (leave, to) in [
            (input(DialogInput::NextField), PriceSourceField::RemoveKey),
            (
                PriceSourceFormEvent::Focus(PriceSourceField::Name),
                PriceSourceField::Name,
            ),
        ] {
            send(&mut form, show.clone());
            assert!(eye(&form).shown);
            send(&mut form, vec![leave]);
            assert_eq!(form.view_model().focused, to);
            assert!(!eye(&form).shown, "hidden on leaving for {to:?}");
        }

        send(
            &mut form,
            vec![
                PriceSourceFormEvent::Focus(PriceSourceField::ApiKey),
                input(DialogInput::NextField),
                input(DialogInput::Text(TextEdit::Insert(' '))),
                input(DialogInput::PreviousField),
                input(DialogInput::PreviousField),
            ],
        );
        assert_eq!(form.view_model().focused, PriceSourceField::Updates);
        assert!(!eye(&form).shown, "Shift+Tab past the box hides it");
    }

    #[test]
    fn closing_the_dialog_hides_the_key_and_every_opening_starts_hidden() {
        let (sources, mut form) = coingecko_key_focused();
        let mut events = type_key("CG1");
        events.push(input(DialogInput::NextField));
        events.push(input(DialogInput::Text(TextEdit::Insert(' '))));
        events.push(PriceSourceFormEvent::Cancel);
        send(&mut form, events);
        assert!(!shown(&form), "hidden on Cancel");

        send(
            &mut form,
            vec![
                input(DialogInput::Text(TextEdit::Insert(' '))),
                PriceSourceFormEvent::Confirm,
            ],
        );
        assert!(!shown(&form), "hidden on Save");
        assert_eq!(sources.exposed()[&COINGECKO], "CG1");

        let reopened = PriceSourceFormPresenter::edit(
            form.ports.clone(),
            form.sources.clone(),
            COINGECKO,
            DialogKeys::default(),
        )
        .unwrap();
        assert!(!eye(&reopened).shown);
    }

    #[test]
    fn showing_over_a_saved_key_with_nothing_typed_changes_only_the_eye() {
        let mut form = coingecko_over_a_saved_key();
        send(
            &mut form,
            vec![
                input(DialogInput::NextField),
                input(DialogInput::Text(TextEdit::Insert(' '))),
            ],
        );

        assert!(eye(&form).shown);
        let field = key_field(&form);
        assert_eq!(
            field.text, "",
            "the saved key is never decrypted into the form"
        );
        assert_eq!(field.drawn(), "");
        assert_eq!(field.placeholder, "Key saved · leave blank to keep it");
    }

    #[test]
    fn the_focused_eye_leads_the_legend_with_space_and_names_what_it_does() {
        let (_, mut form) = coingecko_key_focused();
        let first = |form: &PriceSourceFormPresenter| form.view_model().hints[0].clone();
        assert_ne!(first(&form).chord, "space", "not while the box is focused");
        assert_eq!(eye(&form).label, "Show API key");

        send(&mut form, vec![input(DialogInput::NextField)]);
        assert_eq!(first(&form), Hint::new("space", "show key"));
        assert_eq!(eye(&form).label, "Show API key");

        send(
            &mut form,
            vec![input(DialogInput::Text(TextEdit::Insert(' ')))],
        );
        assert_eq!(first(&form), Hint::new("space", "hide key"));
        assert_eq!(eye(&form).label, "Hide API key");
    }

    #[test]
    fn the_tuis_field_keys_pass_over_the_eye_it_does_not_draw() {
        let (_, mut form) = coingecko_key_focused();
        send(&mut form, vec![PriceSourceFormEvent::NextField]);
        assert_ne!(form.view_model().focused, PriceSourceField::ShowKey);
        send(&mut form, vec![PriceSourceFormEvent::PrevField]);
        assert_eq!(form.view_model().focused, PriceSourceField::ApiKey);
    }

    /// Test with symbol and Test price source, through a fake transport.
    mod testing {
        use super::*;
        use crate::fake::LedgerPricesFixture;
        use crate::presenter::TestState;
        use crate::presenter::test_support::{now, prices};

        /// What these tests ask of the fixture beyond its own interface.
        trait Tested {
            fn add(&self) -> PriceSourceFormPresenter;
            fn edit(&self, id: PriceSourceId) -> PriceSourceFormPresenter;
            /// No source, key, price or fetch failure was written.
            fn wrote_nothing(&self) -> bool;
        }

        impl Tested for LedgerPricesFixture {
            fn add(&self) -> PriceSourceFormPresenter {
                PriceSourceFormPresenter::add(
                    Some(self.shared()),
                    self.shared_sources(),
                    DialogKeys::default(),
                )
                .with_testing(Some(self.fetching().clone()), self.clock())
            }

            fn edit(&self, id: PriceSourceId) -> PriceSourceFormPresenter {
                PriceSourceFormPresenter::edit(
                    Some(self.shared()),
                    self.shared_sources(),
                    id,
                    DialogKeys::default(),
                )
                .expect("an editable source")
                .with_testing(Some(self.fetching().clone()), self.clock())
            }

            fn wrote_nothing(&self) -> bool {
                let ports = self.ports().borrow();
                let fetching = self.fetching().borrow();
                let catalogue = self.sources().catalogue();
                self.sources().records().is_empty()
                    && self.sources().exposed().is_empty()
                    && ports.units.units.iter().all(|unit| {
                        unit.link
                            .as_ref()
                            .and_then(|link| catalogue.linked(link))
                            .is_none_or(|source| {
                                fetching.unit_fetch(unit, &source).is_none()
                                    && fetching.source_fetch(&source).is_none()
                            })
                    })
                    && ports.units.units == InMemoryPorts::sample(now()).units.units
            }
        }

        fn test_view(form: &PriceSourceFormPresenter) -> TestView {
            form.view_model().test.expect("the form tests")
        }

        #[test]
        fn a_pasted_symbol_reaches_the_test_and_replaces_its_selection() {
            let on = prices();
            let mut form = on.add();
            send(&mut form, filled());
            send(
                &mut form,
                vec![
                    PriceSourceFormEvent::Focus(PriceSourceField::Symbol),
                    edit(TextEdit::Paste(" VAS.AX\n".into())),
                    edit(TextEdit::Left { extend: true }),
                    edit(TextEdit::Left { extend: true }),
                    edit(TextEdit::Paste("US".into())),
                ],
            );

            let symbol = test_view(&form).symbol;
            assert_eq!(symbol.text, "VAS.US");
            assert_eq!(symbol.caret, 6);
            assert!(
                test_view(&form).enabled,
                "the pasted symbol is ready to test"
            );
        }

        #[test]
        fn test_waits_for_the_fields_it_needs_and_says_which() {
            let on = prices();
            let mut form = on.add();
            let view = test_view(&form);
            assert_eq!(view.button, "Test");
            assert_eq!(
                view.symbol.text, "",
                "a Custom source's symbol starts empty"
            );
            assert!(!view.enabled);
            assert_eq!(view.help, "Fill in Address to test.");
            assert_eq!(view.note, "A test writes nothing.");

            send(&mut form, filled());
            assert_eq!(test_view(&form).help, "Type a symbol to test.");
            send(
                &mut form,
                [
                    typed(PriceSourceField::Symbol, "VAS.AX"),
                    vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
                ]
                .concat(),
            );
            assert_eq!(test_view(&form).help, "Fill in Key parameter to test.");
            send(&mut form, typed(PriceSourceField::KeyParam, "apikey"));
            let view = test_view(&form);
            assert_eq!(view.help, "Type an API key to test.");
            assert!(!view.enabled);
            assert!(!form.view_model().fields.contains(&PriceSourceField::Test));

            send(&mut form, vec![PriceSourceFormEvent::Test]);
            assert!(
                on.transport().requests().is_empty(),
                "nothing is sent while off"
            );
        }

        #[test]
        fn test_hands_the_forms_unsaved_values_to_the_test_and_shows_its_result() {
            let mut on = prices();
            let mut form = on.add();
            let mut events = filled();
            events.extend(
                [
                    typed(PriceSourceField::Symbol, "VAS.AX"),
                    vec![PriceSourceFormEvent::Auth(AuthChoice::ApiKey)],
                    typed(PriceSourceField::KeyParam, "apikey"),
                    key_typed("s3cr3t"),
                ]
                .concat(),
            );
            send(&mut form, events);
            let view = test_view(&form);
            assert!(view.enabled);
            assert_eq!(view.help, "Quoted in AUD, the base unit.");

            send(
                &mut form,
                vec![
                    PriceSourceFormEvent::Focus(PriceSourceField::Test),
                    PriceSourceFormEvent::Input(DialogInput::Select),
                ],
            );
            let requests = on.transport().requests();
            let [(_, request)] = requests.as_slice() else {
                panic!("one test request, not {requests:?}");
            };
            assert_eq!(
                request.url, "https://www.alphavantage.co/query?symbol=VAS.AX",
                "the form's unsaved values"
            );
            let view = test_view(&form);
            assert_eq!(view.button, "Testing…");
            assert!(!view.enabled);
            assert_eq!(
                view.result.map(|result| (result.state, result.heading)),
                Some((TestState::Testing, "Testing…".to_string()))
            );

            let notices = on.land(
                on.transport()
                    .answer_last(200, r#"{"Global Quote":{"05. price":"101.8400"}}"#),
            );
            assert!(notices.is_empty(), "a form's test raises no Toast");
            let result = test_view(&form).result.expect("landed");
            assert_eq!(result.state, TestState::Found);
            assert_eq!(
                result.unsaved, None,
                "a new source has nothing saved to differ from"
            );
            assert!(on.wrote_nothing());
        }

        #[test]
        fn an_edited_source_is_tested_with_its_stored_key_and_tagged_with_unsaved_changes() {
            let mut on = prices();
            let id = keyed_source(on.sources(), &on.shared());
            let mut form = on.edit(id);
            send(
                &mut form,
                [
                    typed(PriceSourceField::Symbol, "VAS.AX"),
                    vec![PriceSourceFormEvent::Test],
                ]
                .concat(),
            );
            on.land(
                on.transport()
                    .answer_last(200, r#"{"Global Quote":{"05. price":"1"}}"#),
            );
            assert_eq!(test_view(&form).result.unwrap().unsaved, None, "as saved");
            let requests = on.transport().requests();
            assert_eq!(
                requests[0]
                    .1
                    .key
                    .as_ref()
                    .map(|key| key.value.expose_secret().to_string()),
                Some("k3y".to_string()),
                "blank uses the stored key"
            );

            send(
                &mut form,
                [
                    typed(PriceSourceField::PricePath, "/Global Quote/5. price"),
                    vec![PriceSourceFormEvent::Test],
                ]
                .concat(),
            );
            on.land(
                on.transport()
                    .answer_last(200, r#"{"Global Quote":{"5. price":"1"}}"#),
            );
            assert_eq!(
                test_view(&form).result.unwrap().unsaved.as_deref(),
                Some("with unsaved changes")
            );
            assert_eq!(
                custom_records(on.sources())[0]
                    .endpoint
                    .as_ref()
                    .expect("a request")
                    .price_path
                    .as_ref(),
                "/Global Quote/05. price",
                "a test saves nothing"
            );
        }

        /// Source `id`'s Edit form with no Ledger open, testing through the fixture's fetching.
        fn edit_with_no_ledger(
            on: &LedgerPricesFixture,
            id: PriceSourceId,
        ) -> PriceSourceFormPresenter {
            PriceSourceFormPresenter::edit(None, on.shared_sources(), id, DialogKeys::default())
                .expect("an editable source")
                .with_testing(Some(on.fetching().clone()), on.clock())
        }

        #[test]
        fn each_built_ins_symbol_starts_on_a_popular_one_frankfurters_on_eur_when_quoted_in_usd() {
            let on = prices();
            let symbol = |form: &PriceSourceFormPresenter| test_view(form).symbol.text;

            assert_eq!(symbol(&on.edit(COINGECKO)), "bitcoin");
            assert_eq!(symbol(&on.edit(crate::YAHOO_FINANCE)), "AAPL");
            assert_eq!(
                symbol(&on.edit(crate::FRANKFURTER)),
                "USD",
                "quoted in the sample's AUD"
            );
            assert_eq!(
                symbol(&edit_with_no_ledger(&on, crate::FRANKFURTER)),
                "EUR",
                "quoted in en-US's USD, which can't be priced in itself"
            );
        }

        #[test]
        fn a_built_ins_test_prices_its_symbol_field_in_the_base_unit_and_shows_no_response() {
            let mut on = prices();
            let mut form = on.edit(COINGECKO);
            let view = test_view(&form);
            assert_eq!(view.button, "Test");
            assert_eq!(view.help, "Quoted in AUD, the base unit.");
            let fields = form.view_model().fields;
            assert!(fields.ends_with(&[PriceSourceField::Symbol, PriceSourceField::Test]));

            send(
                &mut form,
                [
                    typed(PriceSourceField::Symbol, " ethereum "),
                    vec![PriceSourceFormEvent::Test],
                ]
                .concat(),
            );
            assert_eq!(
                on.transport().urls(),
                ["https://api.coingecko.com/api/v3/simple/price?ids=ethereum&vs_currencies=aud"]
            );
            on.land(on.transport().answer_last(404, "{}"));
            let result = test_view(&form).result.expect("landed");
            assert_eq!(result.heading, "Not found");
            assert_eq!(result.response, None, "a built-in's path is code");
            assert!(on.wrote_nothing());

            let yahoo = test_view(&on.edit(crate::YAHOO_FINANCE));
            assert!(
                yahoo.enabled,
                "a test reads no Units, so one no Unit uses runs too"
            );
        }

        #[test]
        fn test_is_off_while_the_symbol_is_empty() {
            let on = prices();
            let mut form = on.edit(COINGECKO);
            send(&mut form, typed(PriceSourceField::Symbol, ""));
            let view = test_view(&form);
            assert!(!view.enabled);
            assert_eq!(view.help, "Type a symbol to test.");
            assert!(!form.view_model().fields.contains(&PriceSourceField::Test));
        }

        #[test]
        fn with_no_ledger_open_a_test_is_quoted_in_the_locales_currency() {
            let mut on = prices();
            let mut form = edit_with_no_ledger(&on, COINGECKO);
            assert_eq!(
                test_view(&form).help,
                "Quoted in USD, your locale's currency, with no ledger open."
            );

            send(&mut form, vec![PriceSourceFormEvent::Test]);
            assert_eq!(
                on.transport().urls(),
                ["https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=usd"]
            );
            on.land(
                on.transport()
                    .answer_last(200, r#"{"bitcoin":{"usd":97000.5}}"#),
            );
            // A built-in with a history request asks it once the price passes.
            on.land(on.transport().answer_last(200, r#"{"prices":[]}"#));
            let result = test_view(&form).result.expect("landed");
            assert_eq!(result.state, TestState::Found);
            assert!(
                result
                    .detail
                    .starts_with("bitcoin · 97,000.50 USD · tested "),
                "{}",
                result.detail
            );
            assert!(on.wrote_nothing());
        }

        #[test]
        fn a_typed_symbol_is_never_saved() {
            let on = prices();
            let mut form = on.edit(COINGECKO);
            let mut events = typed(PriceSourceField::Symbol, "ethereum");
            events.push(PriceSourceFormEvent::Confirm);
            let calls = send(&mut form, events);
            assert!(
                calls
                    .iter()
                    .any(|call| matches!(call, RouterCall::CloseDialog(Some(_)))),
                "{calls:?}"
            );

            assert_eq!(test_view(&on.edit(COINGECKO)).symbol.text, "bitcoin");
            assert!(
                !format!("{:?}", on.sources().records()).contains("ethereum"),
                "the symbol is no part of the saved source"
            );
        }

        #[test]
        fn the_usage_notice_counts_active_units_and_is_hidden_with_no_ledger_open() {
            let on = prices();
            assert_eq!(
                on.edit(COINGECKO).view_model().usage.as_deref(),
                Some("Values 1 unit: BTC.")
            );
            for unit in &mut on.ports().borrow_mut().units.units {
                unit.is_active = unit.code != "BTC";
            }
            assert_eq!(
                on.edit(COINGECKO).view_model().usage.as_deref(),
                Some("No units use this source."),
                "a deactivated Unit isn't counted"
            );
            assert_eq!(edit_with_no_ledger(&on, COINGECKO).view_model().usage, None);
        }

        #[test]
        fn without_the_clients_fetching_the_form_offers_no_test() {
            let (_, shared, sources) = sourced();
            let form =
                PriceSourceFormPresenter::add(Some(shared), sources.clone(), DialogKeys::default());
            assert_eq!(form.view_model().test, None);
        }
    }
}
