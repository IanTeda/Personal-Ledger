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
//! The page also answers the Units page's Add price source… and fetch hand-offs (#1878): Settings
//! builds it once, so the Units setup holds the page itself.

mod router;
mod view;

pub(crate) use router::price_sources_page;

use lib_prices::SharedPriceSources;
use lib_prices::presenter::PriceSourcesPagePresenter;

use crate::dialog_keys::LiveDialogKeys;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::ModulePage;

/// The device's Price Sources and the tests their Dialogs' Test runs through (`None` with no price
/// feed), built once by `Root` and handed to Settings.
#[derive(Clone)]
pub struct DevicePriceSources {
    pub sources: SharedPriceSources,
    pub tests: Option<lib_prices::SharedFetching>,
}

/// Settings › Price Sources: the page Presenter in the generic page Entity.
pub type PriceSourcesPage = ModulePage<PriceSourcesPagePresenter>;

/// What the page's Router is built from: the device's Price Sources, the Clock the Tests are timed
/// by, and the Dialog keys every Dialog's hints read. The device's tests every Dialog's Test runs
/// through are the Presenter's ([`PriceSourcesPagePresenter::tests`]).
pub struct PriceSourcesSetup {
    pub sources: SharedPriceSources,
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
