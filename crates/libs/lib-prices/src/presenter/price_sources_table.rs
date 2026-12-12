//! The Price Sources table beside the Units table (ADR-0077's amendment "what lib-units sees of
//! pricing"): its own selection and cursor, its row menu and detail pane, Fetch now and Test on a
//! source, the Add, Edit and Delete price source Dialogs and where their outcomes land. It also
//! runs the Unit-side pricing the Units page hands its Client through `UnitsRouter` (fetch a Unit,
//! fetch all, test a Unit's link, add the source a Unit names), so the fetching stays out of the
//! Units page. The Client holds which table has focus and offers a key to that table's Presenter.
//!
//! Its keys are the Units page's keymap, each event mapped onto this table
//! ([`PriceSourcesTableEvent::from_units`]), so one `[keybindings]` override moves both tables and
//! the palette lists one set of Units Commands.

use lib_core::{Clock, PriceSourceId, Timestamp, UnitId};
use lib_list_cursor::{Step, resolve, step_id};
use lib_locale::format::ago;
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::keymap::{DELETE, EDIT, KeyBindingConfig, Keymap, MOVE_DOWN, MOVE_UP, NEW};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::Hint;

use super::PriceSourcesOutcome;
use super::fetch_text::{failure_name, round_failed_toast};
use super::land;
use super::price_source_test::PriceSourceTest;
use super::source_pane::{PaneInput, pane_of};
use crate::fetching::{FetchFailure, PriceFetching, SharedFetching};
use crate::interactor::FetchSource;
use crate::protocols::{
    PriceSourcesDialog, PriceSourcesRouter, RefusedSourceFile, SharedPorts, SharedPriceSources,
    SourceCatalogue, SourceFileRefusal,
};
use crate::{Error, PriceSource, SourceOrigin, UnitRow, last_fetched, msg};
use lib_units::keymap::{FETCH_NOW, NEXT_TABLE, TEST_SOURCE, units_page_keymap};
use lib_units::presenter::DetailPane;
use lib_units::presenter::{ActivityLine, MenuAction, MenuEntry, UnitsPageEvent};

/// What a listed Price Source is, which decides the actions its row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// Renamed and retimed, never deleted.
    BuiltIn,
    Custom,
}

impl SourceKind {
    pub(super) fn of(source: &PriceSource<'_>) -> Self {
        match source.origin {
            SourceOrigin::BuiltIn(_) => Self::BuiltIn,
            SourceOrigin::Custom(_) => Self::Custom,
        }
    }
}

/// What the table is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSourcesTableEvent {
    /// `j`/`k`, `g g`, `G`, `Ctrl-d`/`Ctrl-u`: this table, stopping at its edges.
    Move(Step),
    /// `Tab`: the Units table, which is the Client's to focus, so the table declines it.
    NextTable,
    /// A click on a row.
    Select(PriceSourceId),
    /// A double-click on a row: selects it and opens its Edit Dialog.
    Activate(PriceSourceId),
    /// `n` and the **+** beside the table: the Add price source Dialog.
    New,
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
    /// Whether the detail pane is docked (X-Large), which sends outcomes to ACTIVITY.
    SetDocked(bool),
    /// The open Dialog closed, with what its confirm did or `None` when cancelled.
    DialogClosed(Option<PriceSourcesOutcome>),
    /// The Units page's `UnitsRouter::fetch_unit`: the Unit's price now, from its source.
    FetchUnit(UnitId),
    /// The Units page's `UnitsRouter::fetch_all`: every fetching source, one round each.
    FetchAll,
    /// The Units page's `UnitsRouter::test_link`: a test of the Unit's link, writing nothing.
    TestLink(UnitId),
    /// The Units page's `UnitsRouter::add_linked_source`: the Add Dialog for the source the Unit's
    /// link names, the Unit fetched once it is saved.
    AddLinkedSource(UnitId),
    /// The Units page's `UnitsRouter::open_source`: selects the source the Unit's link names.
    ShowSourceOf(UnitId),
    /// A key of the Units keymap with no meaning on this table: taken and doing nothing while it
    /// would act on this table's selection (`p`, `r`, `o`), declined while it names a Unit or acts
    /// whatever is selected, for the Client to offer the Units page.
    Unit(UnitsPageEvent),
}

impl PriceSourcesTableEvent {
    /// The Units keymap's `event` as this table takes it.
    pub fn from_units(event: UnitsPageEvent) -> Self {
        match event {
            UnitsPageEvent::Move(step) => Self::Move(step),
            UnitsPageEvent::NextTable => Self::NextTable,
            UnitsPageEvent::New => Self::New,
            UnitsPageEvent::Edit(None) => Self::Edit,
            UnitsPageEvent::Delete(None) => Self::Delete,
            UnitsPageEvent::Test => Self::Test,
            UnitsPageEvent::FetchNow(None) => Self::FetchNow,
            UnitsPageEvent::Open => Self::Open,
            UnitsPageEvent::CloseMenu => Self::CloseMenu,
            other => Self::Unit(other),
        }
    }
}

/// The table as drawn. Not `Eq`: its pane's VALUES carry no plain numbers, but the pane type is
/// shared with the Units table's, whose PRICE HISTORY does.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceSourcesTableViewModel {
    pub heading: String,
    pub columns: SourceColumns,
    pub sources: Vec<SourceLine>,
    /// One line per configuration file whose Price Sources weren't read, naming it and its fix,
    /// drawn under the table; its sources are missing until it is fixed.
    pub sources_refused: Vec<String>,
    /// The status-line legend, as `(chord, action)`.
    pub hints: Vec<Hint>,
    /// What the selected row offers, for the detail pane's buttons.
    pub selected_actions: Vec<MenuEntry>,
    pub menu: Option<SourceMenu>,
    pub docked: bool,
    /// This session's source outcomes, newest first, while docked.
    pub activity: Vec<ActivityLine>,
    /// The detail pane, while docked.
    pub pane: Option<DetailPane<PriceSourcesTableEvent>>,
    pub open_dialog: Option<PriceSourcesDialog>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceColumns {
    pub name: String,
    pub source: String,
    pub last_updated: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    pub id: PriceSourceId,
    pub kind: SourceKind,
    pub name: String,
    /// The address it fetches from.
    pub address: String,
    /// How long ago it last fetched, or `Not fetched yet`; while its last
    /// round failed, the round's reason (`Offline`).
    pub last_updated: String,
    /// Whether its last round failed, which draws LAST UPDATED in the warning colour.
    pub failed: bool,
    /// Whether it fetches but has not yet, which draws a muted ✗ before LAST UPDATED.
    pub not_fetched: bool,
    /// `set by /etc/personal-ledger/personal-ledger.conf` for an Override, a source a file above
    /// the user's sets, whose Edit and Delete are refused.
    pub overridden: Option<String>,
    /// The table's selected row, drawn so whether or not the table has focus.
    pub selected: bool,
}

/// The menu open on a source's row, its entries in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMenu {
    pub source: PriceSourceId,
    pub entries: Vec<MenuEntry>,
}

/// A source's actions in menu order, the destructive one last: Fetch price now first with `fetching`,
/// then Test, Edit, and Delete for a Custom source. A source with no request, a Custom one priced
/// by hand, never fetches, so it offers neither Test nor Fetch price now.
pub fn source_actions(source: &PriceSource<'_>, fetching: bool) -> Vec<MenuAction> {
    let requested = source.has_request();
    let mut actions = Vec::new();
    actions.extend((requested && fetching).then_some(MenuAction::FetchNow));
    actions.extend(requested.then_some(MenuAction::TestSource));
    actions.push(MenuAction::EditSource);
    actions
        .extend((SourceKind::of(source) == SourceKind::Custom).then_some(MenuAction::DeleteSource));
    actions
}

pub struct PriceSourcesTablePresenter {
    ports: SharedPorts,
    sources: SharedPriceSources,
    clock: Clock,
    keymap: Keymap<PriceSourcesTableEvent>,
    /// It may name a source that is gone, so it is read through [`Self::selection`].
    selected: Option<PriceSourceId>,
    menu: Option<PriceSourceId>,
    docked: bool,
    activity: Vec<ActivityLine>,
    open_dialog: Option<PriceSourcesDialog>,
    /// The Client's fetching state, without which nothing is fetched or tested.
    fetching: Option<SharedFetching>,
}

impl PriceSourcesTablePresenter {
    /// The table with the Units keymap built from `config`, as [`PagePresenter::rebind`] builds it
    /// later.
    pub fn new(
        ports: SharedPorts,
        sources: SharedPriceSources,
        clock: Clock,
        config: &KeyBindingConfig,
    ) -> Self {
        Self {
            ports,
            sources,
            clock,
            keymap: Self::keymap_of(config),
            selected: None,
            menu: None,
            docked: false,
            activity: Vec::new(),
            open_dialog: None,
            fetching: None,
        }
    }

    /// The table fetching prices through `fetching`, the Client's for its open Ledger; `None` for
    /// a Client with no price feed.
    #[must_use]
    pub fn with_fetching(mut self, fetching: Option<SharedFetching>) -> Self {
        self.fetching = fetching;
        self
    }

    fn keymap_of(config: &KeyBindingConfig) -> Keymap<PriceSourcesTableEvent> {
        units_page_keymap(config).map(PriceSourcesTableEvent::from_units)
    }
}

impl Presenter for PriceSourcesTablePresenter {
    type Event = PriceSourcesTableEvent;
    type ViewModel = PriceSourcesTableViewModel;
    type Router<'r> = dyn PriceSourcesRouter + 'r;

    fn handle(&mut self, event: PriceSourcesTableEvent, router: &mut Self::Router<'_>) {
        self.handle_event(event, router);
    }

    fn view_model(&self) -> PriceSourcesTableViewModel {
        self.view()
    }

    /// `SetDocked` only for a change, not `Tab`, which the Client takes to the other table, and a
    /// Units key only while it would act on this table's selection.
    fn takes(&self, event: &PriceSourcesTableEvent) -> bool {
        match event {
            PriceSourcesTableEvent::SetDocked(docked) => *docked != self.docked,
            PriceSourcesTableEvent::NextTable => false,
            PriceSourcesTableEvent::Unit(event) => matches!(
                event,
                UnitsPageEvent::Reactivate(None)
                    | UnitsPageEvent::SetPrice(None)
                    | UnitsPageEvent::OpenSource(None)
            ),
            _ => true,
        }
    }
}

