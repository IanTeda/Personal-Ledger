//! `impl UnitsRouter` and `impl PriceSourcesRouter` for the Desktop: where the Units page's
//! Presenter, its prices view included, and the hand-off table's ask to go. A Dialog opens as
//! an Entity in the Dialog host through the generic [`PageRouter`], built for each `handle` call
//! (`PageView::with_router`), which queues a Notice for the input's `send` to drain. The Units
//! page's pricing hand-offs (Add price source…, fetch) are answered on the hand-off table beside
//! it, inside the same input (#1869); Open source is a Reveal of Settings › Price Sources (#1859).

use gpui::{AppContext as _, Entity};
use lib_prices::presenter::{
    DeletePriceSourcePresenter, PriceSourceFormPresenter, PriceSourcesTableEvent,
    PriceSourcesTablePresenter,
};
use lib_prices::{PriceSourcesDialog, PriceSourcesRouter};
use lib_units::presenter::{
    SetBaseUnitPresenter, SetPricePresenter, UnitFormPresenter, UnitsPagePresenter,
};
use lib_units::{MANUAL_ENTRY, UnitId, UnitsDialog, UnitsRouter};

use super::{PriceSourcesPage, UnitsPage, UnitsSetup, UnitsView};
use crate::announcer::Announcer;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::PageRouter;
use crate::view::event::{Reveal, ViewEvent};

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

    /// The Desktop's page has no `t`, so nothing asks; a source is tested on its own page.
    fn test_link(&mut self, _unit: UnitId) {}

    fn add_linked_source(&mut self, unit: UnitId) {
        self.hand_off(PriceSourcesTableEvent::AddLinkedSource(unit));
    }

    /// Steps Settings to Price Sources with the Unit's source selected, as a Settings page step:
    /// `Root` shows the page and its Presenter selects the source ([`Reveal::PriceSource`]), so
    /// Back returns to Units with its row as left. Manual entry's is its own row.
    fn open_source(&mut self, unit: UnitId) {
        let Some(link) = self
            .setup
            .ports
            .borrow()
            .units()
            .unit(unit)
            .map(|unit| unit.link)
        else {
            return;
        };
        let source = if link.is_manual() {
            Some(MANUAL_ENTRY)
        } else {
            self.setup
                .sources
                .catalogue()
                .linked(&link)
                .map(|source| source.id)
        };
        if let Some(source) = source {
            self.cx.emit(ViewEvent::Reveal(Reveal::PriceSource(source)));
        }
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
