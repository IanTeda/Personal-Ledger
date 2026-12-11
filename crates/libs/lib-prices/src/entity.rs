//! The Price Sources (`GLOSSARY.md`'s Price Source): the built-in table, a Custom source and the
//! records the device's configuration files hold. A Unit's link to one is `lib-units`'.

mod price_source;

#[cfg(test)]
pub(crate) use price_source::LinkKeyOf;
pub(crate) use price_source::link_symbol;
pub use price_source::{
    BUILT_IN_SOURCES, BatchRequest, BuiltInOverride, BuiltInSource, COINGECKO, CustomSource,
    Endpoint, FRANKFURTER, HistoryEndpoint, HistoryRef, KeyHelp, KeyPlacement, MANUAL_ENTRY,
    MANUAL_ENTRY_KEY, PriceSource, PriceSourceAuth, PriceSourceRecord, RequestHeader, SeriesShape,
    SourceOrigin, YAHOO_FINANCE, add_custom_source, built_in, custom_name_refusal,
    custom_source_id, edit_custom_source, last_fetched, linked_source, override_built_in,
    price_source, price_source_exists, price_sources, pricing_source, remove_custom_source,
    sources_for_kind,
};
