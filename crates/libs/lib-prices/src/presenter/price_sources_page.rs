//! Settings › Price Sources (#1858, DESKTOP-210, DESKTOP-211, DESKTOP-140): a This device page, so
//! it works with no Ledger open. One table of every Price Source, NAME · SOURCE · VALUES · LAST
//! UPDATED, its row menu and detail pane, Add, Edit, Delete, Test and Fetch now, and where their
//! outcomes land. VALUES, LAST UPDATED, the pane's VALUES and Fetch now read the Open Ledger, which
//! the Client hands in and takes away ([`PriceSourcesPagePresenter::set_ledger`]) without the page
//! losing its selection or ACTIVITY.
//!
//! On the Desktop it also answers the Units page's pricing hand-offs (#1878): Add price source…
//! ([`PriceSourcesPageEvent::NewFromUnits`] and [`PriceSourcesPageEvent::AddLinkedSource`]), fetch
//! a Unit and fetch all. The page isn't showing while Units hands off, so what those start always
//! Toasts and is logged in ACTIVITY, whatever its docking; the page's own `n` only does so below
//! X-Large.
//!
//! It is not the table beside Units ([`super::PriceSourcesTablePresenter`]), which the TUI keeps;
//! the two share the row and pane building and the Unit hand-offs. Every Test here runs through the
//! device's tests ([`super::DevicePriceTests`]), a Ledger open or not; Fetch now runs through the
//! Open Ledger's fetching.

use lib_core::{Clock, PriceSourceId, Timestamp, UnitId};
use lib_list_cursor::{Step, resolve, step_id};
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::keymap::{DELETE, EDIT, KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP, NEW};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::{Hint, count};

use super::PriceSourcesOutcome;
use super::price_source_test::PriceSourceTest;
use super::price_sources_table::{
    RowFacts, SourceKind, SourceLine, SourceMenu, refused_line, source_actions, source_line,
    tell_started,
};
use super::source_pane::{PaneInput, pane_of};
use super::unit_hand_offs;
use crate::fetching::SharedFetching;
use crate::interactor::FetchSource;
use crate::keymap::{FETCH, TEST, price_sources_page_keymap};
use crate::protocols::{
    PriceSourcesDialog, PriceSourcesRouter, SharedPorts, SharedPriceSources, SourceCatalogue,
};
use crate::{PriceSource, SourceOrigin, UnitRow, msg};
use lib_units::UnitsPorts;
use lib_units::presenter::{ActivityLine, DetailPane, MenuAction, MenuEntry};

/// What the page is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSourcesPageEvent {
    /// `j`/`k`, `g g`, `G`, `Ctrl-d`/`Ctrl-u`: the table, stopping at its edges.
    Move(Step),
    /// A click on a row.
    Select(PriceSourceId),
    /// A double-click on a row: selects it and opens its Edit Dialog.
    Activate(PriceSourceId),
    /// `n` and the **+** over the table: the Add price source Dialog.
    New,
    /// The Units page's `UnitsRouter::add_source`: the same Add price source Dialog as `New`, but
    /// its outcome Toasts whatever the page's docking, as every Units hand-off's does.
    NewFromUnits,
    /// `e`, `d`, `t` and `f` on the selected source.
    Edit,
    Delete,
    Test,
    FetchNow,
    /// `enter`: the selected source's Edit Dialog.
    Open,
    /// A right-click on a row. A row with no actions opens no menu.
    OpenMenu(PriceSourceId),
    CloseMenu,
    /// An entry of the open menu.
    Menu(MenuAction),
    /// A detail pane button: `action` on the source, as its menu entry runs it.
    Action(MenuAction, PriceSourceId),
    /// Whether the detail pane is docked (X-Large), which sends the outcomes of the page's own
    /// Dialogs to ACTIVITY alone. A Dialog a Units hand-off opened Toasts either way.
    SetDocked(bool),
    /// The open Dialog closed, with what its confirm did or `None` when cancelled.
    DialogClosed(Option<PriceSourcesOutcome>),
    /// The Units page's `UnitsRouter::add_linked_source`: the Add Dialog for the source Unit `id`'s
    /// link names, only while this device lacks it, the Unit fetched once it is saved.
    AddLinkedSource(UnitId),
    /// The Units page's `UnitsRouter::fetch_unit`: the Unit's price now, from its source.
    FetchUnit(UnitId),
    /// The Units page's `UnitsRouter::fetch_all`: every fetching source, one round each.
    FetchAll,
}

