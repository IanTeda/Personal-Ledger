//! The Units Settings page's Units table: its selection, the row menu, and where a confirmed
//! Dialog's outcome lands (a Toast, or ACTIVITY while the detail pane is docked). The Price
//! Sources table beside it is `lib-prices`' Presenter, a Unit's pricing actions (fetch, test, add
//! or open its source) leave the page through [`UnitsRouter`], which each Client answers over
//! `lib-prices`, and what the page shows of pricing it reads through [`UnitPricing`] (ADR-0077's
//! amendment "what lib-units sees of pricing").

use std::rc::Rc;

use lib_core::{Clock, Timestamp, UnitId};
use lib_list_cursor::{Step, resolve, step_id};
use lib_locale::Label as _;
use lib_locale::format::{ago, format_time_minutes};
use lib_toast::{Notice, ToastKind};
use lib_viper::keymap::{
    Binding, DELETE, EDIT, KeyBindingConfig, KeyBound, Keymap, MOVE_DOWN, MOVE_UP, NEW,
};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Hint, count};

use super::fetch_text::retry_text;
use super::price_history::{HistoryInput, PriceHistory, price_history};
use super::unit_prices::{UnitPricesEvent, UnitPricesPresenter, UnitPricesViewModel};
/// A Unit with how this device prices it, read once for the page's checks.
pub(super) struct PricedUnit<'a> {
    pub(super) unit: &'a UnitRow,
    pub(super) state: PricingState,
}

use super::units_pane::{DetailPane, PaneInput, amount, unit_pane};
use super::{UnitChange, UnitsOutcome, joined};
use crate::interactor::ReactivateUnit;
use crate::keymap::{
    DESKTOP_UNITS_PAGE_BINDINGS, FETCH_NOW, NEXT_TABLE, OPEN, SET_PRICE, TEST_SOURCE,
    UNITS_PAGE_BINDINGS, unit_prices_keymap,
};
use crate::protocols::{SharedPorts, UnitPricing, UnitsDialog, UnitsRouter};
use crate::{PricingSource, PricingState, UnitBackfill, UnitFetch, UnitRow, msg, units_by_code};

/// A row of the Units table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitsRow {
    Unit(UnitId),
}

impl UnitsRow {
    fn unit(self) -> UnitId {
        match self {
            Self::Unit(id) => id,
        }
    }
}

/// An action a row offers, in its menu and through its keys: a Unit's on the Units table, a Price
/// Source's on the Price Sources table.
///
/// The three source variants (`TestSource`, `EditSource`, `DeleteSource`) stay here, though only
/// `lib-prices` acts on them: `MenuEntry`, `RowMenu` and the detail pane's buttons are the
/// row-menu vocabulary both tables and both Clients' renderers draw, so the variants move with
/// that vocabulary (#1874).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// Opens the Unit prices view.
    Prices,
    EditUnit,
    SetPrice,
    /// Fetch price now: on a Unit its price, on a Price Source every Unit it values.
    FetchNow,
    ReactivateUnit,
    DeleteUnit,
    TestSource,
    EditSource,
    DeleteSource,
}

impl MenuAction {
    /// A Unit's actions in menu order, the destructive one last, `state` how it is priced on this
    /// device. Every Unit offers its prices first. A Unit priced by hand (no
    /// source, or a source with no request) offers Set price, since nothing else prices it; a
    /// deactivated Unit offers Reactivate, since it is hidden from the pickers until then. With
    /// `fetching`, an active Unit on a source this device has with a request offers Fetch price
    /// now, ahead of Delete.
    pub(super) fn for_unit(
        unit: &UnitRow,
        state: &PricingState,
        fetching: bool,
        is_base: bool,
    ) -> Vec<Self> {
        let mut actions = vec![Self::Prices, Self::EditUnit];
        // The base Unit has no price, since everything is valued in it: neither route offers one.
        if state.priced_by_hand() && !is_base {
            actions.push(Self::SetPrice);
        }
        if !unit.is_active {
            actions.push(Self::ReactivateUnit);
        } else if fetching && !is_base && state.fetched().is_some() {
            actions.push(Self::FetchNow);
        }
        actions.push(Self::DeleteUnit);
        actions
    }

    fn label(self) -> String {
        match self {
            Self::Prices => msg::units_menu_prices(),
            Self::EditUnit => msg::units_menu_edit_unit(),
            Self::SetPrice => msg::units_menu_set_price(),
            Self::FetchNow => msg::units_menu_fetch(),
            Self::ReactivateUnit => msg::units_menu_reactivate_unit(),
            Self::DeleteUnit => msg::units_menu_delete_unit(),
            Self::TestSource => msg::units_menu_test_source(),
            Self::EditSource => msg::units_menu_edit_source(),
            Self::DeleteSource => msg::units_menu_delete_source(),
        }
    }

    /// The label its detail pane button shows, shorter than the menu's.
    pub fn pane_label(self) -> String {
        match self {
            Self::Prices => msg::units_pane_prices(),
            Self::EditUnit => msg::units_pane_edit_unit(),
            Self::SetPrice => msg::units_pane_set_price(),
            Self::FetchNow => msg::units_pane_fetch(),
            Self::ReactivateUnit => msg::units_pane_reactivate_unit(),
            Self::DeleteUnit => msg::units_pane_delete_unit(),
            Self::TestSource => msg::units_pane_test(),
            Self::EditSource => msg::units_pane_edit_source(),
            Self::DeleteSource => msg::units_pane_delete_source(),
        }
    }

    /// A stable name (`edit-unit`), for a Client's element ids and tests.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Prices => "prices",
            Self::EditUnit => "edit-unit",
            Self::SetPrice => "set-price",
            Self::FetchNow => "fetch-now",
            Self::ReactivateUnit => "reactivate-unit",
            Self::DeleteUnit => "delete-unit",
            Self::TestSource => "test-source",
            Self::EditSource => "edit-source",
            Self::DeleteSource => "delete-source",
        }
    }

    /// Its menu entry: its label, and whether it destroys.
    pub fn entry(self) -> MenuEntry {
        MenuEntry {
            action: self,
            label: self.label(),
            destructive: matches!(self, Self::DeleteUnit | Self::DeleteSource),
        }
    }
}

/// What the page is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitsPageEvent {
    /// `j`/`k`, `g g`, `G`, `Ctrl-d`/`Ctrl-u`: the Units table, stopping at its edges.
    Move(Step),
    /// `Tab`: the Price Sources table, which is the Client's to focus, so the page declines it.
    NextTable,
    /// A click on a row.
    Select(UnitsRow),
    /// A double-click on a row: selects it and opens its Edit Dialog.
    Activate(UnitsRow),
    /// The **+** beside the Units table, whatever is selected.
    NewUnit,
    /// The detail pane's Add price source on a Unit with no source, handed to the Client through
    /// [`UnitsRouter::add_source`].
    NewPriceSource,
    /// The detail pane's Add price source… on a Unit whose link names a source this device lacks,
    /// handed to the Client through [`UnitsRouter::add_linked_source`].
    AddLinkedSource(UnitId),
    /// A detail pane button: `action` on `row`, as its menu entry runs it.
    Action(MenuAction, UnitsRow),
    /// New, Edit, Delete and Reactivate act on the selected Unit; Edit, Delete and Reactivate on
    /// the Unit the palette named instead, when it named one, which they select.
    New,
    Edit(Option<UnitId>),
    Delete(Option<UnitId>),
    Reactivate(Option<UnitId>),
    /// `t`: a test of the selected Unit's link (none with no source), through
    /// [`UnitsRouter::test_link`].
    Test,
    /// `B`: the Set base unit Dialog, with the Unit the palette named chosen, else the base Unit.
    SetBase(Option<UnitId>),
    /// `p`: Set price on the selected Unit (the one the palette named, selected), when it is on
    /// no source; on a Unit not on this device, Add price source… for its link's name.
    SetPrice(Option<UnitId>),
    /// `f`: fetch the selected Unit's price now (or the palette's named one, selected), when its
    /// source fetches and it is active, through [`UnitsRouter::fetch_unit`].
    FetchNow(Option<UnitId>),
    /// The palette's `units fetch-all`, through [`UnitsRouter::fetch_all`].
    FetchAll,
    /// `o` or the pane's Open source: the selected Unit's source (the named one's, selected),
    /// when this device has it, through [`UnitsRouter::open_source`].
    OpenSource(Option<UnitId>),
    /// `enter`: the selected Unit's prices view.
    Open,
    /// A right-click on a row.
    OpenMenu(UnitsRow),
    CloseMenu,
    /// An entry of the open menu.
    Menu(MenuAction),
    /// Whether the detail pane is docked (X-Large), which sends outcomes to ACTIVITY.
    SetDocked(bool),
    /// The open Dialog closed, with what its confirm did or `None` when cancelled.
    DialogClosed(Option<UnitsOutcome>),
    /// A key or click on the Unit prices view, which the page hands the view while it shows.
    Prices(UnitPricesEvent),
}

impl UnitsPageEvent {
    /// The Unit the palette named, when the event names one.
    pub fn named(&self) -> Option<UnitId> {
        match self {
            Self::Edit(named)
            | Self::Delete(named)
            | Self::Reactivate(named)
            | Self::SetBase(named)
            | Self::SetPrice(named)
            | Self::FetchNow(named)
            | Self::OpenSource(named) => *named,
            _ => None,
        }
    }
}

/// The page as drawn. Not `Eq`: the prices view's chart is drawn from plain numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitsPageViewModel {
    /// The heading's meta: `3 units · synced`.
    pub scope: String,
    pub unit_columns: UnitColumns,
    pub units: Vec<UnitLine>,
    /// The legend under the Units table for the ◆ that marks the base Unit.
    pub base_legend: String,
    /// The status-line legend, as `(chord, action)`.
    pub hints: Vec<Hint>,
    /// What the selected row offers, for the detail pane's buttons.
    pub selected_actions: Vec<MenuEntry>,
    pub menu: Option<RowMenu>,
    pub docked: bool,
    /// This session's Unit outcomes, newest first, while docked.
    pub activity: Vec<ActivityLine>,
    /// The detail pane, while docked.
    pub pane: Option<DetailPane>,
    pub open_dialog: Option<UnitsDialog>,
    /// The Unit prices view, while it shows in place of the tables and the detail pane.
    pub prices: Option<UnitPricesViewModel>,
    /// PRICE HISTORY: the selected Unit's; `None` with no Units.
    pub history: Option<PriceHistory>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitColumns {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub price_source: String,
    pub last: String,
    pub flags: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitLine {
    pub id: UnitId,
    pub code: String,
    pub name: String,
    /// The Unit Kind's label.
    pub kind: String,
    /// The name of the Price Source the Unit's link names, marked *not on this device* when this
    /// device lacks it; `—` for a Unit with no source.
    pub price_source: String,
    /// Whether this device lacks the source its link names: never fetched, backfilled or Out of
    /// date, as a Unit with no source isn't.
    pub not_on_device: bool,
    /// The newest Weekly Price's close in the quote Unit at its Precision, `148,212.40 aud`, or —
    /// with none.
    pub last_price: String,
    /// How long ago that price was written, `5 minutes ago`; `None` with no price.
    pub last_age: Option<String>,
    /// Whether that price is Out of date, which draws its age in the warning colour.
    pub out_of_date: bool,
    pub is_base: bool,
    /// `base` for the base Unit.
    pub base_flag: Option<String>,
    /// `inactive` for a deactivated Unit, which is drawn dimmed.
    pub inactive_tag: Option<String>,
    /// `fetch failed` while this Client's last fetch of the Unit failed, at either level.
    pub fetch_failed_tag: Option<String>,
    /// `price due` for an Out of date Unit on a request-less source, which no fetch fails on.
    pub not_priced_tag: Option<String>,
    /// The kind, then the flags that apply: `Currency · base`.
    pub kind_meta: String,
    /// The base, inactive, fetch failed and price due flags that apply, `base · inactive`; empty for none.
    pub flags: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub action: MenuAction,
    pub label: String,
    pub destructive: bool,
}

/// The menu open on a row, its entries in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowMenu {
    pub row: UnitsRow,
    pub entries: Vec<MenuEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    /// The local time it landed, `HH:MM`.
    pub time: String,
    pub text: String,
}

impl ActivityLine {
    /// Puts `text` at the top of `activity`, newest first, at `clock`'s local time.
    pub fn log(activity: &mut Vec<Self>, clock: &Clock, text: String) {
        let time = format_time_minutes(clock.local_time(clock.now()).time());
        activity.insert(0, Self { time, text });
    }
}