impl PagePresenter for PriceSourcesTablePresenter {
    type Outcome = PriceSourcesOutcome;

    fn dialog_closed(outcome: Option<PriceSourcesOutcome>) -> Option<PriceSourcesTableEvent> {
        Some(PriceSourcesTableEvent::DialogClosed(outcome))
    }

    fn keymap(&self) -> &Keymap<PriceSourcesTableEvent> {
        &self.keymap
    }

    fn rebind(&mut self, keys: &KeyBindingConfig) {
        self.keymap = Self::keymap_of(keys);
    }
}

impl PriceSourcesTablePresenter {
    fn handle_event(&mut self, event: PriceSourcesTableEvent, router: &mut dyn PriceSourcesRouter) {
        // Any event but the menu's own closes it, as a key or click elsewhere does.
        let menu = self.menu.take();
        match event {
            PriceSourcesTableEvent::Move(step) => {
                let rows = self.rows();
                if let Some(id) = step_id(&rows, resolve(rows.iter().copied(), self.selected), step)
                {
                    self.selected = Some(id);
                }
            }
            PriceSourcesTableEvent::NextTable
            | PriceSourcesTableEvent::CloseMenu
            | PriceSourcesTableEvent::Unit(_) => {}
            PriceSourcesTableEvent::Select(id) => self.selected = Some(id),
            PriceSourcesTableEvent::Activate(id) => {
                self.selected = Some(id);
                self.run(MenuAction::EditSource, id, router);
            }
            PriceSourcesTableEvent::New => self.open(PriceSourcesDialog::AddPriceSource, router),
            PriceSourcesTableEvent::Edit | PriceSourcesTableEvent::Open => {
                self.run_on_selection(MenuAction::EditSource, router);
            }
            PriceSourcesTableEvent::Delete => {
                self.run_on_selection(MenuAction::DeleteSource, router);
            }
            PriceSourcesTableEvent::Test => self.run_on_selection(MenuAction::TestSource, router),
            PriceSourcesTableEvent::FetchNow => {
                self.run_on_selection(MenuAction::FetchNow, router);
            }
            PriceSourcesTableEvent::OpenMenu(id) => {
                if self.actions(id).is_some_and(|actions| !actions.is_empty()) {
                    self.selected = Some(id);
                    self.menu = Some(id);
                }
            }
            PriceSourcesTableEvent::Menu(action) => {
                if let Some(id) = menu {
                    self.run(action, id, router);
                }
            }
            PriceSourcesTableEvent::Action(action, id) => self.run(action, id, router),
            PriceSourcesTableEvent::SetDocked(docked) => {
                self.docked = docked;
                self.menu = menu;
            }
            PriceSourcesTableEvent::DialogClosed(outcome) => self.closed(outcome, router),
            PriceSourcesTableEvent::FetchUnit(id) => self.fetch_unit(id, router),
            PriceSourcesTableEvent::FetchAll => self.fetch_all(router),
            PriceSourcesTableEvent::TestLink(id) => {
                // A unit with no link needs no guard here: the test reads its source through
                // `linked_unit`, and a request-less source stops at `endpoint()`.
                let unit = self.ports.borrow().units().unit(id);
                if let Some(unit) = unit {
                    self.test_link(&unit, router);
                }
            }
            PriceSourcesTableEvent::AddLinkedSource(id) => {
                if self.not_on_device(id) {
                    self.open(PriceSourcesDialog::AddPriceSourceFor(id), router);
                }
            }
            PriceSourcesTableEvent::ShowSourceOf(id) => {
                let unit = self.ports.borrow().units().unit(id);
                if let Some(source) = unit
                    .and_then(|unit| unit.link)
                    .and_then(|link| self.sources.catalogue().linked(&link).map(|s| s.id))
                {
                    self.selected = Some(source);
                }
            }
        }
    }

    /// A Dialog's outcome: a saved key clears its source's key failures, the change goes to
    /// History and lands, and a Unit whose source was just added fetches at once.
    fn closed(
        &mut self,
        outcome: Option<PriceSourcesOutcome>,
        router: &mut dyn PriceSourcesRouter,
    ) {
        let dialog = self.open_dialog.take();
        let Some(outcome) = outcome else {
            return;
        };
        if let PriceSourcesOutcome::SourceSaved {
            key_stored: Some(source),
            ..
        } = &outcome
            && let Some(fetching) = &self.fetching
        {
            let catalogue = self.sources.catalogue();
            if let Some(source) = catalogue.source(*source) {
                fetching.borrow_mut().key_stored(&source);
            }
        }
        router.notify(Notice::Changed(outcome.changed(dialog)));
        let saved = matches!(outcome, PriceSourcesOutcome::SourceSaved { .. });
        land(
            &mut self.activity,
            self.docked,
            &self.clock,
            &outcome,
            router,
        );
        // The Unit now reads the source it names, so it fetches at once.
        if saved && let Some(PriceSourcesDialog::AddPriceSourceFor(id)) = dialog {
            self.fetch_unit(id, router);
        }
    }

    fn view(&self) -> PriceSourcesTableViewModel {
        let ports = self.ports.borrow();
        let units = ports.units().units();
        let catalogue = self.sources.catalogue();
        let sources = catalogue.sources();
        let selection = resolve(sources.iter().map(|source| source.id), self.selected);
        let now = self.clock.now();
        let fetching = self.fetching.as_ref().map(|fetching| fetching.borrow());
        let fetching = fetching.as_deref();
        let fetching_on = fetching.is_some();
        let facts = RowFacts {
            catalogue: &catalogue,
            units: Some(units.as_slice()),
            now,
            fetching,
        };
        let source_lines = sources
            .iter()
            .map(|source| source_line(&facts, source, selection == Some(source.id)))
            .collect();
        let selected = selection.and_then(|id| sources.iter().find(|source| source.id == id));
        let actions_of = |source: &PriceSource<'_>| source_actions(source, fetching_on);
        let entries = |source: &PriceSource<'_>| {
            actions_of(source)
                .iter()
                .map(|action| action.entry())
                .collect::<Vec<_>>()
        };
        PriceSourcesTableViewModel {
            heading: lib_units::msg::units_price_sources_heading(),
            columns: SourceColumns {
                name: lib_locale::msg::column_name(),
                source: lib_units::msg::units_column_source(),
                last_updated: lib_units::msg::units_column_last_updated(),
            },
            sources: source_lines,
            sources_refused: catalogue.refused().iter().map(refused_line).collect(),
            hints: self.hints(
                selected.is_some_and(|source| actions_of(source).contains(&MenuAction::FetchNow)),
            ),
            selected_actions: selected.map(entries).unwrap_or_default(),
            menu: self.menu.and_then(|id| {
                let source = sources.iter().find(|source| source.id == id)?;
                Some(SourceMenu {
                    source: id,
                    entries: entries(source),
                })
            }),
            docked: self.docked,
            activity: if self.docked {
                self.activity.clone()
            } else {
                Vec::new()
            },
            pane: self.docked.then(|| {
                pane_of(
                    &PaneInput {
                        catalogue: &catalogue,
                        units: &units,
                        activity: &self.activity,
                        now,
                        fetching,
                        ledger_open: true,
                    },
                    selected,
                    PriceSourcesTableEvent::Action,
                )
            }),
            open_dialog: self.open_dialog,
        }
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
        Some(source_actions(&source, self.fetching.is_some()))
    }

    fn run_on_selection(&mut self, action: MenuAction, router: &mut dyn PriceSourcesRouter) {
        if let Some(id) = self.selection() {
            self.run(action, id, router);
        }
    }

    /// Runs `action` on source `id` when it offers it, as its menu entry, key or button does.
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
            MenuAction::EditSource => self.open(PriceSourcesDialog::EditPriceSource(id), router),
            MenuAction::DeleteSource => {
                self.open(PriceSourcesDialog::DeletePriceSource(id), router)
            }
            MenuAction::Prices
            | MenuAction::EditUnit
            | MenuAction::SetPrice
            | MenuAction::ReactivateUnit
            | MenuAction::DeleteUnit => {}
        }
    }

    fn open(&mut self, dialog: PriceSourcesDialog, router: &mut dyn PriceSourcesRouter) {
        if router.open_dialog(dialog) {
            self.open_dialog = Some(dialog);
        }
    }

    fn not_on_device(&self, id: UnitId) -> bool {
        super::unit_hand_offs::not_on_device(&*self.ports.borrow(), &self.sources, id)
    }

    /// Tests source `id` on the first Unit (by code) it values, or with none opens its Edit
    /// Dialog, whose Test says why it can't.
    fn test_source(&mut self, id: PriceSourceId, router: &mut dyn PriceSourcesRouter) {
        if self.fetching.is_none() {
            return;
        }
        let first = super::first_linked(&*self.ports.borrow(), &self.sources.catalogue(), id);
        match first {
            Some(unit) => self.test_link(&unit, router),
            None => self.open(PriceSourcesDialog::EditPriceSource(id), router),
        }
    }

    /// Tests `unit`'s link on its source in the background, writing nothing: its response raises
    /// one Toast. A press while that source's test is out, or with no key where one is needed,
    /// answers at once instead.
    fn test_link(&mut self, unit: &UnitRow, router: &mut dyn PriceSourcesRouter) {
        let Some(fetching) = &self.fetching else {
            return;
        };
        let refusal =
            PriceSourceTest::in_background(fetching, &self.clock, &*self.ports.borrow(), unit);
        if let Some(refusal) = refusal {
            router.notify(refusal);
        }
    }

    fn fetch_unit(&mut self, id: UnitId, router: &mut dyn PriceSourcesRouter) {
        let Some(fetching) = &self.fetching else {
            return;
        };
        super::unit_hand_offs::fetch_unit(
            &*self.ports.borrow(),
            &self.sources.catalogue(),
            fetching,
            self.clock.now(),
            id,
            router,
        );
    }

    /// Asks one Price Source for every Unit it values, as one round.
    fn fetch_source(&mut self, id: PriceSourceId, router: &mut dyn PriceSourcesRouter) {
        let Some(fetching) = &self.fetching else {
            return;
        };
        let ports = self.ports.borrow();
        let outcome = FetchSource { id }.run(&*ports, &mut fetching.borrow_mut(), self.clock.now());
        tell_started(&self.sources.catalogue(), &[(id, outcome)], true, router);
    }

    fn fetch_all(&mut self, router: &mut dyn PriceSourcesRouter) {
        let Some(fetching) = &self.fetching else {
            return;
        };
        super::unit_hand_offs::fetch_all(
            &*self.ports.borrow(),
            &self.sources.catalogue(),
            fetching,
            self.clock.now(),
            router,
        );
    }

    /// The legend, with Fetch price while the selected source offers it (`fetch`).
    fn hints(&self, fetch: bool) -> Vec<Hint> {
        let chord = |command| self.keymap.hint_chord(command);
        let moves = self.keymap.hint_chords(&[MOVE_DOWN, MOVE_UP]);
        let mut hints = vec![
            Hint::new(moves, msg::prices_hint_price_source()),
            Hint::new(chord(EDIT), lib_units::msg::units_hint_edit()),
            Hint::new(chord(DELETE), lib_units::msg::units_hint_delete()),
            Hint::new(chord(NEW), lib_units::msg::units_hint_new()),
        ];
        if fetch {
            hints.push(Hint::new(
                chord(FETCH_NOW),
                lib_units::msg::units_hint_fetch(),
            ));
        }
        hints.push(Hint::new(chord(TEST_SOURCE), msg::prices_hint_test()));
        hints.push(Hint::new(chord(NEXT_TABLE), msg::prices_hint_units()));
        hints
    }
}