/// The Open Ledger as the page reads it: its Units, its fetching (`None` with no price feed) and
/// its file name, which a fetch's ACTIVITY line names.
#[derive(Clone)]
pub struct PageLedger {
    pub ports: SharedPorts,
    pub fetching: Option<SharedFetching>,
    pub file: String,
}

/// The table's column headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageColumns {
    pub name: String,
    pub source: String,
    pub values: String,
    pub last_updated: String,
}

/// One row: the source's line, as the table beside Units draws it, and its VALUES.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceSourceRow {
    pub line: SourceLine,
    /// The codes of the Open Ledger's active Units on the source, `—` when none, blank with no
    /// Ledger open.
    pub values: String,
}

/// The page as drawn. Not `Eq`: its pane's types are shared with the Units table's.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceSourcesPageViewModel {
    /// `this device · 3 price sources`, the heading's meta.
    pub heading_note: String,
    pub columns: PageColumns,
    pub rows: Vec<PriceSourceRow>,
    /// The note under the table.
    pub note: String,
    /// One line per configuration file whose Price Sources weren't read, naming it and its fix.
    pub sources_refused: Vec<String>,
    /// The status-line legend, as `(chord, action)`.
    pub hints: Vec<Hint>,
    /// What the selected row offers, for the detail pane's buttons.
    pub selected_actions: Vec<MenuEntry>,
    pub menu: Option<SourceMenu>,
    pub docked: bool,
    /// This session's Price Sources outcomes, newest first, kept as Ledgers open and close.
    pub activity: Vec<ActivityLine>,
    /// The detail pane, while docked.
    pub pane: Option<DetailPane<PriceSourcesPageEvent>>,
    pub open_dialog: Option<PriceSourcesDialog>,
    pub ledger_open: bool,
}

/// Where the open Dialog was started: by the page itself, or by a Units hand-off, whose outcome
/// always Toasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Page,
    Units,
}

pub struct PriceSourcesPagePresenter {
    sources: SharedPriceSources,
    clock: Clock,
    keymap: Keymap<PriceSourcesPageEvent>,
    /// The device's tests, every Test on the page runs through; `None` with no price feed.
    tests: Option<SharedFetching>,
    /// The Open Ledger, `None` with none open.
    ledger: Option<PageLedger>,
    /// It may name a source that is gone, so it is read through [`Self::selection`].
    selected: Option<PriceSourceId>,
    menu: Option<PriceSourceId>,
    docked: bool,
    activity: Vec<ActivityLine>,
    /// The open Dialog and where it was started.
    open_dialog: Option<(PriceSourcesDialog, Origin)>,
}

impl PriceSourcesPagePresenter {
    /// The page on the device's `sources`, testing through `tests`, the device's tests (`None`
    /// with no price feed), timed by `clock`, with no Ledger open and its keys from `config`.
    pub fn new(
        sources: SharedPriceSources,
        tests: Option<SharedFetching>,
        clock: Clock,
        config: &KeyBindingConfig,
    ) -> Self {
        Self {
            sources,
            clock,
            keymap: price_sources_page_keymap(config),
            tests,
            ledger: None,
            selected: None,
            menu: None,
            docked: false,
            activity: Vec::new(),
            open_dialog: None,
        }
    }

    /// A Ledger opened (`Some`) or closed (`None`): VALUES, LAST UPDATED, the pane and Fetch now
    /// read it from now on. The selection and ACTIVITY stay.
    pub fn set_ledger(&mut self, ledger: Option<PageLedger>) {
        self.ledger = ledger;
        self.menu = None;
    }