/// An outcome landed on a table: into its ACTIVITY, newest first, while its detail pane is docked
/// and so already in view beside the row, else as a Toast (DESKTOP-125).
pub(super) fn land<N: lib_toast::Notify + ?Sized>(
    activity: &mut Vec<ActivityLine>,
    docked: bool,
    clock: &Clock,
    outcome: &UnitsOutcome,
    notify: &mut N,
) {
    if docked {
        ActivityLine::log(activity, clock, outcome.activity());
    } else if let Some(text) = outcome.toast() {
        notify.notify(Notice::Toast(ToastKind::Success, text));
    }
}

pub struct UnitsPagePresenter {
    ports: SharedPorts,
    /// What the page shows of pricing, and whether it offers fetching at all.
    pricing: Rc<dyn UnitPricing>,
    clock: Clock,
    /// The bindings the keymap is built from, which a rebind builds again.
    bindings: &'static [Binding<UnitsPageEvent>],
    keymap: Keymap<UnitsPageEvent>,
    /// It may name a row that is gone, so it is read through [`Self::selection`].
    selected: Option<UnitsRow>,
    menu: Option<UnitsRow>,
    docked: bool,
    activity: Vec<ActivityLine>,
    open_dialog: Option<UnitsDialog>,
    /// The Unit prices view, while it shows in place of the tables: a state of the page, which
    /// opens it on `MenuAction::Prices` and closes it on the view's `UnitPricesEvent::Back`. The
    /// Client's Router is not told: it draws the view from the view model.
    prices: Option<UnitPricesPresenter>,
    /// The keys the prices view is built with, so its legend shows the chords the Client binds.
    prices_keymap: Keymap<UnitPricesEvent>,
    /// The page's keys while the prices view shows ([`Self::prices_keys`]).
    prices_keys: Keymap<UnitsPageEvent>,
}

impl UnitsPagePresenter {
    /// The page and its prices view with their keys built from `config`, as
    /// [`PagePresenter::rebind`] builds them later.
    pub fn new(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        config: &KeyBindingConfig,
    ) -> Self {
        Self::over(ports, pricing, clock, UNITS_PAGE_BINDINGS, config)
    }

    /// The Desktop's page: [`Self::new`] without the Price Sources table's `t` and `tab`, since
    /// Price Sources have a Settings page of their own (#1859).
    pub fn for_settings(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        config: &KeyBindingConfig,
    ) -> Self {
        Self::over(ports, pricing, clock, DESKTOP_UNITS_PAGE_BINDINGS, config)
    }

    fn over(
        ports: SharedPorts,
        pricing: Rc<dyn UnitPricing>,
        clock: Clock,
        bindings: &'static [Binding<UnitsPageEvent>],
        config: &KeyBindingConfig,
    ) -> Self {
        let (keymap, prices_keymap, prices_keys) = Self::keymaps(bindings, config);
        Self {
            bindings,
            prices_keys,
            ports,
            pricing,
            clock,
            keymap,
            selected: None,
            menu: None,
            docked: false,
            activity: Vec::new(),
            open_dialog: None,
            prices: None,
            prices_keymap,
        }
    }

    /// The page's keys from `bindings`, the prices view's, and the page's while the prices view
    /// shows, from `config`.
    fn keymaps(
        bindings: &[Binding<UnitsPageEvent>],
        config: &KeyBindingConfig,
    ) -> (
        Keymap<UnitsPageEvent>,
        Keymap<UnitPricesEvent>,
        Keymap<UnitsPageEvent>,
    ) {
        let keymap = Keymap::new(bindings, config);
        let prices_keymap = unit_prices_keymap(config);
        let prices_keys = Self::prices_keys(&keymap, &prices_keymap);
        (keymap, prices_keymap, prices_keys)
    }

    /// Whether the Unit prices view shows in place of the tables.
    pub fn prices_open(&self) -> bool {
        self.prices.is_some()
    }

    /// The page's keys while the prices view shows: only the view's chords bind, each sending
    /// [`UnitsPageEvent::Prices`]. The page's own commands keep their names but lose their
    /// chords, and come first, so a palette Command reaches the page's event by name, which
    /// [`PagePresenter::shows`] closes the view ahead of, as it did before the view was the
    /// page's (`units.set_price` among them, which both bind).
    fn prices_keys(
        page: &Keymap<UnitsPageEvent>,
        prices: &Keymap<UnitPricesEvent>,
    ) -> Keymap<UnitsPageEvent> {
        page.scoped(|_| false)
            .chain(prices.map(UnitsPageEvent::Prices))
    }

    /// Shows `unit`'s prices view in place of the tables, the selection kept for the way back.
    fn open_prices(&mut self, unit: UnitId) {
        self.prices = Some(UnitPricesPresenter::new(
            self.ports.clone(),
            self.pricing.clone(),
            self.clock.clone(),
            self.prices_keymap.clone(),
            unit,
        ));
    }
}

impl Presenter for UnitsPagePresenter {
    type Event = UnitsPageEvent;
    type ViewModel = UnitsPageViewModel;
    type Router<'r> = dyn UnitsRouter + 'r;

    /// Handles `event`, a prices view's on the open view.
    fn handle(&mut self, event: UnitsPageEvent, router: &mut Self::Router<'_>) {
        self.handle_event(event, router);
    }

    fn view_model(&self) -> UnitsPageViewModel {
        self.view()
    }

    /// The prices view's events while it shows, `SetDocked` only for a change, and every other
    /// event of the page but `Tab`, which the Client takes to the other table.
    fn takes(&self, event: &UnitsPageEvent) -> bool {
        match event {
            UnitsPageEvent::Prices(_) => self.prices.is_some(),
            UnitsPageEvent::SetDocked(docked) => *docked != self.docked,
            UnitsPageEvent::NextTable => false,
            _ => true,
        }
    }
}

impl UnitsPagePresenter {
    fn handle_event(&mut self, event: UnitsPageEvent, router: &mut dyn UnitsRouter) {
        // Any event but the menu's own closes it, as a key or click elsewhere does.
        let menu = self.menu.take();
        match event {
            UnitsPageEvent::Move(step) => {
                let rows = self.rows();
                if let Some(row) = step_id(&rows, self.selection_in(&rows), step) {
                    self.selected = Some(row);
                }
            }
            UnitsPageEvent::NextTable | UnitsPageEvent::CloseMenu => {}
            UnitsPageEvent::Select(row) => self.selected = Some(row),
            UnitsPageEvent::Activate(row) => {
                self.selected = Some(row);
                self.run_on_selection(MenuAction::EditUnit, router);
            }
            UnitsPageEvent::New | UnitsPageEvent::NewUnit => {
                self.open(UnitsDialog::AddUnit, router);
            }
            UnitsPageEvent::NewPriceSource => router.add_source(),
            UnitsPageEvent::AddLinkedSource(id) => self.add_linked_source(id, router),
            UnitsPageEvent::Action(action, row) => self.run(action, row, router),
            UnitsPageEvent::Edit(named) => self.run_on(named, MenuAction::EditUnit, router),
            UnitsPageEvent::Delete(named) => self.run_on(named, MenuAction::DeleteUnit, router),
            UnitsPageEvent::Reactivate(named) => {
                self.run_on(named, MenuAction::ReactivateUnit, router);
            }
            UnitsPageEvent::Test => self.test(router),
            UnitsPageEvent::SetBase(Some(id)) => {
                if self.exists(id) {
                    self.selected = Some(UnitsRow::Unit(id));
                    self.open(UnitsDialog::SetBaseUnit(Some(id)), router);
                }
            }
            UnitsPageEvent::SetBase(None) => self.open(UnitsDialog::SetBaseUnit(None), router),
            UnitsPageEvent::SetPrice(named) => {
                if let Some(id) = self.target(named) {
                    if self.not_on_device(id) {
                        router.add_linked_source(id);
                    } else {
                        self.run(MenuAction::SetPrice, UnitsRow::Unit(id), router);
                    }
                }
            }
            UnitsPageEvent::FetchNow(named) => self.run_on(named, MenuAction::FetchNow, router),
            UnitsPageEvent::FetchAll => {
                if self.pricing.fetches() {
                    router.fetch_all();
                }
            }
            UnitsPageEvent::OpenSource(named) => {
                if let Some(id) = self.target(named)
                    && self.on_device_source(id)
                {
                    router.open_source(id);
                }
            }
            UnitsPageEvent::Open => self.run_on_selection(MenuAction::Prices, router),
            UnitsPageEvent::OpenMenu(row) => {
                if self.actions(row).is_some_and(|actions| !actions.is_empty()) {
                    self.selected = Some(row);
                    self.menu = Some(row);
                }
            }
            UnitsPageEvent::Menu(action) => {
                if let Some(row) = menu {
                    self.run(action, row, router);
                }
            }
            UnitsPageEvent::SetDocked(docked) => {
                self.docked = docked;
                self.menu = menu;
            }
            UnitsPageEvent::DialogClosed(outcome) => {
                let dialog = self.open_dialog.take();
                if let Some(outcome) = outcome {
                    router.notify(Notice::Changed(outcome.changed(dialog)));
                    land(
                        &mut self.activity,
                        self.docked,
                        &self.clock,
                        &outcome,
                        router,
                    );
                }
            }
            // The view's Back is the page's to act on: it closes the view, which leaves the
            // selection as it was.
            UnitsPageEvent::Prices(UnitPricesEvent::Back) => self.prices = None,
            UnitsPageEvent::Prices(event) => {
                if let Some(prices) = self.prices.as_mut() {
                    prices.handle(event, router);
                }
            }
        }
    }

