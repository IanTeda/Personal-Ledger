//! Settings › Price Sources' Desktop half (#1858): the page's View, `impl PriceSourcesRouter` and
//! the page's Setup. Every rule, every piece of text, the keymap and the hints are `lib-prices'`;
//! this folder draws the view model and routes. It is a This device page: it stands with no Ledger
//! open, and `Root` tells it each Ledger opened or closed ([`PageLedger`](lib_prices::presenter::PageLedger)).
//!
//! - `view.rs` is the page Presenter's `PageView`, hosted in the generic `ModulePage` as a This
//!   device page. Its table is drawn beside the Units page's Price Sources table, in
//!   `units/view/page/render.rs`, whose row and menu it shares. The Dialogs' Views are the Units
//!   module's (`units/view/dialog/`), the same Presenters hosted whichever page opens them.
//! - `router.rs` is the Router and the module's entry point ([`price_sources_page`]).

mod router;
mod view;

pub(crate) use router::price_sources_page;

use lib_prices::SharedPriceSources;
use lib_prices::presenter::PriceSourcesPagePresenter;

use crate::dialog_keys::LiveDialogKeys;
use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::ModulePage;

/// Settings › Price Sources: the page Presenter in the generic page Entity.
pub type PriceSourcesPage = ModulePage<PriceSourcesPagePresenter>;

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
