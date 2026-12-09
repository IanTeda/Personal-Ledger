//! The Units module's Desktop half (`docs/development/viper-architecture.md`): the Views for the
//! Units Settings page and its Dialogs, and `impl UnitsRouter`. Every rule, every piece of text and
//! the keymap are `lib-units`'; this folder turns gpui keys and clicks into Presenter events and
//! draws the view models.
//!
//! - `view/page.rs` is the page Presenter's `PageView`: the generic `ModulePage` hosts it
//!   ([`UnitsPage`]), which the Settings View hosts as any other page (ADR-0056). A Unit's prices
//!   view is a state of the page Presenter, drawn in place of the tables.
//! - `view/dialog.rs` and `view/dialog/` are each Dialog Presenter's `DialogView`, hosted in a
//!   generic `ModuleDialog` (ADR-0056).
//! - `router.rs` is the Router and the module's entry point ([`units_page`]).
//!
//! The ports are `lib_units::SharedPorts`, which `LedgerPorts::units()` hands the page and its
//! Dialogs with usage and holdings read from the other domains' stores (#1052, #1084), beside the
//! device's Price Sources, `lib_units::SharedPriceSources`, which outlive the Ledger (#1855).

mod router;
mod view;

use gpui::App;
use lib_core::configuration::KeyBindingConfig;
use lib_units::presenter::UnitsPagePresenter;
use lib_units::{SharedPorts, SharedPriceSources};
pub use router::units_page;
pub(crate) use view::dialog::{help, refusal};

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
    /// The Unit Deletion module's port over the Units and Institutions stores, which Delete unit
    /// writes through (#903).
    pub deletion: lib_unit_deletion::SharedUnitDeletion,
    /// The Dialog keymap's chords, which the module's Dialogs build their status-line hints from.
    pub dialog_keys: crate::dialog_keys::LiveDialogKeys,
    pub clock: lib_core::Clock,
    /// The Open Ledger's price fetching, which the price source forms test through; `None` with
    /// no price feed, when they offer no test.
    pub fetching: Option<lib_units::SharedFetching>,
}

impl UnitsSetup {
    /// The page's Presenter, with its keys, and the Unit prices view's, from `config`, dated by
    /// `clock`, fetching through `fetching` when the Ledger has a price feed, and its Setup.
    pub fn new(
        ports: SharedPorts,
        sources: SharedPriceSources,
        fetching: Option<lib_units::SharedFetching>,
        deletion: lib_unit_deletion::SharedUnitDeletion,
        dialog_keys: crate::dialog_keys::LiveDialogKeys,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
    ) -> (UnitsPagePresenter, Self) {
        let presenter =
            UnitsPagePresenter::new(ports.clone(), sources.clone(), clock.clone(), config)
                .with_fetching(fetching.clone());
        let setup = Self {
            ports,
            sources,
            deletion,
            dialog_keys,
            clock,
            fetching,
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
            lib_units::fake::no_sources(),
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