    /// Selects source `id`: Units' Open source shows it here.
    pub fn select(&mut self, id: PriceSourceId) {
        self.selected = Some(id);
        self.menu = None;
    }

    /// The Open Ledger's ports, `None` with none open: what a Dialog the page opens reads.
    pub fn ledger_ports(&self) -> Option<SharedPorts> {
        self.ledger.as_ref().map(|ledger| ledger.ports.clone())
    }

    /// The device's tests every Test on the page runs through, `None` with no price feed: what a
    /// Dialog the page opens tests through.
    pub fn tests(&self) -> Option<SharedFetching> {
        self.tests.clone()
    }
}

impl Presenter for PriceSourcesPagePresenter {
    type Event = PriceSourcesPageEvent;
    type ViewModel = PriceSourcesPageViewModel;
    type Router<'r> = dyn PriceSourcesRouter + 'r;

    fn handle(&mut self, event: PriceSourcesPageEvent, router: &mut Self::Router<'_>) {
        self.handle_event(event, router);
    }

    fn view_model(&self) -> PriceSourcesPageViewModel {
        self.view()
    }

    /// `SetDocked` only for a change.
    fn takes(&self, event: &PriceSourcesPageEvent) -> bool {
        match event {
            PriceSourcesPageEvent::SetDocked(docked) => *docked != self.docked,
            _ => true,
        }
    }
}

impl PagePresenter for PriceSourcesPagePresenter {
    type Outcome = PriceSourcesOutcome;

    fn dialog_closed(outcome: Option<PriceSourcesOutcome>) -> Option<PriceSourcesPageEvent> {
        Some(PriceSourcesPageEvent::DialogClosed(outcome))
    }

    fn keymap(&self) -> &Keymap<PriceSourcesPageEvent> {
        &self.keymap
    }

    fn rebind(&mut self, keys: &KeyBindingConfig) {
        self.keymap = price_sources_page_keymap(keys);
    }
}

impl PriceSourcesPagePresenter {
    fn handle_event(&mut self, event: PriceSourcesPageEvent, router: &mut dyn PriceSourcesRouter) {
        // Any event but the menu's own closes it, as a key or click elsewhere does.
        let menu = self.menu.take();
        match event {
            PriceSourcesPageEvent::Move(step) => {
                let rows = self.rows();
                if let Some(id) = step_id(&rows, resolve(rows.iter().copied(), self.selected), step)
                {
                    self.selected = Some(id);
                }
            }
            PriceSourcesPageEvent::CloseMenu => {}
            PriceSourcesPageEvent::Select(id) => self.selected = Some(id),
            PriceSourcesPageEvent::Activate(id) => {
                self.selected = Some(id);
                self.run(MenuAction::EditSource, id, router);
            }
            PriceSourcesPageEvent::New => {
                self.open(PriceSourcesDialog::AddPriceSource, Origin::Page, router);
            }
            PriceSourcesPageEvent::NewFromUnits => {
                self.open(PriceSourcesDialog::AddPriceSource, Origin::Units, router);
            }
            PriceSourcesPageEvent::Edit | PriceSourcesPageEvent::Open => {
                self.run_on_selection(MenuAction::EditSource, router);
            }
            PriceSourcesPageEvent::Delete => {
                self.run_on_selection(MenuAction::DeleteSource, router);
            }
            PriceSourcesPageEvent::Test => self.run_on_selection(MenuAction::TestSource, router),
            PriceSourcesPageEvent::FetchNow => {
                if self.ledger.is_none() {
                    router.notify(Notice::Status(msg::prices_status_fetch_needs_ledger()));
                } else {
                    self.run_on_selection(MenuAction::FetchNow, router);
                }
            }
            PriceSourcesPageEvent::OpenMenu(id) => {
                if self.actions(id).is_some_and(|actions| !actions.is_empty()) {
                    self.selected = Some(id);
                    self.menu = Some(id);
                }
            }
            PriceSourcesPageEvent::Menu(action) => {
                if let Some(id) = menu {
                    self.run(action, id, router);
                }
            }
            PriceSourcesPageEvent::Action(action, id) => self.run(action, id, router),
            PriceSourcesPageEvent::SetDocked(docked) => {
                self.docked = docked;
                self.menu = menu;
            }
            PriceSourcesPageEvent::DialogClosed(outcome) => self.closed(outcome, router),
            PriceSourcesPageEvent::AddLinkedSource(id) => {
                let not_on_device = self.ledger.as_ref().is_some_and(|ledger| {
                    unit_hand_offs::not_on_device(
                        &*ledger.ports.borrow(),
                        &self.sources.catalogue(),
                        id,
                    )
                });
                if not_on_device {
                    self.open(
                        PriceSourcesDialog::AddPriceSourceFor(id),
                        Origin::Units,
                        router,
                    );
                }
            }
            PriceSourcesPageEvent::FetchUnit(id) => self.fetch_unit(id, router),
            PriceSourcesPageEvent::FetchAll => {
                self.fetch_logged(router, |ports, catalogue, fetching, now, logged| {
                    unit_hand_offs::fetch_all(ports, catalogue, fetching, now, logged);
                })
            }
        }
    }