/// What a source's row reads beside the source: the device's catalogue, the Units it reads its
/// LAST UPDATED from (`None` with no Ledger open, so no fetch time is known), the time and the
/// fetching state, `None` with no fetching.
pub(super) struct RowFacts<'a> {
    pub catalogue: &'a SourceCatalogue,
    pub units: Option<&'a [UnitRow]>,
    pub now: Timestamp,
    pub fetching: Option<&'a PriceFetching>,
}

/// `source`'s row, `selected` or not: its name, address, LAST UPDATED from `facts`' Units and
/// fetching, and the file that sets it when one above the user's does. Shared by the table beside
/// Units and Settings › Price Sources.
pub(super) fn source_line(
    facts: &RowFacts<'_>,
    source: &PriceSource<'_>,
    selected: bool,
) -> SourceLine {
    let ledger_open = facts.units.is_some();
    let fetched = facts.units.and_then(|units| last_fetched(units, source));
    let fetches = source.has_request();
    let asked = facts
        .fetching
        .is_some_and(|fetching| fetching.source_asked_for(source.id));
    let round_failure = facts
        .fetching
        .and_then(|fetching| fetching.source_fetch(source))
        .and_then(|last| last.failure());
    SourceLine {
        id: source.id,
        kind: SourceKind::of(source),
        name: source.name.to_string(),
        address: source
            .endpoint()
            .map_or_else(msg::prices_source_by_hand, |endpoint| {
                endpoint.address.to_string()
            }),
        last_updated: match (ledger_open, fetched, round_failure) {
            _ if !fetches => lib_units::msg::units_none(),
            (false, _, _) => String::new(),
            _ if asked => lib_units::msg::units_fetching(),
            (true, _, Some(reason)) => failure_name(reason),
            (true, Some(at), None) => ago(facts.now.since(at)),
            (true, None, None) => lib_units::msg::units_not_fetched_yet(),
        },
        not_fetched: ledger_open
            && fetches
            && !asked
            && fetched.is_none()
            && round_failure.is_none(),
        failed: ledger_open && round_failure.is_some(),
        overridden: facts
            .catalogue
            .overridden_by(source.id)
            .map(|path| msg::prices_source_overridden(&path.display().to_string())),
        selected,
    }
}

/// Tells what asking each source came to: an Info Toast as its round starts, an Info Toast for a
/// source already out and a Warning Toast for a missing key; the rows read *Fetching…* until it
/// lands. A source no active Unit uses sends nothing; asked `alone` it says so.
pub(super) fn tell_started<N: Notify + ?Sized>(
    catalogue: &SourceCatalogue,
    outcomes: &[(PriceSourceId, Result<usize, Error>)],
    alone: bool,
    router: &mut N,
) {
    let name = |id| {
        catalogue
            .source(id)
            .map(|source| source.name.to_string())
            .unwrap_or_default()
    };
    for (id, outcome) in outcomes {
        match outcome {
            Ok(0) if alone => {
                router.notify(Notice::Status(msg::prices_status_fetch_no_units(&name(
                    *id,
                ))));
            }
            Ok(0) => {}
            Ok(_) => router.notify(Notice::Toast(
                ToastKind::Info,
                msg::prices_toast_fetching(&name(*id)),
            )),
            Err(Error::AlreadyFetching) => router.notify(Notice::Toast(
                ToastKind::Info,
                msg::prices_toast_already_fetching(&name(*id)),
            )),
            Err(Error::KeyMissing) => router.notify(Notice::Toast(
                ToastKind::Warning,
                round_failed_toast(FetchFailure::KeyMissing, &name(*id)),
            )),
            // Gone: the rules that offer the action leave only a race.
            Err(_) => {}
        }
    }
}

/// A configuration file whose Price Sources weren't read, as the table reports it: the file, why,
/// and for a loose one the commands that restrict it, as AI Assistants reports its files.
pub(super) fn refused_line(refused: &RefusedSourceFile) -> String {
    let path = refused.path.display().to_string();
    match refused.refusal {
        SourceFileRefusal::NotRestricted { .. } => {
            msg::prices_sources_refused_not_restricted(&path, &refused.fixes().join("; "))
        }
        SourceFileRefusal::Garbled { line } => {
            msg::prices_sources_refused_garbled(&path, &line.to_string())
        }
        SourceFileRefusal::Unreadable => msg::prices_sources_refused_unreadable(&path),
    }
}

#[cfg(test)]
mod tests {
    use lib_core::configuration::KeyBindingConfig;
    use lib_core::{Date, TimeOfDay, Timestamp};

    use super::super::test_support::{clock, sourced};
    use super::*;
    use crate::fake::{
        InMemoryPorts, InMemoryPriceSourcesFile, LedgerPricesFixture, RecordingRouter, RouterCall,
    };
    use crate::presenter::test_support::{locale, now, prices};
    use std::rc::Rc;

    use lib_units::UnitsPorts as _;
    use lib_units::presenter::{
        PaneButton, PaneGroup, SourceGroup, UnitLine, UnitsPagePresenter, UnitsPageViewModel,
        UnitsRow,
    };

    use crate::presenter::DevicePricing;
    use crate::{COINGECKO, FRANKFURTER, Precision, PriceLink, UnitKind, YAHOO_FINANCE};

    /// The Price Sources table beside the Units page, both on the same ports, with the Router a
    /// Client lends them: the Units page's hand-offs are answered on the table, as each Client
    /// answers them.
    struct Page {
        ports: Rc<std::cell::RefCell<InMemoryPorts>>,
        sources: Rc<InMemoryPriceSourcesFile>,
        presenter: PriceSourcesTablePresenter,
        units: UnitsPagePresenter,
        router: RecordingRouter,
        units_router: lib_units::fake::RecordingRouter,
    }

    impl Page {
        fn new() -> Self {
            Self::with(KeyBindingConfig::default())
        }

        fn with(config: KeyBindingConfig) -> Self {
            let (ports, shared, sources) = sourced();
            Self {
                ports,
                presenter: PriceSourcesTablePresenter::new(
                    shared.clone(),
                    sources.clone(),
                    clock(),
                    &config,
                ),
                units: UnitsPagePresenter::new(
                    shared,
                    Rc::new(DevicePricing::new(sources.clone())),
                    clock(),
                    &config,
                ),
                sources,
                router: RecordingRouter::default(),
                units_router: lib_units::fake::RecordingRouter::default(),
            }
        }

        fn send(&mut self, event: PriceSourcesTableEvent) -> Vec<RouterCall> {
            self.presenter.handle(event, &mut self.router);
            self.router.take()
        }

        /// `event` on the Units page, its hand-offs answered on this table as a Client answers
        /// them: what the page asked for besides, then what the table did with each.
        fn units(&mut self, event: UnitsPageEvent) -> Vec<RouterCall> {
            use lib_units::fake::RouterCall as UnitsCall;
            self.units.handle(event, &mut self.units_router);
            let mut calls = Vec::new();
            for call in self.units_router.take() {
                let handed = match call {
                    UnitsCall::FetchUnit(id) => PriceSourcesTableEvent::FetchUnit(id),
                    UnitsCall::FetchAll => PriceSourcesTableEvent::FetchAll,
                    UnitsCall::TestLink(id) => PriceSourcesTableEvent::TestLink(id),
                    UnitsCall::AddLinkedSource(id) => PriceSourcesTableEvent::AddLinkedSource(id),
                    UnitsCall::OpenSource(id) => PriceSourcesTableEvent::ShowSourceOf(id),
                    UnitsCall::AddSource => PriceSourcesTableEvent::New,
                    UnitsCall::Notice(notice) => {
                        calls.push(RouterCall::Notice(notice));
                        continue;
                    }
                    // The Units page's own Dialogs are `lib-units`' to test.
                    UnitsCall::OpenDialog(_) | UnitsCall::CloseDialog(_) => continue,
                };
                calls.extend(self.send(handed));
            }
            calls
        }

        fn view(&self) -> PriceSourcesTableViewModel {
            self.presenter.view_model()
        }

        fn units_view(&self) -> UnitsPageViewModel {
            self.units.view_model()
        }

        /// The selected source's name.
        fn selected(&self) -> String {
            self.view()
                .sources
                .iter()
                .find(|source| source.selected)
                .map(|source| source.name.clone())
                .unwrap_or_default()
        }
    }