    fn view(&self) -> UnitsPageViewModel {
        let ports = self.ports.borrow();
        let units = ports.units().units();
        let base = ports.base_unit().base_unit();
        let sources = self.pricing.sources();
        let pricing = &*self.pricing;
        let by_code = units_by_code(&units);
        let selection = resolve(Self::rows_of(&by_code), self.selected);
        let now = self.clock.now();
        // One source lookup per row: every check below reads the row's state.
        let rows: Vec<PricedUnit<'_>> = by_code
            .iter()
            .map(|unit| PricedUnit {
                unit,
                state: PricingState::among(unit, &sources),
            })
            .collect();
        let row_of = |id: UnitId| rows.iter().find(|row| row.unit.id == id);
        // A request-less source never fails a fetch; its Out of date Unit hasn't been priced.
        let not_priced = |unit: &UnitRow, state: &PricingState| {
            let PricingState::ByHand(source) = state else {
                return None;
            };
            if unit.id == base {
                return None;
            }
            unit.is_out_of_date(Some(source.updates), now)
                .then(msg::units_flag_price_due)
        };
        let out_of_date = |unit: &UnitRow, state: &PricingState| {
            unit.id != base && unit.is_out_of_date(state.source().map(|source| source.updates), now)
        };
        let selected = selection.and_then(|row| row_of(row.unit()));
        let history = selected.map(|PricedUnit { unit, state }| {
            price_history(
                &HistoryInput {
                    units: &units,
                    state,
                    base,
                    open_chord: self.keymap.hint_chord(OPEN),
                    today: self.clock.today(),
                    out_of_date: out_of_date(unit, state),
                    fetch_failed: unit.id != base
                        && state.fetched().is_some()
                        && pricing.unit_fetch(unit).failed(),
                    not_priced: not_priced(unit, state).is_some(),
                    backfill: state.fetched().and_then(|source| {
                        no_history_text(source, unit.id == base)
                            .or_else(|| backfill_text(&pricing.unit_backfill(unit), now))
                    }),
                },
                unit,
            )
        });

        let unit_lines = rows
            .iter()
            .map(|PricedUnit { unit, state }| {
                // Read once per row: only a fetched Unit has fetch facts to build.
                let source = state.source();
                let fetch = if state.fetched().is_some() {
                    pricing.unit_fetch(unit)
                } else {
                    UnitFetch::default()
                };
                let base_flag = (unit.id == base).then(msg::units_flag_base);
                let inactive_tag = (!unit.is_active).then(msg::units_inactive);
                let fetch_failed_tag =
                    (unit.id != base && state.fetched().is_some() && fetch.failed())
                        .then(msg::units_flag_fetch_failed);
                let not_priced_tag = not_priced(unit, state);
                let flags = [
                    base_flag.clone(),
                    inactive_tag.clone(),
                    fetch_failed_tag.clone(),
                    not_priced_tag.clone(),
                ];
                let last = unit.last_price();
                let quote = units.iter().find(|quote| quote.id == unit.quote);
                UnitLine {
                    id: unit.id,
                    code: unit.code.clone(),
                    name: unit.name.clone(),
                    kind: unit.kind.label(),
                    price_source: match (&unit.link, source) {
                        (None, _) => msg::units_none(),
                        (Some(_), Some(source)) => source.name.clone(),
                        (Some(link), None) => msg::units_source_not_on_device(&link.source),
                    },
                    not_on_device: state.not_on_device(),
                    last_price: last
                        .map_or_else(msg::units_none, |price| amount(&price.close, quote)),
                    last_age: if fetch.asked {
                        Some(msg::units_fetching())
                    } else {
                        last.map(|price| ago(now.since(price.written_at)))
                    },
                    out_of_date: out_of_date(unit, state),
                    is_base: unit.id == base,
                    kind_meta: joined(
                        std::iter::once(unit.kind.label())
                            .chain(flags.clone().into_iter().flatten()),
                    ),
                    flags: joined(flags.into_iter().flatten()),
                    base_flag,
                    inactive_tag,
                    fetch_failed_tag,
                    not_priced_tag,
                    selected: selection == Some(UnitsRow::Unit(unit.id)),
                }
            })
            .collect();
        let fetching_on = pricing.fetches();
        let actions_of = |row: &PricedUnit<'_>| {
            MenuAction::for_unit(row.unit, &row.state, fetching_on, row.unit.id == base)
        };
        let entries = |row: &PricedUnit<'_>| {
            actions_of(row)
                .iter()
                .map(|action| action.entry())
                .collect::<Vec<_>>()
        };

        UnitsPageViewModel {
            scope: msg::units_scope(count(units.len())),
            unit_columns: UnitColumns {
                code: lib_locale::msg::column_code(),
                name: lib_locale::msg::column_name(),
                kind: lib_locale::msg::column_type(),
                price_source: msg::units_column_price_source(),
                last: msg::units_column_last(),
                flags: msg::units_column_flags(),
            },
            units: unit_lines,
            base_legend: msg::units_legend_base(),
            hints: self.hints(
                selected.map(actions_of).unwrap_or_default(),
                selected.is_some_and(|row| row.state.not_on_device()),
            ),
            selected_actions: selected.map(entries).unwrap_or_default(),
            menu: self.menu.and_then(|row| {
                Some(RowMenu {
                    row,
                    entries: entries(row_of(row.unit())?),
                })
            }),
            docked: self.docked,
            activity: if self.docked {
                self.activity.clone()
            } else {
                Vec::new()
            },
            pane: self.docked.then(|| {
                unit_pane(
                    &PaneInput {
                        ports: &*ports,
                        units: &units,
                        base,
                        activity: &self.activity,
                        now,
                        history: history.as_ref(),
                        pricing,
                    },
                    selected,
                )
            }),
            open_dialog: self.open_dialog,
            prices: self.prices.as_ref().map(UnitPricesPresenter::view_model),
            history,
        }
    }
}

impl PagePresenter for UnitsPagePresenter {
    type Outcome = UnitsOutcome;

    fn dialog_closed(outcome: Option<UnitsOutcome>) -> Option<UnitsPageEvent> {
        Some(UnitsPageEvent::DialogClosed(outcome))
    }

    /// The prices view's keys while it shows, else the page's.
    fn keymap(&self) -> &Keymap<UnitsPageEvent> {
        if self.prices.is_some() {
            &self.prices_keys
        } else {
            &self.keymap
        }
    }

    /// The page's keys, then the prices view's.
    fn bindings(&self) -> Vec<KeyBound<'_>> {
        self.keymap
            .bindings()
            .chain(self.prices_keymap.bindings())
            .collect()
    }

    /// The page's keys and the prices view's.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        (self.keymap, self.prices_keymap, self.prices_keys) = Self::keymaps(self.bindings, keys);
    }

    /// A page event while the prices view shows closes the view first, so a palette Command acts
    /// on the tables the person then sees.
    fn shows(&self, event: &UnitsPageEvent) -> Option<UnitsPageEvent> {
        (self.prices.is_some() && !matches!(event, UnitsPageEvent::Prices(_)))
            .then_some(UnitsPageEvent::Prices(UnitPricesEvent::Back))
    }
}

impl UnitsPagePresenter {
    /// `units` are already in code order (see [`units_by_code`]), so the caller sorts once.
    fn rows_of(units: &[&UnitRow]) -> Vec<UnitsRow> {
        units.iter().map(|unit| UnitsRow::Unit(unit.id)).collect()
    }

    /// Every row of the Units table in drawn order.
    fn rows(&self) -> Vec<UnitsRow> {
        let ports = self.ports.borrow();
        let units = ports.units().units();
        Self::rows_of(&units_by_code(&units))
    }

    /// The selected row, or the first while nothing (or a removed row) is selected.
    fn selection(&self) -> Option<UnitsRow> {
        self.selection_in(&self.rows())
    }

    /// `selection` over rows the caller has already built, so one input reads the Ledger once.
    fn selection_in(&self, rows: &[UnitsRow]) -> Option<UnitsRow> {
        resolve(rows.iter().copied(), self.selected)
    }

    /// Whether Unit `id` is still a row.
    fn exists(&self, id: UnitId) -> bool {
        self.ports.borrow().units().unit(id).is_some()
    }

    /// The Unit an event acts on: the one the palette named, selected, while it is still a row,
    /// else the selected one.
    fn target(&mut self, named: Option<UnitId>) -> Option<UnitId> {
        match named {
            Some(id) if self.exists(id) => {
                self.selected = Some(UnitsRow::Unit(id));
                Some(id)
            }
            Some(_) => None,
            None => self.selection().map(UnitsRow::unit),
        }
    }

    /// The actions `row` offers, `None` when the row is gone.
    fn actions(&self, row: UnitsRow) -> Option<Vec<MenuAction>> {
        let ports = self.ports.borrow();
        let unit = ports.units().unit(row.unit())?;
        Some(MenuAction::for_unit(
            &unit,
            &self.pricing.state(&unit),
            self.pricing.fetches(),
            unit.id == ports.base_unit().base_unit(),
        ))
    }

    /// Runs `action` on the Unit the palette named, selected, or on the selected Unit.
    fn run_on(&mut self, named: Option<UnitId>, action: MenuAction, router: &mut dyn UnitsRouter) {
        if let Some(id) = self.target(named) {
            self.run(action, UnitsRow::Unit(id), router);
        }
    }

    fn run_on_selection(&mut self, action: MenuAction, router: &mut dyn UnitsRouter) {
        if let Some(row) = self.selection() {
            self.run(action, row, router);
        }
    }

    /// Runs `action` on `row` when the row offers it, as its menu entry, key or button does.
    fn run(&mut self, action: MenuAction, row: UnitsRow, router: &mut dyn UnitsRouter) {
        if !self
            .actions(row)
            .is_some_and(|actions| actions.contains(&action))
        {
            return;
        }
        let id = row.unit();
        match action {
            MenuAction::Prices => self.open_prices(id),
            MenuAction::EditUnit => self.open(UnitsDialog::EditUnit(id), router),
            MenuAction::FetchNow => router.fetch_unit(id),
            MenuAction::SetPrice => self.open(UnitsDialog::SetPrice(id), router),
            MenuAction::DeleteUnit => self.open(UnitsDialog::DeleteUnit(id), router),
            MenuAction::ReactivateUnit => self.reactivate(id, router),
            MenuAction::TestSource | MenuAction::EditSource | MenuAction::DeleteSource => {}
        }
    }

    /// `t`: a test of the selected Unit's link, none on a Unit priced by hand (no source, or a
    /// source with no request) or with no fetching.
    fn test(&mut self, router: &mut dyn UnitsRouter) {
        let Some(id) = self.selection().map(UnitsRow::unit) else {
            return;
        };
        let by_hand = self.state_of(id).is_none_or(|state| state.priced_by_hand());
        if self.pricing.fetches() && !by_hand {
            router.test_link(id);
        }
    }

    /// Reactivating loses nothing to undo, so it runs at once, with no Dialog.
    fn reactivate(&mut self, id: UnitId, router: &mut dyn UnitsRouter) {
        let reactivated = {
            let mut ports = self.ports.borrow_mut();
            ReactivateUnit(id).run(ports.split_mut().units)
        };
        if let Ok(unit) = reactivated {
            router.notify(Notice::Changed(msg::units_changed_reactivated(&unit.code)));
            let outcome = UnitsOutcome::Unit {
                change: UnitChange::Reactivated,
                code: unit.code,
            };
            land(
                &mut self.activity,
                self.docked,
                &self.clock,
                &outcome,
                router,
            );
        }
    }

    /// How Unit `id` is priced, `None` when it is gone.
    fn state_of(&self, id: UnitId) -> Option<PricingState> {
        let unit = self.ports.borrow().units().unit(id)?;
        Some(self.pricing.state(&unit))
    }

    /// Whether Unit `id`'s link names a source this device lacks.
    fn not_on_device(&self, id: UnitId) -> bool {
        self.state_of(id).is_some_and(|state| state.not_on_device())
    }

    /// Whether Unit `id` is on a source this device has: the one Open source shows. A source this
    /// device lacks has Add price source… instead, and a Unit with no source has no source to
    /// show.
    fn on_device_source(&self, id: UnitId) -> bool {
        self.state_of(id)
            .is_some_and(|state| state.source().is_some())
    }

    /// Add price source… for Unit `id`, while its link names a source this device lacks.
    fn add_linked_source(&mut self, id: UnitId, router: &mut dyn UnitsRouter) {
        if self.not_on_device(id) {
            router.add_linked_source(id);
        }
    }

    fn open(&mut self, dialog: UnitsDialog, router: &mut dyn UnitsRouter) {
        if router.open_dialog(dialog) {
            self.open_dialog = Some(dialog);
        }
    }

    /// The legend, with Set price while the selected Unit offers it, Add price source on a Unit
    /// not on this device, and Fetch price while it offers that.
    fn hints(&self, actions: Vec<MenuAction>, add_source: bool) -> Vec<Hint> {
        let chord = |command| self.keymap.hint_chord(command);
        let moves = self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]);
        let mut hints = vec![
            Hint::new(moves, msg::units_hint_unit()),
            Hint::new(chord(EDIT), msg::units_hint_edit()),
            Hint::new(chord(DELETE), msg::units_hint_delete()),
            Hint::new(chord(NEW), msg::units_hint_new()),
            Hint::new(chord(OPEN), msg::units_hint_prices()),
        ];
        if actions.contains(&MenuAction::SetPrice) && !add_source {
            hints.push(Hint::new(chord(SET_PRICE), msg::units_hint_set_price()));
        }
        if add_source {
            hints.push(Hint::new(chord(SET_PRICE), msg::units_hint_add_source()));
        }
        if actions.contains(&MenuAction::FetchNow) {
            hints.push(Hint::new(chord(FETCH_NOW), msg::units_hint_fetch()));
        }
        // The Price Sources table's keys, which the Desktop's page has not.
        if self.keymap.chord(TEST_SOURCE).is_some() {
            hints.push(Hint::new(chord(TEST_SOURCE), msg::units_hint_test_source()));
        }
        if self.keymap.chord(NEXT_TABLE).is_some() {
            hints.push(Hint::new(
                chord(NEXT_TABLE),
                msg::units_hint_price_sources(),
            ));
        }
        hints
    }
}

/// What PRICE HISTORY says of a Unit on `source` that never backfills because its source has no
/// history request (ADR-0043's amendment "a Custom source's history request"); `None` for the
/// base Unit and a source with one. The caller asks it only of a source with a request: a Unit on
/// one with none is priced by hand, every week alike.
fn no_history_text(source: &PricingSource, is_base: bool) -> Option<String> {
    (!is_base && !source.has_history).then(|| msg::units_history_no_request(&source.name))
}

