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
//! - `view/page/sources.rs` is the Price Sources table Presenter's `PageView`, a second
//!   `ModulePage` ([`PriceSourcesPage`]) beside the Units page (#1869).
//! - `view/page/tables.rs` is [`UnitsView`], the one Settings page hosting both: it holds which table has
//!   focus, offers each key to that table's Presenter, crosses on `Tab` and draws the focused
//!   table's pane.
//! - `router.rs` is both tables' Routers, answering the Units page's hand-offs on the Price Sources
//!   table, and the module's entry point ([`units_page`]).
//!
//! The ports are `lib_units::SharedPorts`, which `LedgerPorts::units()` hands the page and its
//! Dialogs with usage and holdings read from the other domains' stores (#1052, #1084), beside the
//! device's Price Sources, `lib_prices::SharedPriceSources`, which outlive the Ledger (#1855).

mod router;
mod view;

use std::rc::Rc;

use gpui::{App, WeakEntity};
use lib_core::configuration::KeyBindingConfig;
use lib_prices::SharedPriceSources;
use lib_prices::presenter::{DevicePricing, LedgerPricing, PriceSourcesTablePresenter};
use lib_units::presenter::UnitsPagePresenter;
use lib_units::{SharedPorts, UnitPricing};
pub use router::units_page;
pub(crate) use view::dialog::{help, refusal};
pub use view::page::UnitsView;
pub(crate) use view::page::{detail_pane, render_price_sources_page};

use crate::settings::snapshot::PageSnapshot;
use crate::shell::view::module_page::ModulePage;

/// The Units Settings page: the page Presenter, its prices view among its states, in the generic
/// page Entity.
pub type UnitsPage = ModulePage<UnitsPagePresenter>;

/// The Price Sources table beside the Units table: its Presenter in the generic page Entity.
pub type PriceSourcesPage = ModulePage<PriceSourcesTablePresenter>;

/// The Price Sources table as the UI tests read it: its view model.
#[doc(hidden)]
pub type SettingsPriceSourcesSnapshot = lib_prices::presenter::PriceSourcesTableViewModel;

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

/// Whether the Price Sources table, rather than the Units table, has the keyboard, as the UI tests
/// read it.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceSourcesFocused(pub bool);

impl PageSnapshot for PriceSourcesFocused {
    type Presenter = PriceSourcesTablePresenter;

    fn read(page: &PriceSourcesPage, _cx: &App) -> Self {
        Self(page.page_focused())
    }
}

impl PageSnapshot for SettingsPriceSourcesSnapshot {
    type Presenter = PriceSourcesTablePresenter;

    fn read(page: &PriceSourcesPage, _cx: &App) -> Self {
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
    /// The Price Sources table beside the Units table, where the Units page's Router answers its
    /// hand-offs (fetch, test, add or open a Unit's source); `None` until [`UnitsView`] hosts both.
    pub price_sources: Option<WeakEntity<PriceSourcesPage>>,
}

impl UnitsSetup {
    /// The page's Presenter, with its keys, and the Unit prices view's, from `config`, dated by
    /// `clock`, fetching through `fetching` when the Ledger has a price feed, and its Setup.
    pub fn new(
        ports: SharedPorts,
        sources: SharedPriceSources,
        fetching: Option<lib_prices::SharedFetching>,
        deletion: lib_unit_deletion::SharedUnitDeletion,
        dialog_keys: crate::dialog_keys::LiveDialogKeys,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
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
            UnitsPagePresenter::new(ports.clone(), pricing.clone(), clock.clone(), config);
        let setup = Self {
            ports,
            sources,
            pricing,
            deletion,
            dialog_keys,
            clock,
            fetching,
            price_sources: None,
        };
        (presenter, setup)
    }

    /// The Price Sources table's Presenter beside the Units page, its keys from `config`, and its
    /// Setup: this one's, with no table of its own to hand off to.
    pub fn price_sources(&self, config: &KeyBindingConfig) -> (PriceSourcesTablePresenter, Self) {
        let presenter = PriceSourcesTablePresenter::new(
            self.ports.clone(),
            self.sources.clone(),
            self.clock.clone(),
            config,
        )
        .with_fetching(self.fetching.clone());
        let setup = Self {
            ports: self.ports.clone(),
            sources: self.sources.clone(),
            pricing: self.pricing.clone(),
            deletion: self.deletion.clone(),
            dialog_keys: self.dialog_keys.clone(),
            clock: self.clock.clone(),
            fetching: self.fetching.clone(),
            price_sources: None,
        };
        (presenter, setup)
    }

    /// `ports`' Units ports under the default keys, dated by `clock`, for a test that builds
    /// `Root` directly.
    #[cfg(test)]
    pub fn sample(
        ports: &lib_database::LedgerPorts,
        clock: &lib_core::Clock,
    ) -> (UnitsPagePresenter, Self) {
        let config = KeyBindingConfig::default();
        Self::new(
            ports.units(),
            lib_prices::fake::no_sources(),
            None,
            ports.unit_deletion(),
            crate::dialog_keys::LiveDialogKeys::new(lib_viper::dialog::DialogKeys::of(
                &lib_shell::dialog_keymap(&config),
            )),
            clock.clone(),
            &config,
        )
    }
}
