//! The Units module's TUI half (`docs/development/viper-architecture.md`): the Units View, its
//! Dialogs and `impl UnitsRouter`, with the ports behind them. Every rule, every piece of text and
//! the keymap are `lib-units`'; this folder turns crossterm keys into Presenter events and draws
//! the view models, as the Desktop's `units/` does in gpui.
//!
//! - `view/units.rs` is the Units View, hosted by `Shell`, and by Settings › Units, which draws
//!   the same Presenter as TUI-033's tables (`view::settings::units`).
//! - `view/dialog.rs` hosts each Dialog's Presenter and draws it as a floating window.
//! - `router.rs` is the Router, which collects what a Presenter asked for.
//!
//! The ports are `lib_units::SharedPorts`, which `LedgerPorts::units()` hands the Units with
//! usage and holdings read from the stores beside them (#887, #1084).

pub mod router;
pub mod view;

use std::rc::Rc;
use std::sync::mpsc;

use lib_core::configuration::KeyBindingConfig;
use lib_database::{Commit, FakeStores, LedgerPorts, SharedStores, Stores, WriteFailure};
use lib_shell::DialogCommand;
use lib_viper::keymap::Keymap;

/// The Units ports the Units View and its Dialogs share.
pub type TuiPorts = lib_units::SharedPorts;

/// The day [`UnitsSetup::sample`] is dated and its Clock fixed on, so what it shows is the same on
/// every run.
pub(crate) const SAMPLE_DAY: lib_core::Date = lib_core::Date::ymd(2026, 10, 21);

/// What `Shell` builds each Units View from: the shared ports, the stores beside them, the commit
/// each input ends in, the `[keybindings]` the page Presenter builds its own keymaps from, and the
/// Dialogs' keymap.
#[derive(Clone)]
pub struct UnitsSetup {
    pub ports: TuiPorts,
    /// The device's Price Sources and their API keys, in `personal-ledger.conf` (#1855).
    pub sources: lib_prices::SharedPriceSources,
    /// What the Units Presenters read of pricing (`lib-units`' `UnitPricing`): `lib-prices`'
    /// `LedgerPricing` while the Ledger fetches, else `DevicePricing` over `sources`.
    pub pricing: Rc<dyn lib_units::UnitPricing>,
    /// The stores beside the Units, whose rows Settings › Ledger and the base Unit guard count.
    pub stores: SharedStores,
    /// Settings › Ledger's reads and the Ledger's Preferences writes (`LedgerPorts::settings_ledger()`).
    pub settings: lib_settings::SettingsLedger,
    /// The commit that ends each input, held here while Units is the only module that writes.
    pub commit: Rc<dyn Commit>,
    /// The `[keybindings]` the page Presenter builds its keys from.
    pub config: KeyBindingConfig,
    pub dialog_keymap: Keymap<DialogCommand>,
    /// The Open Ledger's price fetching, `None` with no price feed (ADR-0062).
    pub fetching: Option<lib_prices::SharedFetching>,
    /// The Open Ledger's Clock, which the Units View, its Router and its Dialogs read the day and
    /// the time from.
    pub clock: lib_core::Clock,
    /// The Open Ledger's record names, which the palette's record Arguments complete and resolve
    /// to (`LedgerPorts::palette_records()`).
    pub records: Rc<dyn lib_shell::PaletteRecords>,
}

impl UnitsSetup {
    /// The Units of the Ledger `stores` hold, dated by `clock`, under `config`'s key bindings, on the
    /// device's Price Sources `sources`, with the Ledger's ports they were taken from
    /// and the writer's failed writes. The stores are shared out here so a clone of them stays
    /// beside the ports, which `LedgerPorts` keeps to itself (#1212).
    pub fn on(
        stores: Stores,
        clock: lib_core::Clock,
        config: &KeyBindingConfig,
        sources: lib_prices::SharedPriceSources,
    ) -> (Self, LedgerPorts, mpsc::Receiver<WriteFailure>) {
        let shared = stores.share();
        let stores = shared.stores.clone();
        let (ledger, failures) = LedgerPorts::over(shared);
        let setup = Self {
            ports: ledger.units(),
            pricing: Rc::new(lib_prices::presenter::DevicePricing::new(sources.clone())),
            sources,
            stores,
            settings: ledger.settings_ledger(),
            commit: ledger.commit(),
            config: config.clone(),
            dialog_keymap: lib_shell::dialog_keymap(config),
            fetching: None,
            clock,
            records: ledger.palette_records(),
        };
        (setup, ledger, failures)
    }

    /// The sample seed in memory as of [`SAMPLE_DAY`], for a `Shell` built without storage.
    pub fn sample(config: &KeyBindingConfig) -> Self {
        let (stores, _) = Stores::fake(FakeStores::sample(SAMPLE_DAY));
        Self::on(
            stores,
            lib_core::Clock::fixed(SAMPLE_DAY),
            config,
            lib_prices::fake::no_sources(),
        )
        .0
    }

    /// Ends the input just handled, if it wrote anything, as one transaction.
    pub fn commit(&self) {
        self.commit.commit();
    }
}