/// What PRICE HISTORY says of a Unit's `backfill` at `now`: *Fetching history…* while its history
/// request is out, *History failed · Offline · tries again in 8 minutes* after one failed, else
/// nothing.
fn backfill_text(backfill: &UnitBackfill, now: Timestamp) -> Option<String> {
    if backfill.asked {
        return Some(msg::units_history_backfilling());
    }
    let (reason, retry_at) = backfill.failed.as_ref()?;
    Some(msg::units_history_backfill_failed(
        reason,
        &retry_text(*retry_at, now),
    ))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use lib_core::Date;
    use lib_core::configuration::KeyBindingConfig;

    use super::super::test_support::{self, clock, sourced};
    use super::*;
    use crate::PriceLink;
    use crate::fake::{FakeUnitPricing, InMemoryPorts, RecordingRouter, RouterCall};
    use crate::presenter::{PaneButton, PaneGroup, PriceGroup, SourceGroup, Trend};
    use crate::protocols::UnitRepository as _;

    struct Page {
        ports: Rc<std::cell::RefCell<InMemoryPorts>>,
        pricing: Rc<FakeUnitPricing>,
        presenter: UnitsPagePresenter,
        router: RecordingRouter,
    }

    impl Page {
        fn new() -> Self {
            Self::with(KeyBindingConfig::default())
        }

        fn with(config: KeyBindingConfig) -> Self {
            let (ports, shared, pricing) = sourced();
            Self {
                ports,
                presenter: UnitsPagePresenter::new(shared, pricing.clone(), clock(), &config),
                pricing,
                router: RecordingRouter::default(),
            }
        }

        /// The Desktop's page, which has no Price Sources table.
        fn settings() -> Self {
            let (ports, shared, pricing) = sourced();
            Self {
                ports,
                presenter: UnitsPagePresenter::for_settings(
                    shared,
                    pricing.clone(),
                    clock(),
                    &KeyBindingConfig::default(),
                ),
                pricing,
                router: RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: UnitsPageEvent) -> Vec<RouterCall> {
            self.presenter.handle(event, &mut self.router);
            self.router.take()
        }

        fn view(&self) -> UnitsPageViewModel {
            self.presenter.view_model()
        }

        /// The selected Unit's code.
        fn selected(&self) -> String {
            self.view()
                .units
                .iter()
                .find(|unit| unit.selected)
                .map(|unit| unit.code.clone())
                .unwrap_or_default()
        }
    }

    #[test]
    fn units_are_listed_by_code_ignoring_case_wherever_the_store_holds_them() {
        let page = Page::new();
        let mut first = page.ports.borrow().units.units[2].clone();
        first.code = "Aaa".into();
        // Appended last, as an Undo restore appends.
        page.ports.borrow_mut().units.units.push(first);

        let codes: Vec<_> = page.view().units.iter().map(|u| u.code.clone()).collect();
        assert_eq!(codes, ["Aaa", "AUD", "BTC", "VAS"]);
        assert_eq!(page.selected(), "Aaa");
    }

    #[test]
    fn bindings_hold_the_prices_views_keys_while_it_is_closed() {
        let page = Page::new();
        assert!(!page.presenter.prices_open());

        let bindings = page.presenter.bindings();
        let chord = |command: &str| {
            bindings
                .iter()
                .find(|bound| bound.command == command)
                .map(|bound| bound.chord)
        };

        assert_eq!(chord(OPEN), page.presenter.keymap().chord(OPEN));
        assert!(chord(crate::keymap::EARLIER).is_some_and(|chord| !chord.is_empty()));
        assert!(
            page.presenter
                .keymap()
                .chord(crate::keymap::EARLIER)
                .is_none()
        );
    }
    #[test]
    fn the_table_shows_the_units_with_the_first_row_selected() {
        let page = Page::new();
        let view = page.view();

        let units: Vec<_> = view
            .units
            .iter()
            .map(|unit| {
                (
                    unit.code.as_str(),
                    unit.kind.as_str(),
                    unit.price_source.as_str(),
                )
            })
            .collect();
        assert_eq!(
            units,
            [
                ("AUD", "Currency", "—"),
                ("BTC", "Crypto", "CoinGecko"),
                ("VAS", "Equity", "—"),
            ]
        );
        assert_eq!(view.units[0].base_flag.as_deref(), Some("base"));
        assert_eq!(view.units[1].base_flag, None);
        assert_eq!(
            (
                view.units[0].kind_meta.as_str(),
                view.units[0].flags.as_str()
            ),
            ("Currency · base", "base")
        );
        assert_eq!(
            (
                view.units[1].kind_meta.as_str(),
                view.units[1].flags.as_str()
            ),
            ("Crypto", "")
        );
        assert_eq!(view.unit_columns.last, "Last");
        let last: Vec<_> = view
            .units
            .iter()
            .map(|unit| (unit.last_price.as_str(), unit.last_age.as_deref()))
            .collect();
        assert_eq!(
            last,
            [
                ("—", None),
                ("148,212.40 AUD", Some("5 minutes ago")),
                ("—", None),
            ],
            "BTC's newest Weekly Price at AUD's Precision; AUD and VAS have none"
        );
        assert_eq!(view.scope, "3 units · synced");
        assert_eq!(page.selected(), "AUD");
    }

    #[test]
    fn moving_stops_at_the_units_tables_edges() {
        let mut page = Page::new();

        page.send(UnitsPageEvent::Move(Step::Prev));
        assert_eq!(page.selected(), "AUD");
        for _ in 0..3 {
            page.send(UnitsPageEvent::Move(Step::Next));
        }
        assert_eq!(page.selected(), "VAS", "j on the last Unit stays there");
        page.send(UnitsPageEvent::Move(Step::Last));
        assert_eq!(page.selected(), "VAS");
        page.send(UnitsPageEvent::Move(Step::First));
        assert_eq!(page.selected(), "AUD");
    }

    #[test]
    fn tab_is_declined_for_the_client_to_cross_to_the_price_sources() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));

        assert!(!page.presenter.takes(&UnitsPageEvent::NextTable));
        assert_eq!(page.send(UnitsPageEvent::NextTable), []);
        assert_eq!(page.selected(), "VAS");
    }

    #[test]
    fn new_edit_and_delete_open_the_units_dialogs_through_the_router() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let open = |dialog| vec![RouterCall::OpenDialog(dialog)];

        assert_eq!(page.send(UnitsPageEvent::New), open(UnitsDialog::AddUnit));
        assert_eq!(page.view().open_dialog, Some(UnitsDialog::AddUnit));
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(page.view().open_dialog, None);
        assert_eq!(
            page.send(UnitsPageEvent::Edit(None)),
            open(UnitsDialog::EditUnit(UnitId::SEED_BTC))
        );
        assert_eq!(
            page.send(UnitsPageEvent::Delete(None)),
            open(UnitsDialog::DeleteUnit(UnitId::SEED_BTC))
        );
        assert_eq!(
            page.send(UnitsPageEvent::SetBase(None)),
            open(UnitsDialog::SetBaseUnit(None))
        );
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(
            page.send(UnitsPageEvent::Edit(Some(UnitId::SEED_VAS))),
            open(UnitsDialog::EditUnit(UnitId::SEED_VAS)),
            "edit on the Unit the palette named"
        );
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(page.selected(), "VAS", "the named Unit is left selected");
        assert_eq!(
            page.send(UnitsPageEvent::SetBase(Some(UnitId::SEED_AUD))),
            open(UnitsDialog::SetBaseUnit(Some(UnitId::SEED_AUD))),
            "set-base opens with the Unit named chosen"
        );
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(page.selected(), "AUD");
        assert_eq!(
            page.send(UnitsPageEvent::Activate(UnitsRow::Unit(UnitId::SEED_BTC))),
            open(UnitsDialog::EditUnit(UnitId::SEED_BTC)),
            "a double-click selects and edits"
        );
    }

    #[test]
    fn enter_opens_a_units_prices() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        page.send(UnitsPageEvent::Open);
        assert_eq!(
            page.view().prices.map(|prices| prices.unit),
            Some(UnitId::SEED_BTC)
        );
        assert_eq!(
            page.selected(),
            "BTC",
            "the selection stays for the way back"
        );
    }

    #[test]
    fn every_units_menu_and_pane_offer_its_prices() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(UnitId::SEED_BTC)));
        page.send(UnitsPageEvent::Menu(MenuAction::Prices));
        assert_eq!(
            page.view().prices.map(|prices| prices.unit),
            Some(UnitId::SEED_BTC)
        );
        page.send(UnitsPageEvent::Action(
            MenuAction::Prices,
            UnitsRow::Unit(UnitId::SEED_VAS),
        ));
        assert_eq!(
            page.view().prices.map(|prices| prices.unit),
            Some(UnitId::SEED_VAS)
        );
    }

    #[test]
    fn the_prices_view_is_a_state_of_the_page_with_its_own_keys_and_back_closes_it() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        page.send(UnitsPageEvent::Open);

        assert!(page.presenter.prices_open());
        let prices = page.view().prices.expect("the prices view shows");
        assert_eq!(prices.unit, UnitId::SEED_BTC);
        let keymap = page.presenter.keymap();
        assert_eq!(
            keymap.event("["),
            Some(UnitsPageEvent::Prices(UnitPricesEvent::Earlier))
        );
        assert_eq!(keymap.event("n"), None, "the tables' keys don't bind");
        assert_eq!(
            keymap.event_for(NEW),
            Some(UnitsPageEvent::New),
            "the palette still reaches the page's commands"
        );
        assert_eq!(
            page.presenter.shows(&UnitsPageEvent::New),
            Some(UnitsPageEvent::Prices(UnitPricesEvent::Back))
        );

        page.send(UnitsPageEvent::Prices(UnitPricesEvent::Back));
        assert!(page.view().prices.is_none());
        assert!(
            !page
                .presenter
                .takes(&UnitsPageEvent::Prices(UnitPricesEvent::Back))
        );
        assert_eq!(
            page.presenter.keymap().event("n"),
            Some(UnitsPageEvent::New)
        );
        assert_eq!(page.selected(), "BTC", "the selection is as it was");
    }

    #[test]
    fn the_prices_view_opens_its_set_price_dialog_through_the_page() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Action(
            MenuAction::Prices,
            UnitsRow::Unit(UnitId::SEED_VAS),
        ));

        assert_eq!(
            page.send(UnitsPageEvent::Prices(UnitPricesEvent::SetPrice)),
            [RouterCall::OpenDialog(UnitsDialog::SetPrice(
                UnitId::SEED_VAS
            ))]
        );
    }

    #[test]
    fn docking_is_taken_only_as_a_change() {
        let mut page = Page::new();
        assert!(!page.presenter.takes(&UnitsPageEvent::SetDocked(false)));
        assert!(page.presenter.takes(&UnitsPageEvent::SetDocked(true)));

        page.send(UnitsPageEvent::SetDocked(true));
        assert!(!page.presenter.takes(&UnitsPageEvent::SetDocked(true)));
    }

    #[test]
    fn a_dialog_the_router_could_not_open_is_not_shown_as_open() {
        struct Refusing;
        impl UnitsRouter for Refusing {
            fn open_dialog(&mut self, _dialog: UnitsDialog) -> bool {
                false
            }
            fn fetch_unit(&mut self, _unit: UnitId) {}
            fn fetch_all(&mut self) {}
            fn test_link(&mut self, _unit: UnitId) {}
            fn add_linked_source(&mut self, _unit: UnitId) {}
            fn open_source(&mut self, _unit: UnitId) {}
            fn add_source(&mut self) {}
        }
        impl lib_toast::Notify for Refusing {
            fn notify(&mut self, _notice: Notice) {}
        }
        let mut page = Page::new();

        page.presenter.handle(UnitsPageEvent::New, &mut Refusing);

        assert_eq!(page.view().open_dialog, None);
    }

    #[test]
    fn a_unit_in_use_still_opens_its_delete_dialog_which_offers_deactivate() {
        let mut page = Page::new();
        page.ports.borrow_mut().usage.uses.insert(
            UnitId::SEED_BTC,
            crate::UnitUse {
                accounts: 2,
                ..Default::default()
            },
        );
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));

        assert_eq!(
            page.send(UnitsPageEvent::Delete(None)),
            vec![RouterCall::OpenDialog(UnitsDialog::DeleteUnit(
                UnitId::SEED_BTC
            ))]
        );
    }
    #[test]
    fn the_row_menu_lists_a_rows_actions_and_an_entry_runs_on_that_row() {
        let mut page = Page::new();
        page.ports.borrow_mut().units.units[2].is_active = false;

        page.send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(UnitId::SEED_VAS)));
        let menu = page.view().menu.expect("VAS has actions");
        let labels: Vec<_> = menu
            .entries
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Prices",
                "Edit unit…",
                "Set price…",
                "Reactivate unit",
                "Delete unit…"
            ]
        );
        assert!(menu.entries[4].destructive);
        assert_eq!(page.selected(), "VAS", "opening the menu selects its row");

        assert_eq!(
            page.send(UnitsPageEvent::Menu(MenuAction::DeleteUnit)),
            vec![RouterCall::OpenDialog(UnitsDialog::DeleteUnit(
                UnitId::SEED_VAS
            ))]
        );
        assert_eq!(page.view().menu, None);
    }

    #[test]
    fn a_unit_with_no_source_offers_set_price_by_key_menu_and_pane_and_a_fetched_one_does_not() {
        let mut page = docked();
        let open = vec![RouterCall::OpenDialog(UnitsDialog::SetPrice(
            UnitId::SEED_VAS,
        ))];
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));

        assert_eq!(page.send(UnitsPageEvent::SetPrice(None)), open);
        page.send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(UnitId::SEED_VAS)));
        let labels: Vec<_> = page
            .view()
            .menu
            .expect("VAS has actions")
            .entries
            .into_iter()
            .map(|entry| entry.label)
            .collect();
        assert_eq!(
            labels,
            ["Prices", "Edit unit…", "Set price…", "Delete unit…"]
        );
        assert_eq!(page.send(UnitsPageEvent::Menu(MenuAction::SetPrice)), open);
        let PaneGroup::Unit(unit) = &pane(&page)[0] else {
            panic!("UNIT first")
        };
        assert_eq!(
            button_slugs(&unit.buttons),
            ["prices", "edit-unit", "set-price", "delete-unit"]
        );
        assert_eq!(
            page.send(unit.buttons[2].event.clone()),
            open,
            "the pane button opens it"
        );

        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert_eq!(page.send(UnitsPageEvent::SetPrice(None)), vec![]);
        assert_eq!(
            page.send(UnitsPageEvent::Action(
                MenuAction::SetPrice,
                UnitsRow::Unit(UnitId::SEED_BTC)
            )),
            vec![]
        );
        let actions: Vec<_> = page
            .view()
            .selected_actions
            .iter()
            .map(|entry| entry.action)
            .collect();
        assert_eq!(
            actions,
            [
                MenuAction::Prices,
                MenuAction::EditUnit,
                MenuAction::DeleteUnit
            ]
        );
    }

    #[test]
    fn a_set_price_toasts_its_week_below_x_large_and_shows_in_the_hand_priced_units_pane() {
        let mut page = Page::new();
        let mut vas = page.ports.borrow().units.units[2].clone();
        vas.record_price(
            "101.20".parse().expect("a decimal"),
            test_support::now().date_utc(),
            test_support::now(),
        );
        page.ports.borrow_mut().units.units[2] = vas;
        let set = || {
            UnitsPageEvent::DialogClosed(Some(UnitsOutcome::PriceSet {
                code: "VAS".into(),
                week: Date::ymd(2026, 10, 19),
            }))
        };

        assert_eq!(
            page.send(set()),
            vec![
                RouterCall::Notice(Notice::Changed(
                    "Set the price of VAS for the week of Oct 19, 2026".into()
                )),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Set the price of VAS for the week of Oct 19, 2026".into()
                ))
            ]
        );
        page.send(UnitsPageEvent::SetDocked(true));
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        page.send(set());

        assert_eq!(
            page.view().activity[0].text,
            "Set the price of VAS for the week of Oct 19, 2026"
        );
        let source = source_group(&pane(&page));
        assert_eq!(
            facts(&source),
            [
                ("Source", "None (priced by hand)"),
                ("Last price", "101.20 AUD"),
                ("Last updated", "just now"),
            ]
        );
        assert_eq!(button_slugs(&source.buttons), ["add-source"]);
    }

    #[test]
    fn any_other_event_closes_the_menu() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert!(page.view().menu.is_some());

        page.send(UnitsPageEvent::Move(Step::Next));
        assert_eq!(page.view().menu, None);
        assert_eq!(
            page.send(UnitsPageEvent::Menu(MenuAction::EditUnit)),
            vec![],
            "with no menu open an entry does nothing"
        );
    }

    #[test]
    fn reactivating_a_deactivated_unit_runs_at_once_and_toasts() {
        let mut page = Page::new();
        page.ports.borrow_mut().units.units[1].is_active = false;
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert_eq!(
            page.view().units[1].inactive_tag.as_deref(),
            Some("inactive")
        );
        assert_eq!(page.view().units[1].kind_meta, "Crypto · inactive");
        assert_eq!(page.view().units[1].flags, "inactive");

        let calls = page.send(UnitsPageEvent::Reactivate(None));

        assert_eq!(
            calls,
            vec![
                RouterCall::Notice(Notice::Changed("Reactivate unit BTC".into())),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Reactivated unit BTC".into()
                ))
            ]
        );
        assert!(page.ports.borrow().units.units[1].is_active);
        assert_eq!(
            page.send(UnitsPageEvent::Reactivate(None)),
            vec![],
            "an active Unit has none"
        );
    }

    /// History names each change by what it did, which a save tells from the Dialog it came from.
    #[test]
    fn a_unit_saved_in_the_add_dialog_is_named_an_add_and_one_edited_an_edit() {
        let mut page = Page::new();
        let saved = || {
            UnitsPageEvent::DialogClosed(Some(UnitsOutcome::Unit {
                change: UnitChange::Saved,
                code: "NZD".into(),
            }))
        };

        page.send(UnitsPageEvent::NewUnit);
        let added = page.send(saved());
        page.send(UnitsPageEvent::Edit(None));
        let edited = page.send(saved());

        assert_eq!(
            added,
            [RouterCall::Notice(Notice::Changed("Add unit NZD".into()))]
        );
        assert_eq!(
            edited,
            [RouterCall::Notice(Notice::Changed("Edit unit NZD".into()))]
        );
    }
    #[test]
    fn an_outcome_toasts_below_x_large_and_goes_to_activity_when_docked() {
        let mut page = Page::new();
        let deleted = || UnitsOutcome::Unit {
            change: UnitChange::Deleted,
            code: "BTC".into(),
        };

        let changed = |label: &str| RouterCall::Notice(Notice::Changed(label.into()));
        assert_eq!(
            page.send(UnitsPageEvent::DialogClosed(Some(deleted()))),
            vec![
                changed("Delete unit BTC"),
                RouterCall::Notice(Notice::Toast(ToastKind::Success, "Deleted unit BTC".into()))
            ]
        );
        assert_eq!(
            page.send(UnitsPageEvent::DialogClosed(Some(UnitsOutcome::Unit {
                change: UnitChange::Saved,
                code: "ETH".into()
            }))),
            vec![changed("Edit unit ETH")],
            "a save raises no Toast"
        );

        page.send(UnitsPageEvent::SetDocked(true));
        assert_eq!(
            page.send(UnitsPageEvent::DialogClosed(Some(deleted()))),
            vec![changed("Delete unit BTC")]
        );
        page.send(UnitsPageEvent::DialogClosed(Some(UnitsOutcome::Unit {
            change: UnitChange::Deactivated,
            code: "VAS".into(),
        })));
        let lines: Vec<_> = page
            .view()
            .activity
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(lines, ["Deactivated unit VAS", "Deleted unit BTC"]);
    }
    #[test]
    fn the_legend_follows_the_selected_unit_and_the_keymaps_chords() {
        let mut page = Page::with(KeyBindingConfig::overriding("edit", "E"));
        let hints = |page: &Page| -> Vec<(String, String)> {
            page.view()
                .hints
                .into_iter()
                .map(|hint| (hint.chord, hint.action))
                .collect()
        };
        let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(chord, action)| (chord.to_string(), action.to_string()))
                .collect()
        };

        assert_eq!(
            hints(&page),
            pairs(&[
                ("j/k", "unit"),
                ("E", "edit"),
                ("d", "delete"),
                ("n", "new"),
                ("enter", "prices"),
                ("t", "test source"),
                ("tab", "price sources"),
            ])
        );
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert!(
            !hints(&page).iter().any(|(_, action)| action == "set price"),
            "BTC's source prices it"
        );
    }

    #[test]
    fn the_desktops_legend_and_keys_have_no_test_source_or_price_sources_table() {
        let mut page = Page::settings();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));

        let actions: Vec<_> = page.view().hints.into_iter().map(|h| h.action).collect();
        assert!(!actions.contains(&"test source".to_string()), "{actions:?}");
        assert!(
            !actions.contains(&"price sources".to_string()),
            "{actions:?}"
        );
        assert_eq!(page.presenter.keymap().event("t"), None);
        assert_eq!(page.presenter.keymap().event("tab"), None);

        page.presenter.rebind(&KeyBindingConfig::default());
        assert_eq!(
            page.presenter.keymap().event("t"),
            None,
            "a rebind keeps the page's bindings"
        );
    }

    fn docked() -> Page {
        let mut page = Page::new();
        page.send(UnitsPageEvent::SetDocked(true));
        page
    }

    fn pane(page: &Page) -> Vec<PaneGroup> {
        page.view().pane.expect("the page is docked").groups
    }

    fn slugs(groups: &[PaneGroup]) -> Vec<&'static str> {
        groups.iter().map(PaneGroup::slug).collect()
    }

    fn source_group(groups: &[PaneGroup]) -> SourceGroup {
        groups
            .iter()
            .find_map(|group| match group {
                PaneGroup::Source(source) => Some(source.clone()),
                _ => None,
            })
            .expect("a PRICE SOURCE group")
    }

    fn facts(group: &SourceGroup) -> Vec<(&str, &str)> {
        group
            .facts
            .iter()
            .map(|fact| (fact.label.as_str(), fact.value.as_str()))
            .collect()
    }

    fn button_slugs(buttons: &[PaneButton]) -> Vec<&'static str> {
        buttons.iter().map(|button| button.slug).collect()
    }

    #[test]
    fn the_pane_is_built_only_while_docked() {
        let mut page = Page::new();
        assert_eq!(page.view().pane, None);
        page.send(UnitsPageEvent::SetDocked(true));
        assert!(page.view().pane.is_some());
    }

    #[test]
    fn a_unit_with_no_source_shows_its_last_price_and_offers_to_add_a_price_source() {
        let page = docked();
        let groups = pane(&page);

        assert_eq!(
            slugs(&groups),
            ["unit", "history", "source", "price", "accounts", "activity"]
        );
        let PaneGroup::Unit(unit) = &groups[0] else {
            panic!("UNIT first")
        };
        assert_eq!(unit.title, "AUD · Australian Dollar");
        assert_eq!(unit.meta, "Currency · valued in AUD");
        assert_eq!(unit.facts[0].value, "base");
        assert_eq!(
            button_slugs(&unit.buttons),
            ["prices", "edit-unit", "delete-unit"],
            "the base Unit has no price to set"
        );
        let source = source_group(&groups);
        assert_eq!(
            facts(&source),
            [
                ("Source", "None (priced by hand)"),
                ("Last price", "—"),
                ("Last updated", "—"),
            ]
        );
        assert_eq!(button_slugs(&source.buttons), ["add-source"]);
        assert_eq!(source.buttons[0].event, UnitsPageEvent::NewPriceSource);
    }

    #[test]
    fn a_selected_units_price_source_reads_its_link() {
        let mut page = docked();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let source = source_group(&pane(&page));

        assert_eq!(
            facts(&source),
            [
                ("Source", "CoinGecko"),
                ("URL", "https://api.coingecko.com/api/v3"),
                ("Updates", "Every 15 min"),
                ("Last price", "148,212.40 AUD"),
                ("Last updated", "5 minutes ago"),
            ]
        );
        assert_eq!(
            button_slugs(&source.buttons),
            ["open-source"],
            "its source's own actions are the Price Sources table's"
        );
        assert_eq!(
            source.buttons[0].event,
            UnitsPageEvent::OpenSource(Some(UnitId::SEED_BTC))
        );
    }

    fn price_group(groups: &[PaneGroup]) -> PriceGroup {
        groups
            .iter()
            .find_map(|group| match group {
                PaneGroup::Price(price) => Some(price.clone()),
                _ => None,
            })
            .expect("a PRICE group")
    }

    #[test]
    fn a_selected_units_unit_group_shows_its_precision() {
        let mut page = docked();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let PaneGroup::Unit(unit) = &pane(&page)[0] else {
            panic!("UNIT first")
        };

        let precision = unit
            .facts
            .iter()
            .find(|fact| fact.label == "Precision")
            .map(|fact| fact.value.as_str());
        assert_eq!(precision, Some("8"), "a satoshi's places");
    }

    #[test]
    fn seeded_btc_shows_price_between_its_price_source_and_its_accounts() {
        let mut page = docked();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let groups = pane(&page);

        assert_eq!(
            slugs(&groups),
            ["unit", "history", "source", "price", "accounts", "activity"]
        );
        let price = price_group(&groups);
        assert_eq!(price.heading, "Price");
        assert_eq!(price.empty, None);
        let labels: Vec<_> = price.facts.iter().map(|fact| fact.label.as_str()).collect();
        assert_eq!(labels, ["Last price", "Week change", "52w range"]);
        assert_eq!(price.facts[0].value, "148,212.40 AUD · 5 minutes ago");
    }

    #[test]
    fn price_reads_the_week_change_and_the_lowest_and_highest_of_the_last_52_weeks() {
        let mut page = docked();
        {
            let money = |text: &str| lib_core::Money(text.parse().expect("a decimal"));
            let week = |y, m, d| Date::ymd(y, m, d);
            let price = |monday, close, high: Option<&str>| crate::WeeklyPrice {
                week: monday,
                close: money(close),
                open: None,
                high: high.map(money),
                low: None,
                written_at: test_support::now() - Duration::from_mins(5),
            };
            let mut ports = page.ports.borrow_mut();
            let vas = ports
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == UnitId::SEED_VAS)
                .expect("the sample's VAS");
            vas.prices = vec![
                // 53 weeks before the newest: out of the range.
                price(week(2025, 10, 20), "50", None),
                price(week(2026, 10, 12), "100", Some("120")),
                price(week(2026, 10, 19), "110", None),
            ];
        }
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        let price = price_group(&pane(&page));

        let values: Vec<_> = price.facts.iter().map(|fact| fact.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "110.00 AUD · 5 minutes ago",
                "+10.00 AUD (+10.00%)",
                "100.00 – 120.00 AUD",
            ]
        );
    }

    #[test]
    fn a_unit_with_no_weekly_prices_shows_the_price_groups_empty_message() {
        let mut page = docked();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        let price = price_group(&pane(&page));

        assert_eq!(price.facts, []);
        assert_eq!(price.empty.as_deref(), Some("No weekly prices yet."));
    }

    #[test]
    fn a_units_accounts_are_counted_and_valued_in_its_quote_unit() {
        let mut page = docked();
        let holding = crate::Holding {
            name: "Cold wallet".into(),
            kind: lib_core::AccountType::Investment,
            balance: lib_core::Money("0.4120".parse().expect("a decimal")),
            transactions: 9,
        };
        page.ports
            .borrow_mut()
            .holdings
            .by_unit
            .insert(UnitId::SEED_BTC, vec![holding]);
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let groups = pane(&page);

        let PaneGroup::Unit(unit) = &groups[0] else {
            panic!("UNIT first")
        };
        assert_eq!(unit.facts[1].value, "1 account · 9 transactions");
        let PaneGroup::Accounts(accounts) = &groups[4] else {
            panic!("ACCOUNTS fourth")
        };
        let row = &accounts.rows[0];
        assert_eq!(
            (
                row.name.as_str(),
                row.kind.as_str(),
                row.balance.as_str(),
                row.value.as_deref()
            ),
            (
                "Cold wallet",
                "Investment",
                "0.41200000 BTC",
                Some("61,063.51 AUD")
            )
        );
        assert_eq!(
            accounts.total.as_ref().map(|total| total.name.as_str()),
            Some("Total")
        );
        assert_eq!(accounts.empty, None);
    }
    #[test]
    fn a_balance_shows_at_its_units_precision_and_a_price_or_value_at_its_quote_units() {
        let mut page = docked();
        {
            let mut ports = page.ports.borrow_mut();
            ports.units.units[0].precision = crate::Precision::new(0).expect("in range");
            ports.units.units[1].precision = crate::Precision::new(3).expect("in range");
            ports.holdings.by_unit.insert(
                UnitId::SEED_BTC,
                vec![crate::Holding {
                    name: "Cold wallet".into(),
                    kind: lib_core::AccountType::Investment,
                    balance: lib_core::Money("0.4125".parse().expect("a decimal")),
                    transactions: 1,
                }],
            );
        }
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let groups = pane(&page);

        let source = source_group(&groups);
        assert_eq!(source.facts[3].value, "148,212 AUD", "AUD's 0 places");
        let PaneGroup::Accounts(accounts) = &groups[4] else {
            panic!("ACCOUNTS fourth")
        };
        // 0.4125 × 148,212.40 = 61,137.615: rounded for display, never as stored.
        assert_eq!(
            (
                accounts.rows[0].balance.as_str(),
                accounts.rows[0].value.as_deref()
            ),
            ("0.413 BTC", Some("61,138 AUD"))
        );
    }

    #[test]
    fn a_unit_coingecko_prices_credits_it() {
        let mut page = docked();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert_eq!(
            source_group(&pane(&page)).attribution.as_deref(),
            Some("Powered by CoinGecko")
        );
    }

    #[test]
    fn the_plus_button_opens_add_unit_and_the_hand_priced_units_add_price_source_hands_off() {
        let mut page = Page::new();
        assert_eq!(
            page.send(UnitsPageEvent::NewUnit),
            vec![RouterCall::OpenDialog(UnitsDialog::AddUnit)]
        );
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(
            page.send(UnitsPageEvent::NewPriceSource),
            vec![RouterCall::AddSource]
        );
        assert_eq!(page.view().open_dialog, None, "the Client opens it");
    }

    #[test]
    fn a_pane_action_runs_on_its_row_only_when_the_row_offers_it() {
        let mut page = Page::new();
        assert_eq!(
            page.send(UnitsPageEvent::Action(
                MenuAction::EditUnit,
                UnitsRow::Unit(UnitId::SEED_BTC)
            )),
            vec![RouterCall::OpenDialog(UnitsDialog::EditUnit(
                UnitId::SEED_BTC
            ))]
        );
        page.send(UnitsPageEvent::DialogClosed(None));
        assert_eq!(
            page.send(UnitsPageEvent::Action(
                MenuAction::SetPrice,
                UnitsRow::Unit(UnitId::SEED_BTC)
            )),
            vec![]
        );
    }

    #[test]
    fn a_removed_selection_falls_back_to_the_first_row() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        page.ports.borrow_mut().units.units.remove(2);

        assert_eq!(page.selected(), "AUD");
    }

    /// Fetch now on the page, through the fake transport: no HTTP in `lib-units`.
    /// The sample's BTC with its link naming `source`, its prices written 30 days ago: Out of date
    /// on CoinGecko, which updates every 15 minutes.
    fn btc_on(page: &Page, source: &str) {
        let mut ports = page.ports.borrow_mut();
        ports.link(UnitId::SEED_BTC, source, "bitcoin");
        let btc = ports
            .units
            .units
            .iter_mut()
            .find(|unit| unit.id == UnitId::SEED_BTC)
            .expect("the sample has btc");
        for price in &mut btc.prices {
            price.written_at = test_support::now() - Duration::from_hours(24 * 30);
        }
    }

    fn btc_line(page: &Page) -> UnitLine {
        page.view()
            .units
            .into_iter()
            .find(|line| line.id == UnitId::SEED_BTC)
            .expect("btc is listed")
    }

    #[test]
    fn a_unit_whose_source_this_device_lacks_reads_not_on_this_device_and_never_out_of_date() {
        let page = Page::new();
        btc_on(&page, "coingecko");
        assert!(
            btc_line(&page).out_of_date,
            "the contrast: on its source it is"
        );

        btc_on(&page, "Broker");
        let line = btc_line(&page);

        assert_eq!(line.price_source, "Broker · not on this device");
        assert!(line.not_on_device);
        assert!(!line.out_of_date, "a state, not a stale price");
        assert_ne!(line.last_price, "—", "its last price still shows");
        assert_eq!(line.last_age.as_deref(), Some("1 month ago"));
        assert_eq!(
            page.ports
                .borrow()
                .units
                .unit(UnitId::SEED_BTC)
                .unwrap()
                .link
                .map(|link| link.source)
                .as_deref(),
            Some("Broker"),
            "reading it never rewrites the link"
        );
    }

    #[test]
    fn a_unit_with_no_source_reads_none_and_is_never_out_of_date_however_old_its_price() {
        let page = Page::new();
        btc_on(&page, "coingecko");
        assert!(
            btc_line(&page).out_of_date,
            "the contrast: on its source it is"
        );

        page.ports.borrow_mut().units.units[1].link = None;
        let line = btc_line(&page);

        assert_eq!(line.price_source, "—");
        assert!(!line.out_of_date);
        assert!(!line.not_on_device);
    }

    #[test]
    fn the_pane_of_a_unit_not_on_this_device_shows_its_last_price_and_offers_add_price_source() {
        let mut page = docked();
        btc_on(&page, "Broker");
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));

        let source = source_group(&pane(&page));

        let facts = facts(&source);
        assert_eq!(facts[0], ("Source", "Broker · not on this device"));
        assert_eq!(facts[1].0, "Last price");
        assert_eq!(facts[2], ("Last updated", "1 month ago"));
        assert!(source.note.is_some());
        assert_eq!(button_slugs(&source.buttons), ["add-linked-source"]);
        assert_eq!(source.buttons[0].label, "Add price source…");
        assert_eq!(
            source.buttons[0].event,
            UnitsPageEvent::AddLinkedSource(UnitId::SEED_BTC)
        );
    }

    #[test]
    fn add_price_source_and_p_on_a_unit_not_on_this_device_hand_it_to_the_router() {
        let mut page = Page::new();
        btc_on(&page, "Broker");
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert!(
            page.view()
                .hints
                .iter()
                .any(|hint| hint.chord == "p" && hint.action == "add price source")
        );

        let add = vec![RouterCall::AddLinkedSource(UnitId::SEED_BTC)];
        assert_eq!(
            page.send(UnitsPageEvent::AddLinkedSource(UnitId::SEED_BTC)),
            add
        );
        assert_eq!(page.send(UnitsPageEvent::SetPrice(None)), add);
        assert_eq!(
            page.send(UnitsPageEvent::SetPrice(Some(UnitId::SEED_BTC))),
            add
        );
        assert_eq!(page.view().open_dialog, None, "the Client opens it");

        btc_on(&page, "coingecko");
        assert_eq!(
            page.send(UnitsPageEvent::AddLinkedSource(UnitId::SEED_BTC)),
            [],
            "a Unit on a source this device has offers none"
        );
    }

    mod fetch_now {
        use super::*;
        use crate::{LastFetched, Precision, UnitFetch, UnitKind};

        struct Fetching {
            page: Page,
            eur: UnitId,
        }

        /// The sample with EUR on Frankfurter, quoted in aud, on a page that fetches.
        fn fetching() -> Fetching {
            let (ports, shared) = test_support::sample();
            let unit = UnitRow::new(
                "EUR".into(),
                "Euro".into(),
                UnitKind::Currency,
                Precision::of_kind(UnitKind::Currency),
                UnitId::SEED_AUD,
                Some(PriceLink {
                    source: "frankfurter".into(),
                    symbol: "EUR".into(),
                }),
            );
            let eur = unit.id;
            ports.borrow_mut().units.units.push(unit);
            let pricing = Rc::new(FakeUnitPricing::default().fetching());
            let presenter = UnitsPagePresenter::new(
                shared,
                pricing.clone(),
                clock(),
                &KeyBindingConfig::default(),
            );
            Fetching {
                page: Page {
                    ports,
                    pricing,
                    presenter,
                    router: RecordingRouter::default(),
                },
                eur,
            }
        }

        fn offers_fetch(page: &Page) -> bool {
            page.view()
                .hints
                .iter()
                .any(|hint| hint.chord == "f" && hint.action == "fetch price")
        }

        #[test]
        fn f_on_a_unit_whose_source_fetches_hands_it_to_the_router() {
            let mut on = fetching();
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert!(offers_fetch(&on.page));

            assert_eq!(
                on.page.send(UnitsPageEvent::FetchNow(None)),
                [RouterCall::FetchUnit(on.eur)]
            );
            assert_eq!(
                on.page.send(UnitsPageEvent::Menu(MenuAction::FetchNow)),
                [],
                "with no menu open"
            );
            on.page
                .send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(on.eur)));
            assert_eq!(
                on.page.send(UnitsPageEvent::Menu(MenuAction::FetchNow)),
                [RouterCall::FetchUnit(on.eur)]
            );
            assert!(
                on.page.pricing.fine_asks().is_empty(),
                "the page fetches nothing"
            );
        }

        #[test]
        fn fetch_all_hands_every_source_to_the_router() {
            let mut on = fetching();

            assert_eq!(
                on.page.send(UnitsPageEvent::FetchAll),
                [RouterCall::FetchAll]
            );
            assert_eq!(
                Page::new().send(UnitsPageEvent::FetchAll),
                [],
                "with no fetching"
            );
        }

        #[test]
        fn a_unit_on_a_request_less_source_offers_set_price_not_fetch_and_t_opens_nothing() {
            let mut on = fetching();
            on.page
                .pricing
                .add_source(crate::fake::request_less_source("By hand"));
            on.page.ports.borrow_mut().link(on.eur, "By hand", "");
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));

            on.page
                .send(UnitsPageEvent::OpenMenu(UnitsRow::Unit(on.eur)));
            let labels: Vec<_> = on
                .page
                .view()
                .menu
                .expect("EUR has actions")
                .entries
                .into_iter()
                .map(|entry| entry.label)
                .collect();
            assert_eq!(
                labels,
                ["Prices", "Edit unit…", "Set price…", "Delete unit…"]
            );
            assert!(!offers_fetch(&on.page));
            assert!(
                on.page
                    .view()
                    .hints
                    .iter()
                    .any(|hint| hint.action == "set price")
            );

            assert_eq!(on.page.send(UnitsPageEvent::FetchNow(None)), []);
            assert_eq!(on.page.send(UnitsPageEvent::Test), [], "nothing to test");
            assert_eq!(
                on.page.send(UnitsPageEvent::SetPrice(None)),
                [RouterCall::OpenDialog(UnitsDialog::SetPrice(on.eur))]
            );
        }

        #[test]
        fn t_on_a_unit_with_a_source_hands_its_link_to_the_router() {
            let mut on = fetching();
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert_eq!(
                on.page.send(UnitsPageEvent::Test),
                [RouterCall::TestLink(on.eur)]
            );

            on.page
                .send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_AUD)));
            assert_eq!(on.page.send(UnitsPageEvent::Test), [], "no source");
        }

        #[test]
        fn o_and_open_source_on_a_unit_whose_source_this_device_has_hand_it_to_the_router() {
            let mut on = fetching();
            on.page.send(UnitsPageEvent::SetDocked(true));
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            let open = [RouterCall::OpenSource(on.eur)];

            assert_eq!(on.page.send(UnitsPageEvent::OpenSource(None)), open);
            assert_eq!(
                on.page.presenter.keymap().event("o"),
                Some(UnitsPageEvent::OpenSource(None))
            );
            let button = source_group(&pane(&on.page)).buttons[0].clone();
            assert_eq!(button.slug, "open-source");
            assert_eq!(button.label, "Open source");
            assert_eq!(on.page.send(button.event), open);

            on.page
                .send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
            assert_eq!(
                on.page.send(UnitsPageEvent::OpenSource(None)),
                [],
                "a Unit with no source has no source to open"
            );
            btc_on(&on.page, "Broker");
            assert_eq!(
                on.page
                    .send(UnitsPageEvent::OpenSource(Some(UnitId::SEED_BTC))),
                [],
                "a source this device lacks"
            );
        }

        #[test]
        fn f_is_not_offered_and_hands_nothing_with_no_source_or_on_a_deactivated_unit() {
            let mut on = fetching();
            on.page
                .send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
            assert!(!offers_fetch(&on.page));
            assert_eq!(on.page.send(UnitsPageEvent::FetchNow(None)), []);

            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .is_active = false;
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert!(!offers_fetch(&on.page));
            assert_eq!(on.page.send(UnitsPageEvent::FetchNow(None)), []);
        }

        #[test]
        fn fetch_price_now_is_in_a_units_menu_but_not_with_no_source_or_on_a_deactivated_unit() {
            let mut on = fetching();
            let eur = on.eur;
            let entries = |on: &mut Fetching, row| {
                on.page.send(UnitsPageEvent::OpenMenu(row));
                on.page
                    .view()
                    .menu
                    .map(|menu| {
                        menu.entries
                            .into_iter()
                            .map(|e| e.label)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            };

            assert!(entries(&mut on, UnitsRow::Unit(eur)).contains(&"Fetch price now".into()));
            assert!(
                !entries(&mut on, UnitsRow::Unit(UnitId::SEED_VAS))
                    .contains(&"Fetch price now".into())
            );
            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .is_active = false;
            assert!(!entries(&mut on, UnitsRow::Unit(eur)).contains(&"Fetch price now".into()));
        }

        #[test]
        fn units_fetch_all_is_in_the_palette() {
            let page = UnitsPagePresenter::new(
                sourced().1,
                sourced().2,
                clock(),
                &KeyBindingConfig::default(),
            );

            assert_eq!(
                page.keymap().event_for("units.fetch_all"),
                Some(UnitsPageEvent::FetchAll)
            );
            assert!(
                page.keymap()
                    .listed()
                    .any(|listed| listed.name == "units fetch-all")
            );
        }
        #[test]
        fn a_price_past_twice_its_sources_interval_is_out_of_date_but_never_with_no_source() {
            let on = fetching();
            let age = |page: &Page, id: UnitId| {
                page.view()
                    .units
                    .into_iter()
                    .find(|unit| unit.id == id)
                    .expect("listed")
                    .out_of_date
            };
            assert!(
                !age(&on.page, UnitId::SEED_BTC),
                "five minutes on a 15-minute source"
            );
            for unit in &mut on.page.ports.borrow_mut().units.units {
                for price in &mut unit.prices {
                    price.written_at = clock().now() - Duration::from_secs(31 * 60);
                }
            }

            assert!(age(&on.page, UnitId::SEED_BTC));
            assert!(!age(&on.page, UnitId::SEED_VAS), "no source");
            assert!(!age(&on.page, on.eur), "no price yet");
            let mut page = on.page;
            page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
            assert_eq!(
                page.view()
                    .history
                    .expect("btc's history")
                    .warning
                    .as_deref(),
                Some("⚠ Out of date")
            );
        }

        #[test]
        fn a_request_less_source_reminds_with_not_priced_past_twice_its_interval() {
            let hand = |updates| PricingSource {
                updates,
                ..crate::fake::request_less_source("By hand")
            };
            let reading = |updates: crate::Updates, hours: u64| {
                let mut page = Page::new();
                page.pricing.add_source(hand(updates));
                {
                    let mut ports = page.ports.borrow_mut();
                    ports.link(UnitId::SEED_BTC, "By hand", "");
                    let btc = ports
                        .units
                        .units
                        .iter_mut()
                        .find(|unit| unit.id == UnitId::SEED_BTC)
                        .expect("BTC is on the sample");
                    for price in &mut btc.prices {
                        price.written_at = clock().now() - Duration::from_secs(hours * 3600);
                    }
                }
                page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
                let view = page.view();
                let line = view
                    .units
                    .into_iter()
                    .find(|unit| unit.id == UnitId::SEED_BTC)
                    .expect("listed");
                (line, view.history.expect("history").warning)
            };

            let (line, warning) = reading(crate::Updates::Daily, 49);
            assert!(line.out_of_date);
            assert_eq!(line.not_priced_tag.as_deref(), Some("price due"));
            assert_eq!(line.fetch_failed_tag, None);
            assert_eq!(warning.as_deref(), Some("⚠ Out of date · Price due"));

            let (line, warning) = reading(crate::Updates::Daily, 47);
            assert!(!line.out_of_date);
            assert_eq!(line.fetch_failed_tag, None);
            assert_eq!(warning, None);

            let (line, _) = reading(crate::Updates::ManualOnly, 24 * 400);
            assert!(!line.out_of_date, "Manual only never reminds");
            assert_eq!(line.fetch_failed_tag, None);
        }

        #[test]
        fn a_request_less_source_with_no_price_yet_has_neither_tag() {
            let page = Page::new();
            page.pricing
                .add_source(crate::fake::request_less_source("By hand"));
            {
                let mut ports = page.ports.borrow_mut();
                ports.link(UnitId::SEED_BTC, "By hand", "");
                let btc = ports
                    .units
                    .units
                    .iter_mut()
                    .find(|unit| unit.id == UnitId::SEED_BTC)
                    .expect("BTC is on the sample");
                btc.prices.clear();
            }
            let line = page
                .view()
                .units
                .into_iter()
                .find(|unit| unit.id == UnitId::SEED_BTC)
                .expect("listed");
            assert_eq!(line.not_priced_tag, None);
            assert_eq!(line.fetch_failed_tag, None);
        }

        fn last_fetch(page: &Page) -> Option<String> {
            facts(&source_group(&pane(page)))
                .into_iter()
                .find(|(label, _)| *label == "Last fetch")
                .map(|(_, value)| value.to_string())
        }

        fn eur_line(page: &Page, eur: UnitId) -> UnitLine {
            page.view()
                .units
                .into_iter()
                .find(|unit| unit.id == eur)
                .expect("eur listed")
        }

        #[test]
        fn the_pane_reads_a_fetch_ago_and_a_failure_with_its_reason_while_another_is_asked() {
            let mut on = fetching();
            on.page.send(UnitsPageEvent::SetDocked(true));
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert_eq!(last_fetch(&on.page), None, "not fetched on this Client");
            let now = clock().now();
            let four_ago = now - Duration::from_secs(4 * 60);

            on.page.pricing.set_fetch(
                on.eur,
                UnitFetch {
                    asked: false,
                    last: Some(LastFetched::Fetched { at: four_ago }),
                },
            );
            assert_eq!(
                last_fetch(&on.page).as_deref(),
                Some("Fetched 4 minutes ago")
            );
            assert_eq!(eur_line(&on.page, on.eur).fetch_failed_tag, None);

            on.page.pricing.set_fetch(
                on.eur,
                UnitFetch {
                    asked: true,
                    last: Some(LastFetched::Failed {
                        at: four_ago,
                        reason: "Not found: Frankfurter has no EUR in AUD".into(),
                        retry_at: now + Duration::from_secs(11 * 60),
                    }),
                },
            );
            assert_eq!(
                last_fetch(&on.page).as_deref(),
                Some(
                    "Failed 4 minutes ago · Not found: Frankfurter has no EUR in AUD · tries again in 11 minutes"
                )
            );
            let line = eur_line(&on.page, on.eur);
            assert_eq!(line.fetch_failed_tag.as_deref(), Some("fetch failed"));
            assert_eq!(
                line.last_age.as_deref(),
                Some("Fetching\u{2026}"),
                "another fetch is asked"
            );
        }

        #[test]
        fn the_panes_url_is_the_sources_address_and_absent_without_one() {
            let mut on = fetching();
            on.page.send(UnitsPageEvent::SetDocked(true));
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            let url = |page: &Page| {
                facts(&source_group(&pane(page)))
                    .into_iter()
                    .find(|(label, _)| *label == "URL")
                    .map(|(_, value)| value.to_string())
            };
            assert_eq!(
                url(&on.page).as_deref(),
                Some("https://api.frankfurter.dev")
            );

            let mut sources = on.page.pricing.sources();
            for source in &mut sources {
                if source.link_key == "frankfurter" {
                    source.address = None;
                }
            }
            on.page.pricing.set_sources(sources);
            assert_eq!(url(&on.page), None, "a request-less source has no URL row");
        }

        #[test]
        fn a_page_with_no_fetching_offers_no_fetch_by_key_menu_or_pane() {
            let mut on = fetching();
            on.page.pricing.set_fetches(false);
            on.page.send(UnitsPageEvent::SetDocked(true));
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));

            assert!(!offers_fetch(&on.page));
            assert_eq!(on.page.send(UnitsPageEvent::FetchNow(None)), []);
            let PaneGroup::Unit(unit) = &pane(&on.page)[0] else {
                panic!("UNIT first")
            };
            assert!(!button_slugs(&unit.buttons).contains(&"fetch-now"));

            on.page.pricing.set_fetches(true);
            let PaneGroup::Unit(unit) = &pane(&on.page)[0] else {
                panic!("UNIT first")
            };
            assert!(button_slugs(&unit.buttons).contains(&"fetch-now"));
        }

        #[test]
        fn a_page_with_no_fetching_offers_no_f() {
            let mut page = Page::new();
            page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));

            assert!(!offers_fetch(&page));
        }

        /// EUR, linked to Frankfurter with a stale price and a failed fetch, made the base Unit.
        fn linked_base() -> Fetching {
            let mut on = fetching();
            on.page.ports.borrow_mut().base_unit.0 = on.eur;
            for unit in &mut on.page.ports.borrow_mut().units.units {
                if unit.id == on.eur {
                    unit.set_price(
                        lib_core::Money(bigdecimal::BigDecimal::from(2)),
                        clock().today(),
                        clock().today(),
                        clock().now() - Duration::from_secs(400 * 24 * 3600),
                    );
                }
            }
            let now = clock().now();
            on.page.pricing.set_fetch(
                on.eur,
                UnitFetch {
                    asked: false,
                    last: Some(LastFetched::Failed {
                        at: now,
                        reason: "Offline".into(),
                        retry_at: now + Duration::from_secs(60),
                    }),
                },
            );
            on.page.send(UnitsPageEvent::SetDocked(true));
            on.page.send(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            on
        }

        #[test]
        fn the_base_unit_offers_neither_fetch_price_now_nor_set_price() {
            let mut on = linked_base();

            assert!(!offers_fetch(&on.page));
            assert_eq!(on.page.send(UnitsPageEvent::FetchNow(None)), []);
            assert_eq!(on.page.send(UnitsPageEvent::SetPrice(None)), []);
            let actions: Vec<_> = on
                .page
                .view()
                .selected_actions
                .iter()
                .map(|entry| entry.action)
                .collect();
            assert!(!actions.contains(&MenuAction::FetchNow));
            assert!(!actions.contains(&MenuAction::SetPrice));
            let PaneGroup::Unit(unit) = &pane(&on.page)[0] else {
                panic!("UNIT first")
            };
            let slugs = button_slugs(&unit.buttons);
            assert!(!slugs.contains(&"fetch-now") && !slugs.contains(&"set-price"));
        }

        #[test]
        fn the_base_unit_never_shows_out_of_date_price_due_or_fetch_failed() {
            let on = linked_base();
            let view = on.page.view();
            let line = view
                .units
                .iter()
                .find(|unit| unit.id == on.eur)
                .expect("listed");

            assert!(!line.out_of_date);
            assert_eq!(line.fetch_failed_tag, None);
            assert_eq!(line.not_priced_tag, None);
            assert_eq!(view.history.expect("history").warning, None);
        }

        #[test]
        fn the_base_units_pane_keeps_the_source_and_says_it_is_dormant() {
            let on = linked_base();
            let group = source_group(&pane(&on.page));
            let facts = facts(&group);

            assert!(facts.contains(&("Price source", "Not priced while it is the base unit")));
            assert!(facts.iter().any(|(label, _)| *label == "URL"));
            assert!(
                !facts
                    .iter()
                    .any(|(label, _)| *label == "Updates" || *label == "Last fetch")
            );
        }

        #[test]
        fn the_base_units_price_history_says_it_has_no_price_though_prices_are_stored() {
            let on = linked_base();
            let history = history(&on.page);

            assert_eq!(
                history.empty.as_deref(),
                Some("EUR is the base unit: everything is valued in it, so it has no price.")
            );
            assert!(history.rows.is_empty());
            assert!(
                on.page
                    .ports
                    .borrow()
                    .units
                    .unit(on.eur)
                    .is_some_and(|unit| !unit.prices.is_empty()),
                "the stored prices stay"
            );
        }
    }

    fn history(page: &Page) -> PriceHistory {
        page.view().history.expect("a PRICE HISTORY")
    }

    #[test]
    fn price_history_shows_the_selected_units_newest_twelve_weeks_with_this_week_provisional() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let history = history(&page);

        assert_eq!(history.unit, UnitId::SEED_BTC);
        assert_eq!(history.heading, "Price history");
        assert_eq!(history.subtitle, "BTC · CoinGecko");
        assert_eq!(history.flag.as_deref(), Some("this week · provisional"));
        assert_eq!(history.open_hint, "enter all prices");
        let columns = &history.columns;
        assert_eq!(
            [
                &columns.week,
                &columns.open,
                &columns.high,
                &columns.low,
                &columns.close,
                &columns.change
            ],
            ["Week", "Open", "High", "Low", "Close", "Change"]
        );
        assert_eq!(history.rows.len(), 12);
        // The tests' clock reads Wednesday 21 Oct 2026, in the week of Monday 19 Oct.
        let newest = &history.rows[0];
        assert_eq!(newest.label, "Oct 19, 2026");
        assert_eq!(newest.close, "148,212.40");
        assert_eq!(newest.provisional.as_deref(), Some("provisional"));
        assert!(
            newest.open.contains('.') && newest.change.ends_with('%'),
            "{newest:?}"
        );
        assert_eq!(history.rows[1].provisional, None);
        assert_eq!(history.rows[11].label, "Aug 3, 2026");
        for row in &history.rows {
            let expected = if row.change.starts_with('-') || row.change.starts_with('\u{2212}') {
                Trend::Falling
            } else {
                Trend::Rising
            };
            assert_eq!(row.trend, expected, "{row:?}");
        }
        assert_eq!(
            history.count.as_deref(),
            Some("Newest week first · 12 of 52 weeks")
        );
        assert_eq!(
            history.pane_hint.as_deref(),
            Some("enter opens all 52 weeks")
        );
        assert_eq!(history.sparkline.len(), 52);
        assert_eq!(history.sparkline.last(), Some(&148_212.40));
        assert_eq!(history.empty, None);
    }
    #[test]
    fn a_unit_on_a_custom_source_with_no_history_request_says_its_past_weeks_fill_only_by_hand() {
        let mut page = Page::new();
        let source = {
            let source = PricingSource {
                note: None,
                has_history: false,
                ..crate::fake::custom_source("Prices", "https://prices.example")
            };
            page.pricing.add_source(source.clone());
            page.ports
                .borrow_mut()
                .link(UnitId::SEED_VAS, &source.name, "VAS");
            source
        };

        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        assert_eq!(
            history(&page).backfill.as_deref(),
            Some("Prices has no history request, so past weeks fill only by hand")
        );

        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        assert_eq!(history(&page).backfill, None, "CoinGecko has one");

        page.pricing.remove_source("Prices");
        page.pricing.add_source(PricingSource {
            note: None,
            has_history: true,
            ..source
        });
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        assert_eq!(history(&page).backfill, None, "once it has one");
    }

    fn labels_on(source: Option<PricingSource>) -> Vec<String> {
        let mut page = Page::new();
        let key = source
            .as_ref()
            .map_or("coingecko".to_string(), |source| source.link_key.clone());
        if let Some(source) = source {
            page.pricing.add_source(source);
        }
        page.ports.borrow_mut().link(UnitId::SEED_VAS, &key, "");
        page.send(UnitsPageEvent::SetDocked(true));
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        source_group(&pane(&page))
            .facts
            .iter()
            .map(|fact| fact.label.clone())
            .collect()
    }

    #[test]
    fn a_request_less_source_with_a_note_shows_note_after_source_and_no_url() {
        let labels = labels_on(Some(PricingSource {
            note: Some("Look it up at the broker".to_string()),
            ..crate::fake::request_less_source("By hand")
        }));
        assert_eq!(labels[..2], ["Source", "Note"], "{labels:?}");
        assert!(!labels.contains(&"URL".to_string()), "{labels:?}");
    }

    #[test]
    fn a_custom_source_with_a_request_and_a_note_shows_both() {
        let labels = labels_on(Some(PricingSource {
            note: Some("A note".to_string()),
            ..crate::fake::custom_source("Pairs", "https://pairs.example")
        }));
        assert_eq!(labels[..3], ["Source", "Note", "URL"], "{labels:?}");
    }

    #[test]
    fn a_built_in_source_shows_no_note() {
        let labels = labels_on(None);
        assert!(!labels.contains(&"Note".to_string()), "{labels:?}");
        assert!(labels.contains(&"URL".to_string()), "{labels:?}");
    }

    #[test]
    fn a_unit_on_a_request_less_source_says_nothing_of_a_history_request() {
        let mut page = Page::new();
        page.pricing
            .add_source(crate::fake::request_less_source("By hand"));
        page.ports
            .borrow_mut()
            .link(UnitId::SEED_VAS, "By hand", "");

        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));

        assert_eq!(history(&page).backfill, None);
    }

    #[test]
    fn price_history_says_why_the_base_and_an_unpriced_unit_have_none() {
        let mut page = Page::new();
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_AUD)));
        let base = history(&page);
        assert_eq!(base.subtitle, "AUD");
        assert_eq!(
            base.empty.as_deref(),
            Some("AUD is the base unit: everything is valued in it, so it has no price.")
        );
        assert!(base.rows.is_empty() && base.count.is_none() && base.flag.is_none());

        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        let vas = history(&page);
        assert_eq!(vas.subtitle, "VAS", "a Unit with no source names none");
        assert_eq!(
            vas.empty.as_deref(),
            Some("VAS has no prices yet. A fetch or backfill will fill this.")
        );
        assert!(vas.pane_hint.is_none() && vas.sparkline.is_empty());
    }

    #[test]
    fn a_hand_priced_units_history_shows_only_its_priced_weeks_with_no_open_high_or_low() {
        let mut page = Page::new();
        let mut vas = page
            .ports
            .borrow()
            .units
            .unit(UnitId::SEED_VAS)
            .expect("VAS");
        let at = test_support::now();
        let day = |d| Date::ymd(2026, 10, d);
        vas.set_price(
            lib_core::Money(bigdecimal::BigDecimal::from(42)),
            day(5),
            day(21),
            at,
        );
        vas.set_price(
            lib_core::Money(bigdecimal::BigDecimal::from(40)),
            day(21),
            day(21),
            at,
        );
        vas.set_price(
            lib_core::Money(bigdecimal::BigDecimal::from(41)),
            day(21),
            day(21),
            at,
        );
        page.ports.borrow_mut().units.upsert_unit(vas);
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));
        let history = history(&page);

        let weeks: Vec<_> = history.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(weeks, ["Oct 19, 2026", "Oct 5, 2026"]);
        let newest = &history.rows[0];
        assert_eq!(newest.close, "41.00");
        assert_eq!(
            (
                newest.open.as_str(),
                newest.high.as_str(),
                newest.low.as_str()
            ),
            ("—", "—", "—")
        );
        assert_eq!(newest.change, "—", "no week before it to compare");
        assert_eq!(newest.trend, Trend::Flat);
        assert_eq!(
            history.count.as_deref(),
            Some("Newest week first · 2 of 2 weeks")
        );
    }

    #[test]
    fn docked_the_pane_carries_price_history_after_unit_and_rebinding_open_renames_its_hints() {
        let mut page = Page::with(KeyBindingConfig::overriding("units.open", "o"));
        page.send(UnitsPageEvent::SetDocked(true));
        page.send(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        let groups = pane(&page);

        let PaneGroup::History(group) = &groups[1] else {
            panic!("PRICE HISTORY after UNIT: {:?}", slugs(&groups))
        };
        assert_eq!(Some(&**group), page.view().history.as_ref());
        assert_eq!(group.open_hint, "o all prices");
        assert_eq!(group.pane_hint.as_deref(), Some("o opens all 52 weeks"));
    }

    #[test]
    fn rendering_the_page_asks_for_fetch_facts_only_of_units_on_a_source_with_a_request() {
        let (ports, shared) = test_support::sample();
        let pricing = Rc::new(FakeUnitPricing::default());
        let presenter = UnitsPagePresenter::new(
            shared,
            pricing.clone(),
            clock(),
            &KeyBindingConfig::default(),
        );
        let page = Page {
            ports: ports.clone(),
            pricing: pricing.clone(),
            presenter,
            router: RecordingRouter::default(),
        };
        let sources = pricing.sources();
        let fetched: Vec<UnitId> = ports
            .borrow()
            .units
            .units
            .iter()
            .filter(|unit| PricingState::among(unit, &sources).fetched().is_some())
            .map(|unit| unit.id)
            .collect();
        assert!(
            fetched.contains(&UnitId::SEED_BTC),
            "the contrast: CoinGecko fetches"
        );

        page.view();

        let mut asks = pricing.fetch_asks();
        asks.sort();
        let mut expected = fetched;
        expected.sort();
        assert_eq!(asks, expected);
    }
}
