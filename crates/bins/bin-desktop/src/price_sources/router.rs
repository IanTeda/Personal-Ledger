//! `impl PriceSourcesRouter` for Settings › Price Sources: each Dialog the page asks for opens as a
//! `ModuleDialog` in the Dialog host through the generic [`PageRouter`], over the Open Ledger's
//! Units the page lends it (`None` with no Ledger open), its Test running through the device's
//! tests, and its confirmed outcome landing back on the page.

use gpui::{AppContext as _, Context, Entity};
use lib_prices::SharedFetching;
use lib_prices::presenter::{
    DeletePriceSourcePresenter, PriceSourceFormPresenter, PriceSourcesPagePresenter,
};
use lib_prices::{PriceSourceId, PriceSourcesDialog, PriceSourcesRouter};
use lib_units::SharedPorts;

use super::{PriceSourcesPage, PriceSourcesSetup};
use crate::settings::state::SettingsView;
use crate::shell::view::module_page::ModulePage;
use crate::shell::view::page_router::PageRouter;

/// The page's Router for one call, lent the Open Ledger's Units the Presenter held as it began.
pub(super) type Router<'a, 'b> = PageRouter<'a, 'b, PriceSourcesPagePresenter, Lent>;

/// What the page lends its Router: the Open Ledger's Units and the device's tests.
pub(super) struct Lent {
    pub ports: Option<SharedPorts>,
    pub tests: Option<SharedFetching>,
}

impl PriceSourcesRouter for Router<'_, '_> {
    /// The Add, Edit and Delete price source Dialogs, and Add price source… for a Unit, which the
    /// Units page hands off and which needs the Open Ledger's Units. Each opens over whichever page
    /// shows, its outcome landing here.
    fn open_dialog(&mut self, dialog: PriceSourcesDialog) -> bool {
        let setup = self.setup;
        let (ports, sources, keys) = (
            self.lent.ports.clone(),
            setup.sources.clone(),
            setup.dialog_keys.get(),
        );
        match dialog {
            PriceSourcesDialog::AddPriceSource => {
                let form = PriceSourceFormPresenter::add(ports, sources, keys);
                self.open(testing(form, setup, self.lent.tests.clone()));
            }
            PriceSourcesDialog::AddPriceSourceFor(unit) => {
                let Some(form) = ports.and_then(|ports| {
                    PriceSourceFormPresenter::add_for(ports, sources, unit, keys)
                }) else {
                    return false;
                };
                self.open(testing(form, setup, self.lent.tests.clone()));
            }
            PriceSourcesDialog::EditPriceSource(id) => {
                let Some(form) = PriceSourceFormPresenter::edit(ports, sources, id, keys) else {
                    return false;
                };
                self.open(testing(form, setup, self.lent.tests.clone()));
            }
            PriceSourcesDialog::DeletePriceSource(id) => {
                let Some(delete) = DeletePriceSourcePresenter::new(ports, sources, id, keys) else {
                    return false;
                };
                self.open(delete);
            }
        }
        true
    }

    /// The Edit Dialog with its Symbol focused, for a symbol to test.
    fn open_symbol_test(&mut self, id: PriceSourceId) -> bool {
        let setup = self.setup;
        let Some(form) = PriceSourceFormPresenter::edit(
            self.lent.ports.clone(),
            setup.sources.clone(),
            id,
            setup.dialog_keys.get(),
        ) else {
            return false;
        };
        self.open(testing(form, setup, self.lent.tests.clone()).on_symbol());
        true
    }
}

/// `form` testing through `tests`, the device's, when there is a price feed.
fn testing(
    form: PriceSourceFormPresenter,
    setup: &PriceSourcesSetup,
    tests: Option<SharedFetching>,
) -> PriceSourceFormPresenter {
    form.with_testing(tests, setup.clock.clone())
}

/// The module's entry point: its Settings page, `presenter` routed over `setup`. It reads no
/// Ledger of its own, so it stands before one opens, as the other This device pages do.
pub(crate) fn price_sources_page(
    presenter: PriceSourcesPagePresenter,
    setup: PriceSourcesSetup,
    cx: &mut Context<'_, SettingsView>,
) -> Entity<PriceSourcesPage> {
    cx.new(|cx| ModulePage::detached(presenter, setup, cx))
}
