//! Units: the currencies, cryptocurrencies and other commodities a Ledger counts in (`GLOSSARY.md`'s
//! Unit), their links to the Price Sources that price them and their Weekly Prices. The first VIPER
//! module
//! (`docs/development/viper-architecture.md`): Entities, one Interactor per user intent, and the
//! ports they reach storage through, with no UI toolkit and no I/O. `fake` holds in-memory ports
//! and the sample seed for tests and UI-first work.
//!
//! The Price Sources and all fetching are `lib-prices`' (ADR-0077): the Units Presenters read what
//! they show of pricing through the [`UnitPricing`] port, which `lib-prices` implements.
//!
//! The Desktop draws the Presenters' view models (`bin-desktop/src/units/`); the other domains read
//! the Units through their own read ports, answered over the Units store (#1052).

#[cfg(feature = "contract-tests")]
#[expect(
    clippy::expect_used,
    reason = "a contract check is test code a consumer runs, and fails by panicking as a test does"
)]
pub mod contract;
mod entity;
mod error;
pub mod fake;
pub mod interactor;
pub mod keymap;
pub mod msg;
pub mod presenter;
pub mod protocols;

pub use entity::{
    BUILT_IN_KEYS, FetchFacts, FinePrice, FineState, Grain, LastFetched, Precision, PrecisionStep,
    PriceLink, PricingSource, PricingState, PricingStatus, UnitBackfill, UnitFetch, UnitRow,
    Updates, WeeklyPrice, add_unit, edit_unit, is_fixed_key, link_names, remove_unit, same_name,
    sample_units, seed_weekly_prices, seed_written_at, set_unit_active, units_by_code, window,
};
pub use error::{Error, Result};
pub use lib_core::{Money, PriceSourceId, UnitId, UnitKind};
pub use protocols::{
    BaseUnitRepository, Holding, PortsMut, SharedPorts, UnitHoldings, UnitOpenings, UnitPricing,
    UnitRepository, UnitUsage, UnitUse, UnitsDialog, UnitsPorts, UnitsRouter,
};
