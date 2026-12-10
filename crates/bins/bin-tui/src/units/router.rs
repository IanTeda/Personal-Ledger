//! `impl UnitsRouter` for the TUI. A Presenter's `handle` can't reach the Units View it runs in, so
//! the Router collects what it asked for (a Dialog to open, the open one to close, Toasts) and the
//! View applies them once `handle` returns. The page Presenter holds the prices view itself. Built for each call,
//! as on the Desktop. A Dialog's Presenter closes through the shared `DialogRouter`, which this
//! Router also implements; the TUI's Dialogs still read their own keys until its redesign (#805).
//!
//! The Units page's pricing hand-offs (fetch, test, add or open a Unit's source, add a source) are
//! collected as [`Handoff`]s, which the View answers on `lib-prices`' Price Sources table
//! Presenter (#1869, ADR-0077); the table opens its Dialogs through the same Router, as
//! `PriceSourcesRouter`.

use std::rc::Rc;

use lib_prices::presenter::PriceSourcesTableEvent;
use lib_prices::{
    PriceSourcesDialog, PriceSourcesOutcome, PriceSourcesRouter, SharedFetching, SharedPriceSources,
};
use lib_toast::{Notice, Notify, ToastKind};
use lib_units::presenter::UnitsOutcome;
use lib_units::{SharedPorts, UnitId, UnitPricing, UnitsDialog, UnitsRouter};
use lib_viper::dialog::DialogRouter;

use super::UnitsSetup;
use super::view::dialog::Dialog;

pub struct Router<'a> {
    ports: SharedPorts,
    /// What the Unit Dialogs read of pricing: the sources a Unit's link can name.
    pricing: Rc<dyn UnitPricing>,
    /// The device's Price Sources, which the price source Dialogs read and write.
    sources: SharedPriceSources,
    /// Where the Dialogs read the day and the time from.
    clock: lib_core::Clock,
    /// The Open Ledger's price fetching, which the price source forms test through.
    fetching: Option<SharedFetching>,
    toasts: &'a mut Vec<(ToastKind, String)>,
    /// The Dialog the page asked to open, built on the shared ports.
    pub opened: Option<Dialog>,
    /// Set once the open Dialog asked to close, with its confirmed outcome or `None` on cancel.
    pub closed: Option<Closed>,
    /// What the Units page handed the Price Sources table, in order.
    pub handed: Vec<Handoff>,
}

/// How the open Dialog closed: a Unit Dialog's outcome for the Units table, a price source
/// Dialog's for the Price Sources table, `None` on cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    Unit(Option<UnitsOutcome>),
    Source(Option<PriceSourcesOutcome>),
}

/// One of the Units page's hand-offs to the Price Sources table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handoff {
    /// The table's event that answers it.
    Table(PriceSourcesTableEvent),
    /// The Unit's source, selected on the table, which then takes focus.
    OpenSource(UnitId),
}

impl<'a> Router<'a> {
    /// The Router for a Units page or Dialog on the Open Ledger's `setup`: its Dialogs read the day
    /// and the time from the Open Ledger's Clock, and open price source forms that test through its
    /// price fetching.
    pub fn on(setup: &UnitsSetup, toasts: &'a mut Vec<(ToastKind, String)>) -> Self {
        Self {
            ports: setup.ports.clone(),
            pricing: setup.pricing.clone(),
            sources: setup.sources.clone(),
            clock: setup.clock.clone(),
            fetching: setup.fetching.clone(),
            toasts,
            opened: None,
            closed: None,
            handed: Vec::new(),
        }
    }
}

impl UnitsRouter for Router<'_> {
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool {
        self.opened = Dialog::unit(dialog, &self.ports, &self.pricing, &self.clock);
        self.opened.is_some()
    }

    fn add_source(&mut self) {
        self.handed
            .push(Handoff::Table(PriceSourcesTableEvent::New));
    }

    fn fetch_unit(&mut self, unit: UnitId) {
        self.handed
            .push(Handoff::Table(PriceSourcesTableEvent::FetchUnit(unit)));
    }

    fn fetch_all(&mut self) {
        self.handed
            .push(Handoff::Table(PriceSourcesTableEvent::FetchAll));
    }

    fn test_link(&mut self, unit: UnitId) {
        self.handed
            .push(Handoff::Table(PriceSourcesTableEvent::TestLink(unit)));
    }

    fn add_linked_source(&mut self, unit: UnitId) {
        self.handed
            .push(Handoff::Table(PriceSourcesTableEvent::AddLinkedSource(
                unit,
            )));
    }

    fn open_source(&mut self, unit: UnitId) {
        self.handed.push(Handoff::OpenSource(unit));
    }
}

impl PriceSourcesRouter for Router<'_> {
    fn open_dialog(&mut self, dialog: PriceSourcesDialog) -> bool {
        self.opened = Dialog::source(
            dialog,
            &self.ports,
            &self.sources,
            &self.clock,
            self.fetching.as_ref(),
        );
        self.opened.is_some()
    }
}

impl DialogRouter<UnitsOutcome> for Router<'_> {
    fn close(&mut self, outcome: Option<UnitsOutcome>) {
        self.closed = Some(Closed::Unit(outcome));
    }
}

impl DialogRouter<PriceSourcesOutcome> for Router<'_> {
    fn close(&mut self, outcome: Option<PriceSourcesOutcome>) {
        self.closed = Some(Closed::Source(outcome));
    }
}

impl Notify for Router<'_> {
    /// The TUI's status line has no message slot, so a status reads as an Info Toast, whose echo
    /// lands in the footer.
    fn notify(&mut self, notice: Notice) {
        self.toasts.push(match notice {
            Notice::Toast(kind, text) => (kind, text),
            Notice::Status(text) => (ToastKind::Info, text),
            // The TUI keeps no History.
            Notice::Changed(_) => return,
        });
    }
}
