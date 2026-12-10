//! `impl UnitsRouter` and `impl PriceSourcesRouter` for the Desktop: where the Units page's
//! Presenter, its prices view included, and the Price Sources table's ask to go. A Dialog opens as
//! an Entity in the Dialog host through the generic [`PageRouter`], built for each `handle` call
//! (`PageView::with_router`), which queues a Notice for the input's `send` to drain. The Units
//! page's pricing hand-offs are answered on the Price Sources table beside it, inside the same
//! input (#1869).

use gpui::{AppContext as _, Entity, EventEmitter};
use lib_prices::presenter::{
    DeletePriceSourcePresenter, PriceSourceFormPresenter, PriceSourcesTableEvent,
    PriceSourcesTablePresenter,
};
use lib_prices::{PriceSourcesDialog, PriceSourcesRouter};
use lib_units::presenter::{
    SetBaseUnitPresenter, SetPricePresenter, UnitFormPresenter, UnitsPagePresenter,
};
use lib_units::{UnitId, UnitsDialog, UnitsRouter};

use super::{PriceSourcesPage, UnitsPage, UnitsSetup, UnitsView};
use crate::announcer::Announcer;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::PageRouter;

/// The Units page asked for its Unit's source to show: [`UnitsView`] gives the Price Sources table
/// focus, which the page's Router has selected the source on.
#[derive(Debug, Clone, Copy)]
pub struct SourceOpened;

impl EventEmitter<SourceOpened> for UnitsPage {}

impl UnitsRouter for PageRouter<'_, '_, UnitsPagePresenter> {
    /// Builds `dialog`'s Presenter on the shared ports, handed the Dialog keys, and hosts it as a
    /// `ModuleDialog`; its confirmed outcome comes back to the page through
    /// [`ModulePage::landing`], whether the tables or the prices view opened it.
    fn open_dialog(&mut self, dialog: UnitsDialog) -> bool {
        open_unit_dialog(self, dialog)
    }

    /// Manual entry's Add price source…: the Price Sources table's own New, its Dialog's outcome
    /// landing on the table.
    fn add_source(&mut self) {
        self.hand_off(PriceSourcesTableEvent::New);
    }

    fn fetch_unit(&mut self, unit: UnitId) {
        self.hand_off(PriceSourcesTableEvent::FetchUnit(unit));
    }

    fn fetch_all(&mut self) {
        self.hand_off(PriceSourcesTableEvent::FetchAll);
    }

    fn test_link(&mut self, unit: UnitId) {
        self.hand_off(PriceSourcesTableEvent::TestLink(unit));
    }

    fn add_linked_source(&mut self, unit: UnitId) {
        self.hand_off(PriceSourcesTableEvent::AddLinkedSource(unit));
    }

    /// Selects the source on the Price Sources table, then has [`UnitsView`] focus that table.
    fn open_source(&mut self, unit: UnitId) {
        self.hand_off(PriceSourcesTableEvent::ShowSourceOf(unit));
        self.cx.emit(SourceOpened);
    }
}

impl PageRouter<'_, '_, UnitsPagePresenter> {
    /// `event` on the Price Sources table beside the page, joining this input.
    fn hand_off(&mut self, event: PriceSourcesTableEvent) {
        let Some(table) = self
            .setup
            .price_sources
            .as_ref()
            .and_then(gpui::WeakEntity::upgrade)
        else {
            return;
        };
        table.update(self.cx, |table, cx| table.send(event, cx));
    }
}

impl PriceSourcesRouter for PageRouter<'_, '_, PriceSourcesTablePresenter> {
    /// The price source Dialogs, their outcomes landing on the table.
    fn open_dialog(&mut self, dialog: PriceSourcesDialog) -> bool {
        let setup = self.setup;
        let (ports, keys) = (setup.ports.clone(), setup.dialog_keys.get());
        let sources = setup.sources.clone();
        match dialog {
            PriceSourcesDialog::AddPriceSource => {
                let form = PriceSourceFormPresenter::add(Some(ports), sources, keys);
                self.open(testing(form, setup));
            }
            PriceSourcesDialog::AddPriceSourceFor(unit) => {
                let Some(form) = PriceSourceFormPresenter::add_for(ports, sources, unit, keys)
                else {
                    return false;
                };
                self.open(testing(form, setup));
            }
            PriceSourcesDialog::EditPriceSource(id) => {
                let Some(form) = PriceSourceFormPresenter::edit(Some(ports), sources, id, keys)
                else {
                    return false;
                };
                self.open(testing(form, setup));
            }
            PriceSourcesDialog::DeletePriceSource(id) => {
                let Some(delete) = DeletePriceSourcePresenter::new(Some(ports), sources, id, keys)
                else {
                    return false;
                };
                self.open(delete);
            }
        }
        true
    }
}

/// Builds Unit Dialog `dialog`'s Presenter on `router`'s Setup and hosts it, its outcome landing
/// on the page. Delete unit is the Unit Deletion module's Dialog, which writes the Institutions
/// that name the Unit too.
fn open_unit_dialog(
    router: &mut PageRouter<'_, '_, UnitsPagePresenter>,
    dialog: UnitsDialog,
) -> bool {
    let setup = router.setup;
    let (ports, keys) = (setup.ports.clone(), setup.dialog_keys.get());
    let pricing = setup.pricing.clone();
    match dialog {
        UnitsDialog::AddUnit => router.open(UnitFormPresenter::add(
            ports,
            pricing,
            setup.clock.clone(),
            keys,
        )),
        UnitsDialog::EditUnit(id) => {
            let Some(form) = UnitFormPresenter::edit(ports, pricing, setup.clock.clone(), id, keys)
            else {
                return false;
            };
            router.open(form);
        }
        UnitsDialog::DeleteUnit(id) => {
            let landed = router.landing();
            return crate::unit_deletion::router::open_delete(
                router.cx,
                &ports,
                &setup.deletion,
                id,
                keys,
                landed,
            );
        }
        UnitsDialog::SetBaseUnit(chosen) => {
            let dialog = SetBaseUnitPresenter::new(ports, keys);
            router.open(match chosen {
                Some(id) => dialog.choosing(id),
                None => dialog,
            });
        }
        UnitsDialog::SetPrice(id) => {
            let Some(set) = SetPricePresenter::new(ports, setup.clock.clone(), id, keys) else {
                return false;
            };
            router.open(set);
        }
    }
    true
}

/// `form` testing through the Open Ledger's fetching, when it has a price feed.
fn testing(form: PriceSourceFormPresenter, setup: &UnitsSetup) -> PriceSourceFormPresenter {
    form.with_testing(setup.fetching.clone(), setup.clock.clone())
}

/// The Units module's entry point: its Settings page, the Units table's `presenter` routed over
/// `setup` beside the Price Sources table's built from it under `config`, which the Settings View
/// hosts as any other page.
pub fn units_page(
    presenter: UnitsPagePresenter,
    mut setup: UnitsSetup,
    announcer: Entity<Announcer>,
    config: &lib_core::configuration::KeyBindingConfig,
    cx: &mut gpui::App,
) -> Entity<UnitsView> {
    let (table, table_setup) = setup.price_sources(config);
    let sources: Entity<PriceSourcesPage> =
        cx.new(|cx| ModulePage::new(table, table_setup, &announcer, cx));
    setup.price_sources = Some(sources.downgrade());
    let units: Entity<UnitsPage> = cx.new(|cx| ModulePage::new(presenter, setup, &announcer, cx));
    cx.new(|cx| UnitsView::new(units, sources, cx))
}
