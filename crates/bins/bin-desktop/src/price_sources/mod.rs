//! Settings › Price Sources' Desktop half (#1858): the page's View, `impl PriceSourcesRouter` and
//! the page's Setup. Every rule, every piece of text, the keymap and the hints are `lib-prices'`;
//! this folder draws the view model and routes. It is a This device page: it stands with no Ledger
//! open, and `Root` tells it each Ledger opened or closed ([`PageLedger`](lib_prices::presenter::PageLedger)).
//!
//! - `view.rs` is the page Presenter's `PageView`, hosted in the generic `ModulePage` as a This
//!   device page. `view/table.rs` draws its table, sharing the row and menu of the Units table in
//!   `units/view/page/render.rs`. The Dialogs' Views are the Units module's (`units/view/dialog/`),
//!   the same Presenters hosted whichever page opens them.
//! - `router.rs` is the Router and the module's entry point ([`price_sources_page`]).
//!
//! The page also answers the Units page's Add price source… and fetch hand-offs (#1878), which
//! reach it through [`CurrentPriceSourcesPage`]: Settings rebuilds the page as the device's Price
//! Sources are handed over, so Units holds where Settings keeps its current page, not the page.

mod router;
mod view;

pub(crate) use router::price_sources_page;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Entity, WeakEntity};
use lib_prices::SharedPriceSources;
use lib_prices::presenter::PriceSourcesPagePresenter;

use crate::dialog_keys::LiveDialogKeys;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::ModulePage;

/// Settings › Price Sources: the page Presenter in the generic page Entity.
pub type PriceSourcesPage = ModulePage<PriceSourcesPagePresenter>;

/// Settings › Price Sources as Settings holds it now, for the Units page's hand-offs. Settings
/// sets it each time it builds the page, and the Units Router reads it as a hand-off begins.
/// Settings is mid-update while it offers a key to the Units page, so the Router can't read the
/// page from Settings itself.
#[derive(Clone, Default)]
pub struct CurrentPriceSourcesPage(Rc<RefCell<Option<WeakEntity<PriceSourcesPage>>>>);

impl CurrentPriceSourcesPage {
    /// `page` is the current one from now on.
    pub fn set(&self, page: &Entity<PriceSourcesPage>) {
        *self.0.borrow_mut() = Some(page.downgrade());
    }

    /// The current page, `None` before Settings builds one or once it has dropped it.
    pub fn get(&self) -> Option<Entity<PriceSourcesPage>> {
        self.0.borrow().as_ref().and_then(WeakEntity::upgrade)
    }
}

/// What the page's Router is built from: the device's Price Sources, the device's tests every
/// Dialog's Test runs through (`None` with no price feed), the Clock they are timed by, and the
/// Dialog keys every Dialog's hints read.
pub struct PriceSourcesSetup {
    pub sources: SharedPriceSources,
    pub tests: Option<lib_prices::SharedFetching>,
    pub clock: lib_core::Clock,
    pub dialog_keys: LiveDialogKeys,
}

/// Settings › Price Sources as the UI tests read it: its view model.
#[doc(hidden)]
pub type SettingsPriceSourcesPageSnapshot = lib_prices::presenter::PriceSourcesPageViewModel;

impl PageSnapshot for SettingsPriceSourcesPageSnapshot {
    type Presenter = PriceSourcesPagePresenter;

    fn read(page: &PriceSourcesPage, _cx: &gpui::App) -> Self {
        page.view_model()
    }
}