    /// The Open Ledger and its fetching, `None` with none open or no price feed.
    fn ledger_and_fetching(&self) -> Option<(PageLedger, SharedFetching)> {
        let ledger = self.ledger.clone()?;
        let fetching = ledger.fetching.clone()?;
        Some((ledger, fetching))
    }

    /// Runs one of `unit_hand_offs`' fetches over the Open Ledger, what it says Toasted and logged
    /// in ACTIVITY. With no Ledger open or no price feed, nothing runs.
    fn fetch_logged(
        &mut self,
        router: &mut dyn PriceSourcesRouter,
        run: impl FnOnce(
            &dyn UnitsPorts,
            &SourceCatalogue,
            &SharedFetching,
            Timestamp,
            &mut Logged<'_, '_>,
        ),
    ) {
        let Some((ledger, fetching)) = self.ledger_and_fetching() else {
            return;
        };
        let mut logged = Logged::new(router);
        run(
            &*ledger.ports.borrow(),
            &self.sources.catalogue(),
            &fetching,
            self.clock.now(),
            &mut logged,
        );
        self.log_all(logged.toasts);
    }

    /// Units' `f` on Unit `id`: what it comes to Toasts and is logged in ACTIVITY, since the page
    /// isn't showing whatever its docking.
    fn fetch_unit(&mut self, id: UnitId, router: &mut dyn PriceSourcesRouter) {
        self.fetch_logged(router, |ports, catalogue, fetching, now, logged| {
            unit_hand_offs::fetch_unit(ports, catalogue, fetching, now, id, logged);
        });
    }

    /// Logs each of `texts` in ACTIVITY in turn, so the last is at the top.
    fn log_all(&mut self, texts: Vec<String>) {
        for text in texts {
            self.log(text);
        }
    }

    /// A Dialog's outcome: a saved key clears its source's key failures on the Open Ledger's
    /// fetching, the change goes to History, and it lands in ACTIVITY, toasting too below X-Large.
    fn closed(
        &mut self,
        outcome: Option<PriceSourcesOutcome>,
        router: &mut dyn PriceSourcesRouter,
    ) {
        let open = self.open_dialog.take();
        let dialog = open.map(|(dialog, _)| dialog);
        let Some(outcome) = outcome else {
            return;
        };
        if let PriceSourcesOutcome::SourceSaved {
            key_stored: Some(source),
            ..
        } = &outcome
            && let Some(fetching) = self.ledger_fetching()
        {
            let catalogue = self.sources.catalogue();
            if let Some(source) = catalogue.source(*source) {
                fetching.borrow_mut().key_stored(&source);
            }
        }
        router.notify(Notice::Changed(outcome.changed(dialog)));
        self.log(outcome.activity());
        // A Units hand-off's Dialog Toasts even docked: the page isn't showing there.
        let started_by_units = open.is_some_and(|(_, origin)| origin == Origin::Units);
        if !self.docked || started_by_units {
            router.notify(Notice::Toast(ToastKind::Success, outcome.toast()));
        }
        // The Unit now reads the source it names, so it fetches at once.
        if let (
            PriceSourcesOutcome::SourceSaved { .. },
            Some(PriceSourcesDialog::AddPriceSourceFor(id)),
        ) = (&outcome, dialog)
        {
            self.fetch_unit(id, router);
        }
    }

