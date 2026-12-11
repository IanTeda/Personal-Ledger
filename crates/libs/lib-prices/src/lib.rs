//! Prices (ADR-0077): the Price Sources on this device and all fetching, a cross-domain module over
//! `lib-units`, as `lib-bill-payments` is over Bills and Transactions. It holds what a Price Source
//! is (the built-in table, a Custom source's name as its identity), building a request and reading
//! its response, the Add, Edit, Delete and Test Interactors and Presenters, the Price Sources
//! table, and [`PriceFetching`] with the price-response input, [`presenter::LedgerPrices`], both
//! Clients host one of per Open Ledger. It writes Weekly Prices through `lib-units`' ports, and
//! answers `lib-units`' [`UnitPricing`](lib_units::UnitPricing) port, so the Units Presenters show
//! pricing without naming any of it. No UI toolkit and no I/O: the device's configuration files
//! and the network are `lib-prices-fetch`'s, behind [`PriceSourcesFile`] and [`PriceTransport`].

#[cfg(feature = "contract-tests")]
#[expect(
    clippy::expect_used,
    reason = "a contract check is test code a consumer runs, and fails by panicking as a test does"
)]
pub mod contract;
mod entity;
mod error;
pub mod fake;
pub mod fetching;
pub mod interactor;
pub mod keymap;
pub mod msg;
pub mod presenter;
pub mod protocols;

pub use entity::{
    BUILT_IN_SOURCES, BatchRequest, BuiltInOverride, BuiltInSource, COINGECKO, CustomSource,
    Endpoint, FRANKFURTER, HistoryEndpoint, HistoryRef, KeyHelp, KeyPlacement, MANUAL_ENTRY,
    MANUAL_ENTRY_KEY, PriceSource, PriceSourceAuth, PriceSourceRecord, RequestHeader, SeriesShape,
    SourceOrigin, YAHOO_FINANCE, add_custom_source, built_in, custom_name_refusal,
    custom_source_id, edit_custom_source, last_fetched, linked_source, override_built_in,
    price_source, price_source_exists, price_sources, pricing_source, remove_custom_source,
    sources_for_kind,
};
pub use error::{Error, Result};
pub use fetching::{
    CallRate, FINE_FRESH, FetchFailure, FetchOutcome, LastFetch, MIN_BACK_OFF, PriceFetching,
    PriceRequest, PriceResponse, PriceTransport, RETRY_AFTER_DEFAULT, RequestId, RequestKey,
    SharedFetching, TransportError, TransportOutcome,
};
pub use lib_core::PriceSourceId;
/// What a Price Source holds of `lib-units`, re-exported for the adapter, which depends on
/// `lib-prices` alone.
pub use lib_units::Updates;
pub use protocols::{
    DeviceSource, DeviceSources, KeyState, PriceSourcesDialog, PriceSourcesFile,
    PriceSourcesOutcome, PriceSourcesRouter, RefusedSourceFile, SharedPriceSources,
    SourceCatalogue, SourceFileRefusal, SourceLayer,
};

// `lib-units`' types the moved rules name, in scope as `crate::` paths.
#[cfg(test)]
use lib_units::{Precision, UnitKind, sample_units};
use lib_units::{PriceLink, UnitRow, WeeklyPrice, units_by_code};
