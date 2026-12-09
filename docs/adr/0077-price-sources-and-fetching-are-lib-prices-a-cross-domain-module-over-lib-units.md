# Price Sources and fetching are lib-prices, a cross-domain module over lib-units

[ADR-0043](0043-built-in-price-sources-are-code-referenced-by-id-and-api-keys-sync-encrypted.md)'s 2026-12-09 amendments moved Price Sources and their API keys from the Ledger to `personal-ledger.conf`, so a Price Source no longer belongs to the Units domain. [ADR-0062](0062-price-fetching-lives-in-lib-units-behind-a-transport-port-and-adapter-crates-hold-the-io.md) put the sources, fetching and their ports in `lib-units`, and its 2026-12-09 amendment kept them there behind a device port. This ADR moves them out. Decided in the grilling of [CORE: split Price Sources and fetching out of lib-units](https://github.com/IanTeda/Personal-Ledger/issues/1850) on the [Price Sources belong to the device map](https://github.com/IanTeda/Personal-Ledger/issues/1845).

## Decision

- **`lib-prices` is a cross-domain module over `lib-units`**, as `lib-bill-payments` is over Bills and Transactions. It holds everything a Price Source is and all fetching:
  - the model and the built-in table (fixed keys, popular test symbols, a Custom source's name as its identity); building a request and reading a response into a price or one of the seven failure reasons;
  - Test and its Presenter; the Add, Edit and Delete Interactors, Presenters and Dialogs, and saving a key; the Price Sources page's Presenter, keymap and Messages;
  - `PriceFetching` and its state (rounds, planning, backfill, landing, the call queue, the Daily and Hourly cache), the fetch now, fetch a source and fetch every Unit Interactors, `RecordFetchedPrices` and the price-response input;
  - the ports `PriceSourcesFile` and `PriceTransport`.
  It writes Weekly Prices through `lib-units`' existing ports, so `lib-database` gains no adapter. Each Client keeps one `PriceFetching` per Open Ledger beside `LedgerPorts`, handed the device-sources handle and `LedgerPorts::units()`.
- **`lib-units` keeps Units:** the Unit's link (a source's key or name as a string, its symbol and quote Unit), Weekly Prices, Set price and the Units page. It declares one read port, `UnitPricing`, for what its Presenters show of pricing: the sources on this device (the Source select and **not on this device**), a Unit's fetch state (fetching, failed with its reason, Out of date) and its Daily and Hourly Prices. `lib-prices` implements it, so the bin holds no glue. `f` and `z` stay Units keymap events, which the Client hands to `lib-prices`.
- **`lib-prices-fetch` is the adapter crate**, renamed from `lib-price-feed`: `PriceTransport` over `reqwest` and `PriceSourcesFile` over `lib-config`'s sections (`ConfPriceSourcesFile`), for both Clients. It holds no rules.
- **Dependency rules.** `lib_prices` joins `CROSS_DOMAIN` and depends only on `lib-units` and the shared crates (`lib-core`, `lib-locale`, `lib-toast`, `lib-list-cursor`, `lib-viper`). `lib_prices_fetch` stays in `ADAPTER_CRATES`, depending only on `lib-core`, `lib-config` and `lib-prices`. In `deny.toml`, only `bin_desktop`, `bin_tui` and `lib_prices_fetch` depend on `lib_prices`, and only the two Clients on `lib_prices_fetch`; `lib_database` depends on neither.

## Considered Options

- **Keep the sources and fetching in `lib-units`, renaming only the adapter.** Rejected: a Price Source is device Configuration, not Units data, and has its own Settings page.
- **A `lib-price-sources` feature crate beside a cross-domain `lib-price-fetching`.** Rejected: two crates where one holds both with the same dependency rules; the sources' page and fetching change together.
- **`lib-prices` as a feature crate owning a Prices domain, Weekly Prices and Set price included.** Rejected: it moves the `unit_prices` store to a new domain, makes Unit delete cross two domains and changes `GLOSSARY.md`'s Weekly Price, "a Unit's price", for no gain.
- **A feature crate holding the sources and fetching, writing Weekly Prices through its own port.** Rejected: a feature crate writes only its own domain; writing another is what a cross-domain module is for.
- **The bin answers `UnitPricing`.** Rejected: `lib-prices` already depends on `lib-units`, so it answers it with no glue in either Client.

## Consequences

- Supersedes ADR-0062's "`lib-units` owns fetching" and the crate placement in its 2026-12-09 amendment; the device port, the hosting beside `LedgerPorts`, no undo and `lib-database` losing its Price Source code stand.
- Price Sources have no feature crate of their own; nothing but the two Clients and the adapter depends on `lib-prices`.
- `lib-units`' Presenters (`units_page`, `units_pane`, `unit_prices`, `ledger_prices`) stop naming `PriceFetching` and read `UnitPricing` instead.
- CLAUDE.md's workspace layout, `viper_dependencies.rs` and `deny.toml` change with the build.