    /// Puts `text` at the top of ACTIVITY, at the local time.
    fn log(&mut self, text: String) {
        ActivityLine::log(&mut self.activity, &self.clock, text);
    }

    fn ledger_fetching(&self) -> Option<SharedFetching> {
        self.ledger.as_ref()?.fetching.clone()
    }

    /// The Open Ledger's active Units, none with no Ledger open.
    fn active_units(&self) -> Vec<UnitRow> {
        let Some(ledger) = &self.ledger else {
            return Vec::new();
        };
        let ports = ledger.ports.borrow();
        ports
            .units()
            .units()
            .into_iter()
            .filter(|unit| unit.is_active)
            .collect()
    }

    fn view(&self) -> PriceSourcesPageViewModel {
        let units = self.active_units();
        let by_code = lib_units::units_by_code(&units);
        let catalogue = self.sources.catalogue();
        let sources = catalogue.sources();
        let selection = resolve(sources.iter().map(|source| source.id), self.selected);
        let now = self.clock.now();
        let ledger_fetching = self.ledger_fetching();
        let fetching = ledger_fetching.as_ref().map(|fetching| fetching.borrow());
        let fetching = fetching.as_deref();
        let ledger_open = self.ledger.is_some();
        let facts = RowFacts {
            catalogue: &catalogue,
            units: ledger_open.then_some(units.as_slice()),
            now,
            fetching,
        };
        let rows = sources
            .iter()
            .map(|source| {
                let line = source_line(&facts, source, selection == Some(source.id));
                let values = if ledger_open {
                    let codes: Vec<&str> = by_code
                        .iter()
                        .filter(|unit| source.links(unit))
                        .map(|unit| unit.code.as_str())
                        .collect();
                    if codes.is_empty() {
                        lib_units::msg::units_none()
                    } else {
                        codes.join(", ")
                    }
                } else {
                    String::new()
                };
                PriceSourceRow { line, values }
            })
            .collect();
        let selected = selection.and_then(|id| sources.iter().find(|source| source.id == id));
        let entries = |source: &PriceSource<'_>| {
            self.actions_of(source)
                .iter()
                .map(|action| action.entry())
                .collect::<Vec<_>>()
        };
        PriceSourcesPageViewModel {
            heading_note: msg::prices_page_heading_note(count(sources.len())),
            columns: PageColumns {
                name: lib_locale::msg::column_name(),
                source: lib_units::msg::units_column_source(),
                values: msg::prices_column_values(),
                last_updated: lib_units::msg::units_column_last_updated(),
            },
            rows,
            note: msg::prices_page_note(),
            sources_refused: catalogue.refused().iter().map(refused_line).collect(),
            hints: self.hints(selected.map(|source| self.actions_of(source))),
            selected_actions: selected.map(entries).unwrap_or_default(),
            menu: self.menu.and_then(|id| {
                let source = sources.iter().find(|source| source.id == id)?;
                Some(SourceMenu {
                    source: id,
                    entries: entries(source),
                })
            }),
            docked: self.docked,
            activity: self.activity.clone(),
            pane: self.docked.then(|| {
                pane_of(
                    &PaneInput {
                        catalogue: &catalogue,
                        units: &units,
                        activity: &self.activity,
                        now,
                        fetching,
                        ledger_open,
                    },
                    selected,
                    PriceSourcesPageEvent::Action,
                )
            }),
            open_dialog: self.open_dialog.map(|(dialog, _)| dialog),
            ledger_open,
        }
    }

    /// What `source` offers: Fetch now only with the Open Ledger fetching, and neither Test nor
    /// Fetch now on a request-less source.
    fn actions_of(&self, source: &PriceSource<'_>) -> Vec<MenuAction> {
        source_actions(
            SourceKind::of(source),
            source.endpoint().is_some(),
            self.ledger_fetching().is_some(),
        )
    }

    /// Every source in drawn order.
    fn rows(&self) -> Vec<PriceSourceId> {
        self.sources
            .catalogue()
            .sources()
            .iter()
            .map(|source| source.id)
            .collect()
    }

    /// The selected source, or the first while nothing (or a removed source) is selected.
    fn selection(&self) -> Option<PriceSourceId> {
        resolve(self.rows(), self.selected)
    }

    /// The actions source `id` offers, `None` when it is gone.
    fn actions(&self, id: PriceSourceId) -> Option<Vec<MenuAction>> {
        let catalogue = self.sources.catalogue();
        let source = catalogue.source(id)?;
        Some(self.actions_of(&source))
    }

    fn run_on_selection(&mut self, action: MenuAction, router: &mut dyn PriceSourcesRouter) {
        if let Some(id) = self.selection() {
            self.run(action, id, router);
        }
    }

    /// Runs `action` on source `id` when it offers it, as its menu entry, key or button does: on
    /// a source that is gone, each does nothing.
    fn run(&mut self, action: MenuAction, id: PriceSourceId, router: &mut dyn PriceSourcesRouter) {
        if !self
            .actions(id)
            .is_some_and(|actions| actions.contains(&action))
        {
            return;
        }
        match action {
            MenuAction::FetchNow => self.fetch_source(id, router),
            MenuAction::TestSource => self.test_source(id, router),
            MenuAction::EditSource => {
                self.open(
                    PriceSourcesDialog::EditPriceSource(id),
                    Origin::Page,
                    router,
                );
            }
            MenuAction::DeleteSource => {
                self.open(
                    PriceSourcesDialog::DeletePriceSource(id),
                    Origin::Page,
                    router,
                );
            }
            MenuAction::Prices
            | MenuAction::EditUnit
            | MenuAction::SetPrice
            | MenuAction::ReactivateUnit
            | MenuAction::DeleteUnit => {}
        }
    }

    fn open(
        &mut self,
        dialog: PriceSourcesDialog,
        origin: Origin,
        router: &mut dyn PriceSourcesRouter,
    ) {
        if router.open_dialog(dialog) {
            self.open_dialog = Some((dialog, origin));
        }
    }

    /// Tests source `id` in the background through the device's tests, with a Toast: on the first
    /// active Unit (by code) of the Open Ledger that uses it, else on a built-in's popular symbol
    /// quoted in the base Unit or, with no Ledger open, the Locale's Currency. A Custom source no
    /// Unit uses has no symbol to test, so its Edit Dialog opens on Symbol.
    fn test_source(&mut self, id: PriceSourceId, router: &mut dyn PriceSourcesRouter) {
        let Some(tests) = self.tests.clone() else {
            return;
        };
        let catalogue = self.sources.catalogue();
        let Some(source) = catalogue.source(id) else {
            return;
        };
        if let Some(ledger) = &self.ledger {
            let ports = ledger.ports.borrow();
            let units = ports.units().units();
            let first = lib_units::units_by_code(&units)
                .into_iter()
                .find(|unit| unit.is_active && source.links(unit))
                .cloned();
            if let Some(unit) = first {
                let refusal = PriceSourceTest::in_background(&tests, &self.clock, &*ports, &unit);
                drop(ports);
                self.tested(
                    refusal,
                    source.name,
                    crate::entity::link_symbol(&unit),
                    router,
                );
                return;
            }
        }
        let SourceOrigin::BuiltIn(built_in) = source.origin else {
            if matches!(source.origin, SourceOrigin::Custom(_)) && router.open_symbol_test(id) {
                self.open_dialog = Some((PriceSourcesDialog::EditPriceSource(id), Origin::Page));
            }
            return;
        };
        let (quote, quote_code) = self.quote();
        let symbol = built_in.test_symbol(&quote_code);
        let refusal = PriceSourceTest::symbol_in_background(
            &tests,
            &self.clock,
            &catalogue,
            &source,
            symbol,
            (quote, &quote_code),
        );
        self.tested(refusal, source.name, symbol, router);
    }

    /// A background test sent, logged in ACTIVITY, or refused at once, said in its Toast.
    fn tested(
        &mut self,
        refusal: Option<Notice>,
        source: &str,
        symbol: &str,
        router: &mut dyn PriceSourcesRouter,
    ) {
        match refusal {
            Some(refusal) => router.notify(refusal),
            None => self.log(msg::prices_activity_testing(source, symbol)),
        }
    }

    /// What a test with no Unit of its own is quoted in: the Open Ledger's base Unit, or with none
    /// open the Locale's Currency, which no Unit holds.
    fn quote(&self) -> (Option<UnitId>, String) {
        match &self.ledger {
            Some(ledger) => {
                let ports = ledger.ports.borrow();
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

    /// Asks one Price Source for every active Unit of the Open Ledger it values, as one round,
    /// logging it in ACTIVITY with the Ledger's file; on a source no active Unit uses it sends
    /// nothing and says so.
    fn fetch_source(&mut self, id: PriceSourceId, router: &mut dyn PriceSourcesRouter) {
        let Some((ledger, fetching)) = self.ledger_and_fetching() else {
            return;
        };
        let outcome = {
            let ports = ledger.ports.borrow();
            FetchSource { id }.run(&*ports, &mut fetching.borrow_mut(), self.clock.now())
        };
        let catalogue = self.sources.catalogue();
        if matches!(outcome, Ok(sent) if sent > 0) {
            let name = catalogue
                .source(id)
                .map(|source| source.name.to_string())
                .unwrap_or_default();
            self.log(msg::prices_activity_fetching(&name, &ledger.file));
            // Docked, ACTIVITY says it in place of the Info Toast.
            if self.docked {
                return;
            }
        }
        tell_started(&catalogue, &[(id, outcome)], true, router);
    }

    /// The legend: move, then each key the selected source offers, `n` always.
    fn hints(&self, actions: Option<Vec<MenuAction>>) -> Vec<Hint> {
        let actions = actions.unwrap_or_default();
        let chord = |command| self.keymap.hint_chord(command);
        let moves = self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]);
        let mut hints = vec![Hint::new(moves, msg::prices_hint_price_source())];
        if actions.contains(&MenuAction::EditSource) {
            hints.push(Hint::new(chord(EDIT), lib_units::msg::units_hint_edit()));
        }
        if actions.contains(&MenuAction::DeleteSource) {
            hints.push(Hint::new(
                chord(DELETE),
                lib_units::msg::units_hint_delete(),
            ));
        }
        hints.push(Hint::new(chord(NEW), lib_units::msg::units_hint_new()));
        if actions.contains(&MenuAction::TestSource) {
            hints.push(Hint::new(chord(TEST), msg::prices_hint_test()));
        }
        if actions.contains(&MenuAction::FetchNow) {
            hints.push(Hint::new(chord(FETCH), lib_units::msg::units_hint_fetch()));
        }
        hints
    }
}

/// The page's Router for a Units hand-off, noting each Toast it passes on for ACTIVITY.
struct Logged<'r, 'a> {
    router: &'r mut (dyn PriceSourcesRouter + 'a),
    toasts: Vec<String>,
}

impl<'r, 'a> Logged<'r, 'a> {
    fn new(router: &'r mut (dyn PriceSourcesRouter + 'a)) -> Self {
        Self {
            router,
            toasts: Vec::new(),
        }
    }
}

impl Notify for Logged<'_, '_> {
    fn notify(&mut self, notice: Notice) {
        if let Notice::Toast(_, text) = &notice {
            self.toasts.push(text.clone());
        }
        self.router.notify(notice);
    }
}

#[cfg(test)]
mod tests;
