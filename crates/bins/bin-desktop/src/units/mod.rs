//! The Units module's Desktop half (`docs/development/viper-architecture.md`): the Views for the
//! Units Settings page and its Dialogs, and `impl UnitsRouter`. Every rule, every piece of text and
//! the keymap are `lib-units`' and, for the Price Sources table and its Dialogs, `lib-prices`'
//! (ADR-0077); this folder turns gpui keys and clicks into Presenter events and
//! draws the view models.
//!
//! - `view/page.rs` is the page Presenter's `PageView`: the generic `ModulePage` hosts it
//!   ([`UnitsPage`]), which the Settings View hosts as any other page (ADR-0056). A Unit's prices
//!   view is a state of the page Presenter, drawn in place of the tables.
//! - `view/dialog.rs` and `view/dialog/` are each Dialog Presenter's `DialogView`, hosted in a
//!   generic `ModuleDialog` (ADR-0056).
//! - `view/page/tables.rs` is [`UnitsView`], the Settings page hosting it: it offers each key to
//!   the Units page and draws it with PRICE HISTORY.
//! - `router.rs` is the Router, handing the Units page's Add price source… and fetch to Settings ›
//!   Price Sources (`price_sources/`, #1878), whose Dialog opens over Units (Open source is a
//!   Reveal of that page), and the module's entry point ([`units_page`]).
//!
//! The ports are `lib_units::SharedPorts`, which `LedgerPorts::units()` hands the page and its
//! Dialogs with usage and holdings read from the other domains' stores (#1052, #1084), beside the
//! device's Price Sources, `lib_prices::SharedPriceSources`, which outlive the Ledger (#1855).

mod router;
mod view;

use std::rc::Rc;

use gpui::App;
use lib_core::configuration::KeyBindingConfig;
use lib_prices::SharedPriceSources;
use lib_prices::presenter::{DevicePricing, LedgerPricing};
use lib_units::presenter::UnitsPagePresenter;
use lib_units::{SharedPorts, UnitPricing};
pub use router::units_page;
pub(crate) use view::dialog::{help, refusal};
pub use view::page::UnitsView;
pub(crate) use view::page::detail_pane;

use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::ModulePage;

/// The Units Settings page: the page Presenter, its prices view among its states, in the generic
/// page Entity.
pub type UnitsPage = ModulePage<UnitsPagePresenter>;

/// The Units page as the UI tests read it: its view model.
#[doc(hidden)]
pub type SettingsUnitsSnapshot = lib_units::presenter::UnitsPageViewModel;

/// The Unit prices view as the UI tests read it: its view model, while it shows.
#[doc(hidden)]
pub type UnitPricesSnapshot = lib_units::presenter::UnitPricesViewModel;

impl PageSnapshot for SettingsUnitsSnapshot {
    type Presenter = UnitsPagePresenter;

    fn read(page: &UnitsPage, _cx: &App) -> Self {
        page.view_model()
    }
}

/// `None` while the Unit prices view is closed.
impl PageSnapshot for Option<UnitPricesSnapshot> {
    type Presenter = UnitsPagePresenter;

    fn read(page: &UnitsPage, _cx: &App) -> Self {
        page.view_model().prices
    }
}

/// What the Units page's Router is built from for each call (its `PageView::Setup`): the ports and
/// Dialog keys its Dialogs open on, and the Clock the Set price Dialog reads now from.
pub struct UnitsSetup {
    pub ports: SharedPorts,
    /// The device's Price Sources and their API keys, in `personal-ledger.conf` (#1855).
    pub sources: SharedPriceSources,
    /// What the Units Presenters read of pricing (`lib-units`' `UnitPricing`): `lib-prices`'
    /// `LedgerPricing` while the Ledger fetches, else `DevicePricing` over `sources`.
    pub pricing: Rc<dyn UnitPricing>,
    /// The Unit Deletion module's port over the Units and Institutions stores, which Delete unit
    /// writes through (#903).
    pub deletion: lib_unit_deletion::SharedUnitDeletion,
    /// The Dialog keymap's chords, which the module's Dialogs build their status-line hints from.
    pub dialog_keys: crate::dialog_keys::LiveDialogKeys,
    pub clock: lib_core::Clock,
    /// The Open Ledger's price fetching, which the price source forms test through; `None` with
    /// no price feed, when they offer no test.
    pub fetching: Option<lib_prices::SharedFetching>,
    /// Settings › Price Sources, where the Router hands the Units page's Add price source… and
    /// fetch (#1878).
    pub price_sources: gpui::Entity<crate::price_sources::PriceSourcesPage>,
}

impl UnitsSetup {
    /// The page's Presenter, with its keys, and the Unit prices view's, from `config`, dated by
    /// `clock`, fetching through `fetching` when the Ledger has a price feed, and its Setup.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is a separate thing the Units page is built on; bundling them would only rename the list"
    )]
    pub fn new(
        ports: SharedPorts,
        sources: SharedPriceSources,
        fetching: Option<lib_prices::SharedFetching>,
        deletion: lib_unit_deletion::SharedUnitDeletion,
        dialog_keys: crate::dialog_keys::LiveDialogKeys,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
        price_sources: gpui::Entity<crate::price_sources::PriceSourcesPage>,
    ) -> (UnitsPagePresenter, Self) {
        let pricing: Rc<dyn UnitPricing> = match &fetching {
            Some(fetching) => Rc::new(LedgerPricing::new(
                ports.clone(),
                fetching.clone(),
                clock.clone(),
            )),
            None => Rc::new(DevicePricing::new(sources.clone())),
        };
        let presenter =
            UnitsPagePresenter::for_settings(ports.clone(), pricing.clone(), clock.clone(), config);
        let setup = Self {
            ports,
            sources,
            pricing,
            deletion,
            dialog_keys,
            clock,
            fetching,
            price_sources,
        };
        (presenter, setup)
    }

    /// `ports`' Units ports under the default keys, dated by `clock`, for a test that builds
    /// `Root` directly.
    #[cfg(test)]
    pub fn sample(
        ports: &lib_database::LedgerPorts,
        clock: &lib_core::Clock,
        price_sources: gpui::Entity<crate::price_sources::PriceSourcesPage>,
    ) -> (UnitsPagePresenter, Self) {
        let config = KeyBindingConfig::default();
        Self::new(
            ports.units(),
            Rc::new(lib_prices_fetch::ConfPriceSourcesFile::default()),
            None,
            ports.unit_deletion(),
            crate::dialog_keys::LiveDialogKeys::new(lib_viper::dialog::DialogKeys::of(
                &lib_shell::dialog_keymap(&config),
            )),
            clock.clone(),
            &config,
            price_sources,
        )
    }
}