    fn docked() -> Page {
        let mut page = Page::new();
        page.send(PriceSourcesTableEvent::SetDocked(true));
        page
    }

    fn pane(page: &Page) -> Vec<PaneGroup<PriceSourcesTableEvent>> {
        page.view().pane.expect("the table is docked").groups
    }

    fn slugs(groups: &[PaneGroup<PriceSourcesTableEvent>]) -> Vec<&'static str> {
        groups.iter().map(PaneGroup::slug).collect()
    }

    fn source_group(
        groups: &[PaneGroup<PriceSourcesTableEvent>],
    ) -> SourceGroup<PriceSourcesTableEvent> {
        groups
            .iter()
            .find_map(|group| match group {
                PaneGroup::Source(source) => Some(source.clone()),
                _ => None,
            })
            .expect("a PRICE SOURCE group")
    }

    fn facts(group: &SourceGroup<PriceSourcesTableEvent>) -> Vec<(&str, &str)> {
        group
            .facts
            .iter()
            .map(|fact| (fact.label.as_str(), fact.value.as_str()))
            .collect()
    }

    fn button_slugs(buttons: &[PaneButton<PriceSourcesTableEvent>]) -> Vec<&'static str> {
        buttons.iter().map(|button| button.slug).collect()
    }

    #[test]
    fn the_table_lists_every_price_source_with_the_first_row_selected() {
        let page = Page::new();
        let view = page.view();

        let sources: Vec<_> = view
            .sources
            .iter()
            .map(|source| {
                (
                    source.name.as_str(),
                    source.address.as_str(),
                    source.last_updated.as_str(),
                )
            })
            .collect();
        assert_eq!(
            sources,
            [
                (
                    "CoinGecko",
                    "https://api.coingecko.com/api/v3",
                    "5 minutes ago"
                ),
                (
                    "Frankfurter",
                    "https://api.frankfurter.dev",
                    "Not fetched yet"
                ),
                (
                    "Yahoo Finance",
                    "https://query1.finance.yahoo.com",
                    "Not fetched yet"
                ),
            ]
        );
        assert!(view.sources[1].not_fetched);
        assert!(view.sources[2].not_fetched);
        assert_eq!(view.heading, "Price sources");
        assert_eq!(page.selected(), "CoinGecko");
    }

    #[test]
    fn moving_stops_at_the_tables_edges() {
        let mut page = Page::new();

        page.send(PriceSourcesTableEvent::Move(Step::Prev));
        assert_eq!(
            page.selected(),
            "CoinGecko",
            "k on the first source stays there"
        );
        page.send(PriceSourcesTableEvent::Move(Step::Last));
        assert_eq!(page.selected(), "Yahoo Finance");
        page.send(PriceSourcesTableEvent::Move(Step::Next));
        assert_eq!(page.selected(), "Yahoo Finance");
        page.send(PriceSourcesTableEvent::Move(Step::First));
        assert_eq!(page.selected(), "CoinGecko");
    }

    #[test]
    fn its_keys_are_the_units_keymaps_and_a_units_key_is_declined_or_does_nothing_here() {
        let mut page = Page::new();
        let keymap = page.presenter.keymap().clone();
        assert_eq!(
            keymap.event("j"),
            Some(PriceSourcesTableEvent::Move(Step::Next))
        );
        assert_eq!(keymap.event("e"), Some(PriceSourcesTableEvent::Edit));
        assert_eq!(keymap.event("enter"), Some(PriceSourcesTableEvent::Open));
        let tab = keymap.event("tab").expect("tab is bound");
        assert_eq!(tab, PriceSourcesTableEvent::NextTable);
        assert!(
            !page.presenter.takes(&tab),
            "the Client crosses to the Units"
        );

        for chord in ["p", "r", "o"] {
            let event = keymap.event(chord).expect("bound");
            assert!(page.presenter.takes(&event), "{chord} is taken here");
            assert_eq!(page.send(event), [], "{chord} does nothing on a source");
        }
        let set_base = keymap.event("B").expect("bound");
        assert!(!page.presenter.takes(&set_base), "the Units page's");
        let named = keymap
            .palette_event(
                EDIT,
                &[lib_viper::keymap::ArgumentValue::Record(
                    UnitId::SEED_VAS.row_id(),
                )],
            )
            .expect("units edit");
        assert_eq!(
            named,
            PriceSourcesTableEvent::Unit(UnitsPageEvent::Edit(Some(UnitId::SEED_VAS)))
        );
        assert!(
            !page.presenter.takes(&named),
            "a named Unit is the Units page's"
        );
    }

    #[test]
    fn new_edit_enter_and_a_double_click_open_the_sources_dialogs_through_the_router() {
        let mut page = Page::new();
        let open = |dialog| vec![RouterCall::OpenDialog(dialog)];
        page.send(PriceSourcesTableEvent::Select(YAHOO_FINANCE));

        assert_eq!(
            page.send(PriceSourcesTableEvent::New),
            open(PriceSourcesDialog::AddPriceSource)
        );
        page.send(PriceSourcesTableEvent::DialogClosed(None));
        assert_eq!(
            page.send(PriceSourcesTableEvent::Edit),
            open(PriceSourcesDialog::EditPriceSource(YAHOO_FINANCE))
        );
        page.send(PriceSourcesTableEvent::DialogClosed(None));
        assert_eq!(
            page.send(PriceSourcesTableEvent::Open),
            open(PriceSourcesDialog::EditPriceSource(YAHOO_FINANCE))
        );
        page.send(PriceSourcesTableEvent::DialogClosed(None));
        assert_eq!(
            page.send(PriceSourcesTableEvent::Activate(COINGECKO)),
            open(PriceSourcesDialog::EditPriceSource(COINGECKO)),
            "a double-click selects and edits"
        );
        assert_eq!(page.selected(), "CoinGecko");
    }

    #[test]
    fn delete_on_a_custom_source_opens_its_dialog_by_key_and_by_menu() {
        let mut page = Page::new();
        let custom = crate::interactor::AddPriceSource {
            note: None,
            name: "Broker".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: crate::Updates::Daily,
        }
        .run(&*page.sources)
        .unwrap();
        let open = vec![RouterCall::OpenDialog(
            PriceSourcesDialog::DeletePriceSource(custom.id),
        )];

        page.send(PriceSourcesTableEvent::Select(custom.id));
        assert_eq!(page.send(PriceSourcesTableEvent::Delete), open);
        page.send(PriceSourcesTableEvent::OpenMenu(custom.id));
        assert_eq!(
            page.send(PriceSourcesTableEvent::Menu(MenuAction::DeleteSource)),
            open
        );
    }

    #[test]
    fn a_built_in_offers_no_delete() {
        let mut page = Page::new();
        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        assert_eq!(page.send(PriceSourcesTableEvent::Delete), vec![]);
        let actions: Vec<_> = page
            .view()
            .selected_actions
            .iter()
            .map(|entry| entry.action)
            .collect();
        assert_eq!(actions, [MenuAction::TestSource, MenuAction::EditSource]);
    }

    #[test]
    fn any_other_event_closes_the_menu() {
        let mut page = Page::new();
        page.send(PriceSourcesTableEvent::OpenMenu(COINGECKO));
        assert!(page.view().menu.is_some());

        page.send(PriceSourcesTableEvent::Move(Step::Next));
        assert_eq!(page.view().menu, None);
        assert_eq!(
            page.send(PriceSourcesTableEvent::Menu(MenuAction::EditSource)),
            vec![],
            "with no menu open an entry does nothing"
        );
    }

    #[test]
    fn a_source_outcome_toasts_below_x_large_and_goes_to_the_tables_own_activity_when_docked() {
        let mut page = Page::new();
        let deleted = || PriceSourcesOutcome::SourceDeleted {
            name: "Broker".into(),
            stranded: 1,
        };
        let changed = |label: &str| RouterCall::Notice(Notice::Changed(label.into()));

        page.send(PriceSourcesTableEvent::New);
        assert_eq!(
            page.send(PriceSourcesTableEvent::DialogClosed(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Broker".into(),
                    key_stored: None,
                }
            ))),
            [
                changed("Add price source Broker"),
                RouterCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Saved price source Broker".into()
                ))
            ]
        );

        page.send(PriceSourcesTableEvent::SetDocked(true));
        page.units
            .handle(UnitsPageEvent::SetDocked(true), &mut page.units_router);
        assert_eq!(
            page.send(PriceSourcesTableEvent::DialogClosed(Some(deleted()))),
            [changed("Delete price source Broker")]
        );
        let lines: Vec<_> = page
            .view()
            .activity
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(lines, ["Deleted price source Broker"]);
        assert_eq!(
            page.units_view().activity,
            [],
            "the Units table's is its own"
        );
        let PaneGroup::Activity(activity) = pane(&page).pop().expect("ACTIVITY last") else {
            panic!("ACTIVITY last")
        };
        assert_eq!(activity.lines.len(), 1);
    }

    #[test]
    fn the_legend_reads_the_tables_keys_and_the_keymaps_chords() {
        let page = Page::with(KeyBindingConfig::overriding("edit", "E"));

        let hints: Vec<_> = page
            .view()
            .hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect();
        let pairs: Vec<(String, String)> = [
            ("j/k", "price source"),
            ("E", "edit"),
            ("d", "delete"),
            ("n", "new"),
            ("t", "test"),
            ("tab", "units"),
        ]
        .iter()
        .map(|(chord, action)| (chord.to_string(), action.to_string()))
        .collect();
        assert_eq!(hints, pairs);
    }

    #[test]
    fn the_pane_is_built_only_while_docked() {
        let mut page = Page::new();
        assert_eq!(page.view().pane, None);
        page.send(PriceSourcesTableEvent::SetDocked(true));
        assert!(page.view().pane.is_some());
    }

    #[test]
    fn a_selected_built_in_shows_its_endpoint_and_the_units_it_values() {
        let mut page = docked();
        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        let groups = pane(&page);

        assert_eq!(slugs(&groups), ["source", "values", "activity"]);
        let source = source_group(&groups);
        assert_eq!(
            source.meta.as_deref(),
            Some("built-in · prices Crypto · key optional")
        );
        assert_eq!(source.attribution.as_deref(), Some("Powered by CoinGecko"));
        assert_eq!(
            facts(&source),
            [
                ("Source", "CoinGecko · built-in"),
                ("Address", "https://api.coingecko.com/api/v3"),
                (
                    "Request",
                    "/simple/price?ids={symbol_lower}&vs_currencies={quote_lower}"
                ),
                ("Price path", "/{symbol_lower}/{quote_lower}"),
                ("API key", "Not set"),
                ("Updates", "Every 15 min"),
                ("Last updated", "5 minutes ago"),
            ]
        );
        assert_eq!(
            source.note.as_deref(),
            Some("Built-in sources update with the app, so their address isn't edited here.")
        );
        let PaneGroup::Values(values) = &groups[1] else {
            panic!("VALUES second")
        };
        let row = &values.rows[0];
        assert_eq!(
            (
                row.code.as_str(),
                row.symbol.clone(),
                row.quoted_in.as_str(),
                row.price.as_str()
            ),
            (
                "BTC",
                Some(("symbol".to_string(), "bitcoin".to_string())),
                "quoted in AUD",
                "148,212.40 AUD"
            )
        );
        assert_eq!(row.detail, "symbol bitcoin · quoted in AUD");
    }

    #[test]
    fn coingeckos_pane_credits_it_and_yahoos_says_its_api_is_unofficial() {
        let mut page = docked();
        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        assert_eq!(
            source_group(&pane(&page)).attribution.as_deref(),
            Some("Powered by CoinGecko")
        );

        page.send(PriceSourcesTableEvent::Select(YAHOO_FINANCE));
        assert_eq!(
            source_group(&pane(&page)).attribution.as_deref(),
            Some("Yahoo Finance's API is unofficial and may stop working.")
        );

        page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
        assert_eq!(source_group(&pane(&page)).attribution, None);
    }

    #[test]
    fn a_source_no_unit_uses_says_so_and_has_not_fetched() {
        let mut page = docked();
        page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
        let groups = pane(&page);

        let last = source_group(&groups)
            .facts
            .last()
            .map(|fact| fact.value.clone());
        assert_eq!(last.as_deref(), Some("\u{2717} Not fetched yet"));
        let PaneGroup::Values(values) = &groups[1] else {
            panic!("VALUES second")
        };
        assert!(values.rows.is_empty());
        assert_eq!(values.empty.as_deref(), Some("No units use this source."));
    }

    #[test]
    fn source_actions_come_from_the_source_alone() {
        let page = docked();
        let house = page
            .sources
            .add_custom("House".into(), None, crate::Updates::Daily);
        let fetched = page.sources.add_custom(
            "Coins".into(),
            crate::Endpoint {
                address: "https://prices.example.com".into(),
                request: "/quote/{symbol}?in={quote}".into(),
                price_path: "/price".into(),
                auth: crate::PriceSourceAuth::None,
                headers: Vec::new().into(),
                batch: None,
                history: None,
            },
            crate::Updates::Daily,
        );
        let catalogue = page.sources.catalogue();
        let built_in = catalogue.source(FRANKFURTER).expect("a built-in");
        assert_eq!(
            source_actions(&built_in, true),
            [
                MenuAction::FetchNow,
                MenuAction::TestSource,
                MenuAction::EditSource
            ]
        );
        assert_eq!(
            source_actions(&built_in, false),
            [MenuAction::TestSource, MenuAction::EditSource]
        );
        let coins = catalogue.source(fetched.id).expect("Coins");
        assert_eq!(
            source_actions(&coins, true),
            [
                MenuAction::FetchNow,
                MenuAction::TestSource,
                MenuAction::EditSource,
                MenuAction::DeleteSource
            ]
        );
        let house = catalogue.source(house.id).expect("House");
        assert!(!house.has_request());
        assert_eq!(
            source_actions(&house, true),
            [MenuAction::EditSource, MenuAction::DeleteSource]
        );
    }

    #[test]
    fn a_request_less_rows_source_is_a_dash_and_its_values_list_its_units() {
        let mut page = docked();
        let house = page
            .sources
            .add_custom("House".into(), None, crate::Updates::Daily);
        page.ports.borrow_mut().units.units[1]
            .link
            .as_mut()
            .expect("the sample's btc has a link")
            .source = "House".into();
        page.send(PriceSourcesTableEvent::Select(house.id));

        let row = page
            .view()
            .sources
            .into_iter()
            .find(|source| source.id == house.id)
            .expect("a House row");
        assert_eq!(
            (row.address.as_str(), row.last_updated.as_str()),
            ("—", "—")
        );
        let groups = pane(&page);
        let PaneGroup::Values(values) = &groups[1] else {
            panic!("VALUES second")
        };
        let codes: Vec<_> = values.rows.iter().map(|row| row.code.as_str()).collect();
        assert_eq!(codes, ["BTC"]);
        assert_eq!(
            button_slugs(&source_group(&groups).buttons),
            ["edit-source", "delete-source"]
        );
    }

    fn labelled(group: &SourceGroup<PriceSourcesTableEvent>) -> Vec<(String, String)> {
        group
            .facts
            .iter()
            .map(|fact| (fact.label.clone(), fact.value.clone()))
            .collect()
    }

    fn custom_with_note(
        page: &Page,
        name: &str,
        endpoint: Option<crate::Endpoint>,
        note: Option<&str>,
    ) -> crate::CustomSource {
        crate::interactor::AddPriceSource {
            note: note.map(Into::into),
            name: name.into(),
            endpoint,
            updates: crate::Updates::Daily,
        }
        .run(&*page.sources)
        .unwrap()
    }

    #[test]
    fn a_request_less_custom_sources_pane_shows_updates_and_its_note() {
        let mut page = docked();
        let noted = custom_with_note(&page, "House", None, Some("valuation"));
        let bare = custom_with_note(&page, "Boat", None, None);

        page.send(PriceSourcesTableEvent::Select(noted.id));
        let facts = labelled(&source_group(&pane(&page)));
        assert_eq!(
            facts,
            [
                ("Updates".to_string(), "Daily".to_string()),
                ("Note".to_string(), "valuation".to_string())
            ]
        );

        page.send(PriceSourcesTableEvent::Select(bare.id));
        let facts = labelled(&source_group(&pane(&page)));
        assert_eq!(facts, [("Updates".to_string(), "Daily".to_string())]);
    }

    #[test]
    fn a_custom_source_with_a_request_shows_its_note_after_updates_and_a_built_in_none() {
        let mut page = docked();
        let mut endpoint = crate::built_in(COINGECKO).unwrap().endpoint.clone();
        endpoint.auth = crate::PriceSourceAuth::None;
        let custom = custom_with_note(&page, "broker", Some(endpoint), Some("see site"));
        page.send(PriceSourcesTableEvent::Select(custom.id));
        let facts = labelled(&source_group(&pane(&page)));
        let at = |label: &str| facts.iter().position(|(l, _)| l == label);
        assert_eq!(
            facts
                .iter()
                .find(|(l, _)| l == "Note")
                .map(|(_, v)| v.as_str()),
            Some("see site")
        );
        assert!(at("Updates") < at("Note"));

        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        let facts = labelled(&source_group(&pane(&page)));
        assert!(facts.iter().all(|(l, _)| l != "Note"));
    }

    #[test]
    fn a_custom_sources_pane_shows_its_key_parameter_but_never_the_key() {
        let mut page = docked();
        let mut endpoint = crate::built_in(COINGECKO).unwrap().endpoint.clone();
        endpoint.auth = crate::PriceSourceAuth::ApiKey {
            placement: crate::KeyPlacement::Param,
            name: "apikey".into(),
            optional: false,
        };
        let custom = crate::interactor::AddPriceSource {
            note: None,
            name: "broker".into(),
            endpoint: Some(endpoint),
            updates: crate::Updates::Daily,
        }
        .run(&*page.sources)
        .unwrap();
        page.send(PriceSourcesTableEvent::Select(custom.id));
        let source = source_group(&pane(&page));

        assert_eq!(
            source.meta.as_deref(),
            Some("custom · prices every kind · key needed")
        );
        let facts = facts(&source);
        assert!(facts.contains(&("Source", "broker · custom")));
        assert!(facts.contains(&("Authentication", "API key")));
        assert!(facts.contains(&("Key parameter", "apikey")));
        assert_eq!(source.note, None);
        assert_eq!(
            button_slugs(&source.buttons),
            ["test-source", "edit-source", "delete-source"]
        );
    }

    #[test]
    fn a_keyed_sources_api_key_fact_says_saved_or_not_set() {
        let mut page = docked();
        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        let api_key = |page: &Page| {
            source_group(&pane(page))
                .facts
                .iter()
                .find(|fact| fact.label == "API key")
                .map(|fact| fact.value.clone())
        };
        assert_eq!(api_key(&page).as_deref(), Some("Not set"));

        page.sources.put_key(COINGECKO, "CG-1");
        assert_eq!(api_key(&page).as_deref(), Some("Saved"));

        page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
        assert_eq!(
            api_key(&page),
            None,
            "a source that takes no key has no fact"
        );
    }

    #[test]
    fn values_shows_a_units_price_at_its_quote_units_precision() {
        let mut page = docked();
        page.ports.borrow_mut().units.units[0].precision = Precision::new(0).expect("in range");
        page.send(PriceSourcesTableEvent::Select(COINGECKO));
        let PaneGroup::Values(values) = &pane(&page)[1] else {
            panic!("VALUES second")
        };
        assert_eq!(values.rows[0].price, "148,212 AUD", "AUD's 0 places");
    }

    #[test]
    fn a_pane_action_runs_on_its_source_only_when_the_source_offers_it() {
        let mut page = Page::new();
        assert_eq!(
            page.send(PriceSourcesTableEvent::Action(
                MenuAction::EditSource,
                COINGECKO
            )),
            vec![RouterCall::OpenDialog(PriceSourcesDialog::EditPriceSource(
                COINGECKO
            ))]
        );
        page.send(PriceSourcesTableEvent::DialogClosed(None));
        assert_eq!(
            page.send(PriceSourcesTableEvent::Action(
                MenuAction::DeleteSource,
                COINGECKO
            )),
            vec![]
        );
    }

    #[test]
    fn a_removed_selection_falls_back_to_the_first_row() {
        let mut page = Page::new();
        let custom = crate::interactor::AddPriceSource {
            note: None,
            name: "Zeta".into(),
            endpoint: Some(crate::built_in(COINGECKO).unwrap().endpoint.clone()),
            updates: crate::Updates::Daily,
        }
        .run(&*page.sources)
        .unwrap();
        page.send(PriceSourcesTableEvent::Select(custom.id));
        assert_eq!(page.selected(), "Zeta");

        crate::interactor::DeletePriceSource(custom.id)
            .run(&*page.sources, page.ports.borrow().units())
            .unwrap();

        assert_eq!(page.selected(), "CoinGecko");
    }

    #[test]
    fn open_source_on_a_unit_selects_the_source_its_link_names() {
        let mut page = Page::new();
        page.units(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));
        page.send(PriceSourcesTableEvent::Move(Step::Last));

        page.units(UnitsPageEvent::OpenSource(None));

        assert_eq!(page.selected(), "CoinGecko");
    }

    /// The sample's BTC with its link naming `source`.
    fn btc_on(page: &Page, source: &str) {
        let mut ports = page.ports.borrow_mut();
        let btc = ports
            .units
            .units
            .iter_mut()
            .find(|unit| unit.id == UnitId::SEED_BTC)
            .expect("the sample has btc");
        crate::fake::link_mut(btc).source = source.into();
    }

    #[test]
    fn a_unit_with_no_sources_add_price_source_opens_the_tables_add_dialog_and_lands_in_its_activity()
     {
        let mut page = Page::new();
        page.send(PriceSourcesTableEvent::SetDocked(true));
        page.units
            .handle(UnitsPageEvent::SetDocked(true), &mut page.units_router);
        page.units(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_VAS)));

        assert_eq!(
            page.units(UnitsPageEvent::NewPriceSource),
            [RouterCall::OpenDialog(PriceSourcesDialog::AddPriceSource)]
        );
        assert_eq!(
            page.view().open_dialog,
            Some(PriceSourcesDialog::AddPriceSource)
        );
        page.send(PriceSourcesTableEvent::DialogClosed(Some(
            PriceSourcesOutcome::SourceSaved {
                name: "Broker".into(),
                key_stored: None,
            },
        )));

        let lines: Vec<_> = page
            .view()
            .activity
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(lines, ["Saved price source Broker"]);
        assert_eq!(page.units_view().activity, [], "not the Units table's");
    }

    #[test]
    fn add_price_source_on_a_unit_not_on_this_device_opens_the_add_dialog_for_its_name() {
        let mut page = Page::new();
        btc_on(&page, "Broker");
        page.units(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_BTC)));

        let open = vec![RouterCall::OpenDialog(
            PriceSourcesDialog::AddPriceSourceFor(UnitId::SEED_BTC),
        )];
        assert_eq!(page.units(UnitsPageEvent::SetPrice(None)), open);
        assert_eq!(
            page.view().open_dialog,
            Some(PriceSourcesDialog::AddPriceSourceFor(UnitId::SEED_BTC))
        );
        assert_eq!(page.send(PriceSourcesTableEvent::DialogClosed(None)), []);
        assert!(
            page.units_view()
                .units
                .iter()
                .any(|line| line.id == UnitId::SEED_BTC && line.not_on_device),
            "Cancel leaves Units as it was"
        );

        btc_on(&page, "coingecko");
        assert_eq!(
            page.send(PriceSourcesTableEvent::AddLinkedSource(UnitId::SEED_BTC)),
            [],
            "a Unit on a source this device has offers none"
        );
    }

    mod fetch_now {
        use super::*;

        const BODY: &str = r#"{"date":"2026-10-21","base":"EUR","quote":"AUD","rate":1.6512}"#;

        struct Fetching {
            page: Page,
            prices: LedgerPricesFixture,
            eur: UnitId,
        }

        /// The sample with EUR on Frankfurter, quoted in aud, on a page that fetches.
        fn fetching() -> Fetching {
            let prices = prices();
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
            prices.ports().borrow_mut().units.units.push(unit);
            let config = KeyBindingConfig::default();
            let fetching = Some(prices.fetching().clone());
            let presenter = PriceSourcesTablePresenter::new(
                prices.shared(),
                prices.shared_sources(),
                prices.clock(),
                &config,
            )
            .with_fetching(fetching.clone());
            let units =
                UnitsPagePresenter::new(prices.shared(), prices.pricing(), prices.clock(), &config);
            Fetching {
                page: Page {
                    ports: prices.ports().clone(),
                    sources: prices.sources().clone(),
                    presenter,
                    units,
                    router: RecordingRouter::default(),
                    units_router: lib_units::fake::RecordingRouter::default(),
                },
                prices,
                eur,
            }
        }

        /// Whether the focused table's legend offers `f`: the Units table's, or the Price
        /// Sources table's `on_sources`.
        fn offers_fetch(page: &Page, on_sources: bool) -> bool {
            let hints = if on_sources {
                page.view().hints
            } else {
                page.units_view().hints
            };
            hints
                .iter()
                .any(|hint| hint.chord == "f" && hint.action == "fetch price")
        }

        /// Both tables docked, as the Client docks them together at X-Large.
        fn dock(page: &mut Page) {
            page.send(PriceSourcesTableEvent::SetDocked(true));
            page.units(UnitsPageEvent::SetDocked(true));
        }

        #[test]
        fn f_on_a_frankfurter_unit_asks_frankfurter_v2_and_its_answer_writes_the_price() {
            let mut on = fetching();
            on.page
                .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert!(offers_fetch(&on.page, false));

            assert_eq!(on.page.units(UnitsPageEvent::FetchNow(None)), vec![]);
            assert_eq!(
                on.prices.transport().urls(),
                ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
            );

            let notices = on.prices.land(on.prices.transport().answer_last(200, BODY));

            assert_eq!(
                notices,
                [Notice::Toast(
                    ToastKind::Success,
                    "Fetched EUR at 1.65 AUD".into()
                )]
            );
            let line = on
                .page
                .units_view()
                .units
                .into_iter()
                .find(|unit| unit.code == "EUR")
                .expect("EUR is listed");
            assert_eq!(line.last_price, "1.65 AUD");
            assert_eq!(on.prices.fetching().borrow().in_flight(), 0);
        }

        #[test]
        fn a_unit_not_on_this_device_is_never_fetched_until_its_source_is_added_then_fetches() {
            let mut on = fetching();
            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .link
                .as_mut()
                .expect("the unit has a link")
                .source = "Rates".into();
            on.page
                .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            assert!(!offers_fetch(&on.page, false));
            assert_eq!(on.page.units(UnitsPageEvent::FetchNow(None)), vec![]);
            on.prices.prices().check();
            assert!(
                !on.prices
                    .transport()
                    .urls()
                    .iter()
                    .any(|url| url.contains("frankfurter") && url.contains("EUR")),
                "nothing asks for it"
            );

            on.page.units(UnitsPageEvent::AddLinkedSource(on.eur));
            crate::interactor::AddPriceSource {
                note: None,
                name: "Rates".into(),
                endpoint: Some(crate::Endpoint {
                    address: "https://rates.example".into(),
                    request: "/{symbol}".into(),
                    price_path: "/rate".into(),
                    auth: crate::PriceSourceAuth::None,
                    headers: Vec::new().into(),
                    batch: None,
                    history: None,
                }),
                updates: crate::Updates::Hourly,
            }
            .run(&*on.page.sources)
            .unwrap();
            on.page.send(PriceSourcesTableEvent::DialogClosed(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Rates".into(),
                    key_stored: None,
                },
            )));

            assert!(
                on.prices
                    .transport()
                    .urls()
                    .contains(&"https://rates.example/EUR".to_string()),
                "the Unit reads its source and fetches: {:?}",
                on.prices.transport().urls()
            );
            let line = on
                .page
                .units_view()
                .units
                .into_iter()
                .find(|line| line.code == "EUR");
            assert_eq!(line.map(|line| line.price_source), Some("Rates".into()));
        }

        /// Adds an active `code` on `link`, quoted in `quote`, presses `f` on it, answers the one request sent with
        /// `body` and returns that request and the Unit's last price as listed.
        fn fetch_answered(
            on: &mut Fetching,
            code: &str,
            kind: UnitKind,
            quote: UnitId,
            link: PriceLink,
            body: &str,
        ) -> (crate::PriceRequest, String) {
            let unit = UnitRow::new(
                code.into(),
                code.into(),
                kind,
                Precision::of_kind(kind),
                quote,
                Some(link),
            );
            let id = unit.id;
            on.page.ports.borrow_mut().units.units.push(unit);
            on.page.units(UnitsPageEvent::Select(UnitsRow::Unit(id)));
            assert!(offers_fetch(&on.page, false), "{code}");
            on.page.units(UnitsPageEvent::FetchNow(None));
            let requests = on.prices.transport().requests();
            let [(_, request)] = requests.as_slice() else {
                panic!("one request for {code}, not {requests:?}");
            };
            on.prices.land(on.prices.transport().answer_last(200, body));
            let line = on
                .page
                .units_view()
                .units
                .into_iter()
                .find(|line| line.code == code)
                .expect("listed");
            (request.clone(), line.last_price)
        }

        #[test]
        fn f_on_a_coingecko_unit_asks_keyless_in_lower_case_and_its_answer_writes_the_price() {
            let mut on = fetching();
            let (request, price) = fetch_answered(
                &mut on,
                "ETH",
                UnitKind::Crypto,
                UnitId::SEED_AUD,
                PriceLink {
                    source: "coingecko".into(),
                    symbol: "bitcoin".into(),
                },
                include_str!("../../fixtures/prices/coingecko_simple_price.json"),
            );

            assert_eq!(
                request.url,
                "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=aud"
            );
            assert_eq!(request.headers, [], "keyless, with no key stored");
            assert_eq!(price, "92,568.00 AUD");
        }

        #[test]
        fn f_on_a_yahoo_unit_sends_its_user_agent_and_its_answer_writes_the_price() {
            let mut on = fetching();
            let (request, price) = fetch_answered(
                &mut on,
                "BHP",
                UnitKind::Equity,
                UnitId::SEED_AUD,
                PriceLink {
                    source: "yahoo-finance".into(),
                    symbol: "BHP.AX".into(),
                },
                include_str!("../../fixtures/prices/yahoo_chart.json"),
            );

            assert_eq!(
                request.headers,
                [(
                    "User-Agent".to_string(),
                    format!("Personal-Ledger/{}", env!("CARGO_PKG_VERSION"))
                )]
            );
            assert_eq!(price, "52.52 AUD");
        }

        #[test]
        fn f_on_a_custom_sources_unit_sends_its_headers_as_entered_and_writes_the_price() {
            let mut on = fetching();
            let source = crate::interactor::AddPriceSource {
                note: None,
                name: "Broker".into(),
                endpoint: Some(crate::Endpoint {
                    address: "https://broker.example".to_string().into(),
                    request: "/quote/{symbol_lower}?in={quote}".to_string().into(),
                    price_path: "/quote/last".to_string().into(),
                    auth: crate::PriceSourceAuth::None,
                    headers: vec![crate::RequestHeader {
                        name: "X-Client".to_string().into(),
                        value: "ledger; v1".to_string().into(),
                    }]
                    .into(),
                    batch: None,
                    history: None,
                }),
                updates: crate::Updates::Hourly,
            }
            .run(&*on.page.sources)
            .unwrap();

            let (request, price) = fetch_answered(
                &mut on,
                "ABC",
                UnitKind::Equity,
                UnitId::SEED_AUD,
                PriceLink {
                    source: source.name.clone(),
                    symbol: "ABC".into(),
                },
                r#"{"quote":{"last":"12.5"}}"#,
            );

            assert_eq!(request.url, "https://broker.example/quote/abc?in=AUD");
            assert_eq!(
                request.headers,
                [("X-Client".to_string(), "ledger; v1".to_string())]
            );
            assert_eq!(price, "12.50 AUD");
        }

        fn notices(calls: Vec<RouterCall>) -> Vec<Notice> {
            calls
                .into_iter()
                .filter_map(|call| match call {
                    RouterCall::Notice(notice) => Some(notice),
                    _ => None,
                })
                .collect()
        }

        fn info(text: &str) -> Notice {
            Notice::Toast(ToastKind::Info, text.into())
        }

        #[test]
        fn f_on_a_source_row_fetches_its_units_and_tells_it_started_on_a_toast_alone() {
            let mut on = fetching();
            on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
            assert!(offers_fetch(&on.page, true));

            let told = notices(on.page.send(PriceSourcesTableEvent::FetchNow));

            assert_eq!(told, [info("Fetching prices from Frankfurter\u{2026}")]);
            assert_eq!(
                on.prices.transport().urls(),
                ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
            );
            assert_eq!(
                eur_line(&on.page).last_age.as_deref(),
                Some("Fetching\u{2026}")
            );
            assert_eq!(frankfurter_line(&on.page).last_updated, "Fetching\u{2026}");
        }

        #[test]
        fn a_second_press_while_the_round_is_out_gives_an_info_toast_and_sends_nothing() {
            let mut on = fetching();
            on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
            on.page.send(PriceSourcesTableEvent::FetchNow);

            let told = notices(on.page.send(PriceSourcesTableEvent::FetchNow));

            assert_eq!(told, [info("Already fetching prices from Frankfurter")]);
            assert_eq!(on.prices.transport().requests().len(), 1);
        }

        #[test]
        fn the_round_landing_writes_one_toast_and_clears_the_rows() {
            let mut on = fetching();
            let usd = UnitRow::new(
                "USD".into(),
                "US dollar".into(),
                UnitKind::Currency,
                Precision::of_kind(UnitKind::Currency),
                UnitId::SEED_AUD,
                Some(PriceLink {
                    source: "frankfurter".into(),
                    symbol: "USD".into(),
                }),
            );
            on.page.ports.borrow_mut().units.units.push(usd);
            on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
            on.page.send(PriceSourcesTableEvent::FetchNow);
            let mut notices = on.prices.land(on.prices.transport().answer_last(200, BODY));
            assert_eq!(notices, [], "the round is held until its last response");
            let first = on.prices.transport().requests()[0].0;
            notices.extend(on.prices.land(on.prices.transport().answer(
                first,
                crate::TransportOutcome::Answered {
                    status: 200,
                    body: BODY.into(),
                    retry_after: None,
                },
            )));

            assert_eq!(
                notices,
                [Notice::Toast(
                    ToastKind::Success,
                    "Fetched 2 prices from Frankfurter".into()
                )]
            );
            assert_ne!(
                eur_line(&on.page).last_age.as_deref(),
                Some("Fetching\u{2026}")
            );
            assert_ne!(frankfurter_line(&on.page).last_updated, "Fetching\u{2026}");
        }

        #[test]
        fn fetch_all_starts_a_round_on_every_fetching_source_with_a_toast_each() {
            let mut on = fetching();

            let told = notices(on.page.units(UnitsPageEvent::FetchAll));

            let sources = on.page.view().sources;
            assert!(sources.iter().any(|source| source.id == COINGECKO));
            assert_eq!(
                told,
                [
                    info("Fetching prices from CoinGecko\u{2026}"),
                    info("Fetching prices from Frankfurter\u{2026}"),
                ]
            );
            let after = on.prices.land(on.prices.transport().answer_last(200, BODY));
            assert!(
                !after
                    .iter()
                    .any(|notice| matches!(notice, Notice::Status(_))),
                "a landing round leaves the status line to the Shell: {after:?}"
            );
        }

        #[test]
        fn fetch_all_while_every_round_is_out_only_gives_info_toasts() {
            let mut on = fetching();
            on.page.units(UnitsPageEvent::FetchAll);
            let sent = on.prices.transport().requests().len();

            let told = notices(on.page.units(UnitsPageEvent::FetchAll));

            assert!(
                told.iter()
                    .all(|notice| matches!(notice, Notice::Toast(ToastKind::Info, _))),
                "{told:?}"
            );
            assert_eq!(on.prices.transport().requests().len(), sent);
        }

        #[test]
        fn fetch_price_now_is_in_a_fetching_sources_menu() {
            let mut on = fetching();
            let entries = |on: &mut Fetching, id| {
                on.page.send(PriceSourcesTableEvent::OpenMenu(id));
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

            assert!(entries(&mut on, FRANKFURTER).contains(&"Fetch price now".into()));
        }

        fn eur_line(page: &Page) -> UnitLine {
            page.units_view()
                .units
                .into_iter()
                .find(|unit| unit.code == "EUR")
                .expect("EUR is listed")
        }

        fn frankfurter_line(page: &Page) -> SourceLine {
            page.view()
                .sources
                .into_iter()
                .find(|source| source.id == FRANKFURTER)
                .expect("Frankfurter is listed")
        }

        fn last_fetch<E>(group: &SourceGroup<E>) -> Option<String> {
            group
                .facts
                .iter()
                .find(|fact| fact.label == "Last fetch")
                .map(|fact| fact.value.clone())
        }

        /// The Units table's pane's PRICE SOURCE, for its selected Unit.
        fn unit_source(page: &Page) -> SourceGroup {
            page.units_view()
                .pane
                .expect("docked")
                .groups
                .into_iter()
                .find_map(|group| match group {
                    PaneGroup::Source(source) => Some(source),
                    _ => None,
                })
                .expect("a PRICE SOURCE group")
        }

        /// Fetches EUR now and answers it with `status` and `body`, through the Client's door.
        fn fetch_eur(on: &mut Fetching, status: u16, body: &str) -> Vec<Notice> {
            on.page
                .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            on.page.units(UnitsPageEvent::FetchNow(None));
            on.prices
                .land(on.prices.transport().answer_last(status, body))
        }

        #[test]
        fn f_held_by_a_retry_after_raises_one_waiting_toast_and_the_pump_adds_nothing() {
            let mut on = fetching();
            on.page
                .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));
            on.page.units(UnitsPageEvent::FetchNow(None));
            on.prices
                .land(on.prices.transport().answer_last_with(429, "", Some("40")));

            let told = notices(on.page.units(UnitsPageEvent::FetchNow(None)));
            let pumped = on.prices.pump();

            assert_eq!(told, [info("Waiting for Frankfurter, 40 s\u{2026}")]);
            assert_eq!(pumped, [], "the page already said so");
        }

        #[test]
        fn price_history_shows_a_fetch_nows_backfill_in_place_then_its_failure() {
            let mut on = fetching();
            let today = now().date_utc();
            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .created_on = Some(today.add_days(-3 * 7));
            let backfill = |page: &Page| page.units_view().history.expect("eur's history").backfill;

            let notices = fetch_eur(&mut on, 200, BODY);
            assert_eq!(
                backfill(&on.page).as_deref(),
                Some("Fetching history\u{2026}")
            );
            assert!(
                notices.iter().all(
                    |notice| !matches!(notice, Notice::Toast(_, text) if text.contains("history"))
                ),
                "a backfill never toasts"
            );

            let notices = on.prices.land(on.prices.transport().answer_last(503, ""));

            assert_eq!(
                backfill(&on.page).as_deref(),
                Some("History failed \u{b7} Source error \u{b7} tries again in 10 minutes")
            );
            assert_eq!(notices, [], "no Toast, and no status");
            assert_eq!(
                eur_line(&on.page).fetch_failed_tag,
                None,
                "a history failure never flags the fetch"
            );
        }

        #[test]
        fn a_unit_failure_flags_the_row_the_history_and_the_panes_last_fetch() {
            let mut on = fetching();
            dock(&mut on.page);
            let before = eur_line(&on.page);
            assert_eq!(before.fetch_failed_tag, None);
            assert_eq!(last_fetch(&unit_source(&on.page)), None, "not tried yet");

            fetch_eur(&mut on, 404, r#"{"message":"not found"}"#);

            let line = eur_line(&on.page);
            assert_eq!(line.fetch_failed_tag.as_deref(), Some("fetch failed"));
            assert_eq!(line.flags, "fetch failed");
            assert_eq!(line.kind_meta, "Currency · fetch failed");
            assert_eq!(
                last_fetch(&unit_source(&on.page)).as_deref(),
                Some(
                    "Failed just now · Not found: Frankfurter has no EUR in AUD · tries again in 24 hours"
                )
            );
            assert_eq!(
                on.page
                    .units_view()
                    .history
                    .expect("eur's history")
                    .warning
                    .as_deref(),
                Some("⚠ fetch failed")
            );
            let source = frankfurter_line(&on.page);
            assert!(!source.failed, "a Unit failure stays on its Unit's row");
        }

        #[test]
        fn a_round_failure_shows_its_reason_in_last_updated_until_the_next_success() {
            let mut on = fetching();
            dock(&mut on.page);

            fetch_eur(&mut on, 503, "");

            let source = frankfurter_line(&on.page);
            assert_eq!(source.last_updated, "Source error");
            assert!(source.failed);
            assert!(!source.not_fetched);
            on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
            assert_eq!(
                last_fetch(&source_group(&pane(&on.page))).as_deref(),
                Some(
                    "Failed just now · Source error: Frankfurter answered with an error · tries again in 24 hours"
                )
            );

            fetch_eur(&mut on, 200, BODY);

            let source = frankfurter_line(&on.page);
            assert_eq!(source.last_updated, "just now");
            assert!(!source.failed);
            assert_eq!(eur_line(&on.page).fetch_failed_tag, None);
            on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));
            assert_eq!(
                last_fetch(&source_group(&pane(&on.page))).as_deref(),
                Some("Fetched just now")
            );
        }

        #[test]
        fn f_on_a_source_needing_a_key_sends_nothing_and_warns_key_missing() {
            let mut on = fetching();
            let id = PriceSourceId::new();
            on.page
                .sources
                .push(crate::PriceSourceRecord::Custom(crate::CustomSource {
                    note: None,
                    id,
                    name: "Rates".into(),
                    endpoint: Some(crate::Endpoint {
                        address: "https://rates.example".into(),
                        request: "/{symbol}".into(),
                        price_path: "/rate".into(),
                        auth: crate::PriceSourceAuth::ApiKey {
                            placement: crate::KeyPlacement::Header,
                            name: "x-key".into(),
                            optional: false,
                        },
                        headers: Vec::new().into(),
                        batch: None,
                        history: None,
                    }),
                    updates: crate::Updates::Hourly,
                }));
            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .link
                .as_mut()
                .expect("the unit has a link")
                .source = "Rates".into();
            on.page
                .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));

            let calls = on.page.units(UnitsPageEvent::FetchNow(None));

            assert!(on.prices.transport().requests().is_empty());
            assert_eq!(
                calls,
                [RouterCall::Notice(Notice::Toast(
                    ToastKind::Warning,
                    "Couldn't fetch from Rates: no API key on this device".into()
                ))]
            );
            assert_eq!(
                eur_line(&on.page).fetch_failed_tag.as_deref(),
                Some("fetch failed")
            );
        }

        #[test]
        fn a_key_saved_for_a_source_clears_its_units_key_missing_failure() {
            let mut on = fetching();
            let id = PriceSourceId::new();
            on.page
                .sources
                .push(crate::PriceSourceRecord::Custom(crate::CustomSource {
                    note: None,
                    id,
                    name: "Rates".into(),
                    endpoint: Some(crate::Endpoint {
                        address: "https://rates.example".into(),
                        request: "/{symbol}".into(),
                        price_path: "/rate".into(),
                        auth: crate::PriceSourceAuth::ApiKey {
                            placement: crate::KeyPlacement::Header,
                            name: "x-key".into(),
                            optional: false,
                        },
                        headers: Vec::new().into(),
                        batch: None,
                        history: None,
                    }),
                    updates: crate::Updates::Hourly,
                }));
            on.page
                .ports
                .borrow_mut()
                .units
                .units
                .iter_mut()
                .find(|unit| unit.id == on.eur)
                .expect("eur")
                .link
                .as_mut()
                .expect("the unit has a link")
                .source = "Rates".into();
            on.page.units(UnitsPageEvent::FetchNow(Some(on.eur)));
            assert_eq!(
                eur_line(&on.page).fetch_failed_tag.as_deref(),
                Some("fetch failed")
            );

            on.page.send(PriceSourcesTableEvent::Select(id));
            on.page.send(PriceSourcesTableEvent::Edit);
            on.page.sources.put_key(id, "K-1");
            on.page.send(PriceSourcesTableEvent::DialogClosed(Some(
                PriceSourcesOutcome::SourceSaved {
                    name: "Rates".into(),
                    key_stored: Some(id),
                },
            )));

            assert_eq!(
                eur_line(&on.page).fetch_failed_tag,
                None,
                "the next check tries it again"
            );
        }

        /// `t` on a row: a test in the background, answered with one Toast and writing nothing.
        mod testing {
            use super::*;
            use crate::price_source;

            /// Hands the newest request's answer to the fetched-prices Presenter, returning what
            /// it raised.
            fn answer(on: &mut Fetching, status: u16, body: &str) -> Vec<Notice> {
                on.prices
                    .land(on.prices.transport().answer_last(status, body))
            }

            /// Whether the test left any trace: a price on EUR, or a fetch held for it or
            /// Frankfurter.
            fn wrote_nothing(on: &Fetching) -> bool {
                let ports = on.page.ports.borrow();
                let eur = ports.units.units.iter().find(|unit| unit.id == on.eur);
                let records = on.page.sources.records();
                let source = price_source(&records, FRANKFURTER).expect("a built-in");
                let fetching = on.prices.fetching().borrow();
                eur.is_some_and(|eur| eur.prices.is_empty())
                    && fetching.source_fetch(&source).is_none()
                    && eur.is_some_and(|eur| fetching.unit_fetch(eur, &source).is_none())
                    && on.page.sources.exposed().is_empty()
            }

            #[test]
            fn t_on_a_price_source_tests_its_first_unit_and_a_price_raises_one_info_toast() {
                let mut on = fetching();
                on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));

                assert_eq!(on.page.send(PriceSourcesTableEvent::Test), vec![]);
                assert_eq!(
                    on.prices.transport().urls(),
                    ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
                );
                assert!(
                    on.page
                        .units_view()
                        .units
                        .iter()
                        .all(|unit| unit.last_age != Some("Fetching\u{2026}".into())),
                    "a test is no fetch"
                );

                assert_eq!(
                    answer(&mut on, 200, BODY),
                    [Notice::Toast(
                        ToastKind::Info,
                        "Frankfurter works: EUR · 1.65 AUD · 0 ms".into()
                    )]
                );
                assert!(wrote_nothing(&on));
            }

            #[test]
            fn t_on_a_unit_tests_its_link_through_the_table_and_writes_nothing() {
                let mut on = fetching();
                on.page
                    .units(UnitsPageEvent::Select(UnitsRow::Unit(on.eur)));

                assert_eq!(on.page.units(UnitsPageEvent::Test), vec![]);
                assert_eq!(
                    on.prices.transport().urls(),
                    ["https://api.frankfurter.dev/v2/rate/EUR/AUD"]
                );
                assert_eq!(
                    answer(&mut on, 200, BODY),
                    [Notice::Toast(
                        ToastKind::Info,
                        "Frankfurter works: EUR · 1.65 AUD · 0 ms".into()
                    )]
                );
                assert!(wrote_nothing(&on));
            }

            #[test]
            fn t_on_a_source_valuing_no_unit_opens_its_edit_dialog_and_on_a_unit_with_no_source_nothing()
             {
                let mut on = fetching();
                let eur = on.eur;
                on.page
                    .ports
                    .borrow_mut()
                    .units
                    .units
                    .retain(|unit| unit.id != eur);
                on.page.send(PriceSourcesTableEvent::Select(FRANKFURTER));

                assert_eq!(
                    on.page.send(PriceSourcesTableEvent::Test),
                    [RouterCall::OpenDialog(PriceSourcesDialog::EditPriceSource(
                        FRANKFURTER
                    ))]
                );
                on.page.send(PriceSourcesTableEvent::DialogClosed(None));
                on.page
                    .units(UnitsPageEvent::Select(UnitsRow::Unit(UnitId::SEED_AUD)));
                assert_eq!(on.page.units(UnitsPageEvent::Test), vec![]);
                assert!(on.prices.transport().requests().is_empty());
            }
        }
    }

    fn eur_fetched_five_minutes_before_now() -> UnitRow {
        let at = Timestamp::at(Date::ymd(2026, 10, 21), TimeOfDay::hms(9, 25, 0));
        let mut eur = UnitRow::new(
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
        eur.record_price("1.65".parse().expect("a decimal"), at.date_utc(), at);
        eur
    }

    #[test]
    fn with_no_ledger_a_built_in_sources_last_updated_is_blank_and_unflagged() {
        locale();
        let (_, _, sources): (_, _, Rc<InMemoryPriceSourcesFile>) = sourced();
        let catalogue = sources.catalogue();
        let facts = RowFacts {
            catalogue: &catalogue,
            units: None,
            now: now(),
            fetching: None,
        };
        let frankfurter = catalogue.source(FRANKFURTER).expect("a built-in source");

        let line = source_line(&facts, &frankfurter, false);

        assert_eq!(line.last_updated, "");
        assert!(!line.not_fetched);
        assert!(!line.failed);
    }

    #[test]
    fn with_units_fetched_and_no_fetching_last_updated_still_shows_the_time() {
        locale();
        let (_, _, sources): (_, _, Rc<InMemoryPriceSourcesFile>) = sourced();
        let catalogue = sources.catalogue();
        let units = [eur_fetched_five_minutes_before_now()];
        let facts = RowFacts {
            catalogue: &catalogue,
            units: Some(units.as_slice()),
            now: now(),
            fetching: None,
        };
        let frankfurter = catalogue.source(FRANKFURTER).expect("a built-in source");

        let line = source_line(&facts, &frankfurter, false);

        assert_eq!(line.last_updated, "5 minutes ago");
        assert!(!line.not_fetched);
    }
}
