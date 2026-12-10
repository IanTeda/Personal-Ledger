# Prices (development)

End-user documentation: [Units](../units.md), whose Price Sources section covers what this module does for the person.

## Overview

`lib-prices` is the Price Sources on this device and all fetching, a cross-domain module over `lib-units` ([ADR-0077](../adr/0077-price-sources-and-fetching-are-lib-prices-a-cross-domain-module-over-lib-units.md), #1856), as `lib-bill-payments` is over Bills and Transactions. It is toolkit-free and I/O-free: the device's configuration files and the network are the adapter crate `lib-prices-fetch`'s. Units, their `PriceLink`, Weekly Prices and the Units page stay in `lib-units` ([Units (development)](units.md)).

## What it holds

- **The Price Sources** (`entity/price_source.rs`): `PriceSource` and the built-in table `BUILT_IN_SOURCES`, a Custom source named by its name (`custom_source_id`), the device's records (`PriceSourceRecord`, `BuiltInOverride`) and `pricing_source`, which reads a source as `lib-units`' `PricingSource`. Manual entry's id and key, `Updates` and `Grain` are `lib-units`'; a test keeps `BUILT_IN_SOURCES`' keys equal to `lib_units::BUILT_IN_KEYS` and the sources equal to `lib_units::fake::sample_sources()`.
- **Fetching** (`fetching/`): `PriceFetching`, the per-Ledger state each Client keeps beside `LedgerPorts`, request building and response reading, rounds, backfill, tests and Daily and Hourly Prices. Its parts are described in [Units (development)](units.md), at their `lib-prices` paths.
- **Interactors** (`interactor/`): Add, Edit and Delete price source, Save a key, Test, Fetch now, Fetch a source, Fetch every Unit and `RecordFetchedPrices`, which writes Weekly Prices through `lib-units`' ports. `RecordPriceHistory` stays in `lib-units`, whose contract runs it.
- **Presenters** (`presenter/`): the Price Sources table (`PriceSourcesTablePresenter`, with its docked pane), the price source form and Delete price source Dialogs and the Test they run, and `LedgerPrices`, the price-response input each Client hosts per Open Ledger.
- **The `UnitPricing` port, answered** (`presenter/pricing.rs`): `LedgerPricing` over an Open Ledger's ports, fetching and Clock (`LedgerPrices::pricing`), and `DevicePricing` over the device's sources alone, for a Client with no price feed, where `fetches()` is false, nothing is asked and every state is empty.
- **Ports** (`protocols.rs`): `PriceSourcesFile` and `PriceTransport`, which `lib-prices-fetch` answers over `lib-config` and `reqwest`; `PriceSourcesRouter`, `PriceSourcesDialog` and `PriceSourcesOutcome`, which each Client's Router answers beside `UnitsRouter`.
- **Errors and Messages**: its own `Error` (every Price Source and fetching Refusal; `PriceSourceGone` and `UnitGone` too, since its Interactors check them), and its own `i18n/` with the `prices-` prefix, composed into each Client's Locale.

## Dependencies

`lib-prices` is in `viper_dependencies.rs`' `CROSS_DOMAIN`, writing `lib-units`, and depends on `lib-core`, `lib-list-cursor`, `lib-locale`, `lib-toast` and `lib-viper` besides. `lib-prices-fetch` is in `ADAPTER_CRATES` and may depend on no feature crate, reaching `lib-units`' types through `lib-prices`' re-exports. `deny.toml` lets only the two Clients, `lib_commands` (its `:price-sources` keymap) and `lib-prices-fetch` depend on `lib-prices`, and only the two Clients on `lib-prices-fetch`; `lib-database` names neither.

## Clients

Each Client builds the device's `SharedPriceSources` once and, per Open Ledger with a price feed, one `LedgerPrices` beside `LedgerPorts`, handing the Units Presenters `LedgerPrices::pricing()` (else `DevicePricing`). The Desktop also builds one `DevicePriceTests` (#1872) for the device's Price Source tests, which run with no Ledger open. The TUI hosts `PriceSourcesTablePresenter` beside the Units page and answers the Units page's `UnitsRouter` hand-offs on it, a price source Dialog's outcome landing in the table's ACTIVITY. The Desktop answers them on Settings › Price Sources' `PriceSourcesPagePresenter` (#1878), whose outcomes from Units always Toast and are logged in the page's ACTIVITY, whether Units opened the Add Dialog through `NewFromUnits` (Manual entry's Add price source…, #1889) or `AddLinkedSource`; the page's own `New` Toasts only below X-Large; the two Presenters share the Unit hand-offs (`presenter/unit_hand_offs.rs`).

## Tests

The moved tests run in `lib-prices`: the Interactors' and fetching's own, the table's beside `lib-units`' Units page, and the Unit prices view's finer grains (`presenter::pricing::finer`) through `lib-units`' `UnitPricesPresenter` over `LedgerPricing`. `fake::LedgerPricesFixture` is where every price-fetching test starts; `contract::price_sources_file_run_all` runs against `InMemoryPriceSourcesFile` and `lib-prices-fetch`'s `ConfPriceSourcesFile`. The captured provider replies are in `crates/libs/lib-prices/fixtures/`.
