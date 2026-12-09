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
- **`lib-prices-fetch` is the adapter crate**, renamed from `lib-price-feed`: `PriceTransport` over `reqwest` and `PriceSourcesFile` over `lib-config`'s sections (`ConfPriceSourcesFile`), for both Clients. It holds no rules: it refuses only a write the file, as it stands, can't take (a source a file above the user's sets, a name already there), as a guard against a stale read; the Interactor decides the rule and gives the refusal (#1863).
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

## Amendment (2026-12-10): what lib-units sees of pricing

Decided in [CORE: what lib-units sees of Price Sources and fetching once lib-prices owns them](https://github.com/IanTeda/Personal-Ledger/issues/1860), after the first build of this split found Units Presenters needing more than `UnitPricing` gave them.

- **The Price Sources table is a `lib-prices` Presenter, not part of the Units page.** Each Client hosts it beside the Units table, holding which table has focus and routing `Tab` between them, and each table's pane comes from its own Presenter: the Desktop until Units hands its sources to the Price Sources page, the TUI until its redesign. The Price Sources page reuses it. A source row's state, Fetch now on a source, Test a source, Add, Edit and Delete and saving a key never cross into `lib-units`.
- **The Units page hands its Unit-side pricing actions to `lib-prices` through `UnitsRouter`**, as Bills hands Pay to `lib-bill-payments`: fetch this Unit, fetch every Unit, test this Unit's link, and add the source a Unit not on this device names. Each Client answers them over `lib-prices`.
- **`UnitPricing` is one port, not a read port**: the sources on this device as `PricingSource`, a value type `lib-units` declares (the link key, name, Unit Kinds, Updates, grains, reach and attribution; `Updates`, `Grain` and `UnitKind` stay in `lib-units`); a Unit's fetch and backfill state, display-ready, their failure text rendered by `lib-prices`; Daily and Hourly Prices read and asked for; and whether it fetches at all. Every Units Presenter takes it, never optional: `lib-prices` answers it over a Ledger's `LedgerPrices`, and over the device's sources alone when the Client has no price feed, where it never fetches. `AddUnit` and `EditUnit` check a link's source against it; `lib-units` keeps only `PriceSourceGone`, and every Price Source error moves to `lib-prices`.
- **`LedgerPrices`, the price-response input, moves to `lib-prices` whole.** The Presenters that stop naming `PriceFetching` and read `UnitPricing` are `units_page`, `units_pane`, `unit_prices` and `unit_form`; the Consequences line naming `ledger_prices` among them is superseded.
