# A Unit's Price Source is optional, and a Custom source's request is optional

[ADR-0043](0043-built-in-price-sources-are-code-referenced-by-id-and-api-keys-sync-encrypted.md) gave every Unit a Price Source, with Manual entry as the fallback that never fetches, named by the fixed key `manual` and listed first among the device's sources. Once Price Sources belonged to the device and got their own Settings page ([ADR-0077](0077-price-sources-and-fetching-are-lib-prices-a-cross-domain-module-over-lib-units.md)), Manual entry was the one row there with nothing to configure, and a person who prices Units by hand had no way to name where those prices come from or be reminded to enter them. Decided in the grilling of [CORE: does Manual entry leave the Price Sources table](https://github.com/IanTeda/Personal-Ledger/issues/1900).

## Decision

- **Manual entry is retired.** A Unit's Price Source is optional: a Unit with no source stores no link, is **priced by hand** through Set price, and is never fetched, backfilled or Out of date. The Unit form's source choice opens with "None (priced by hand)". `manual` is no longer a fixed key or a reserved name, and every Manual entry Message, constant and variant goes.
- **A Custom source's request is optional.** A Custom source with a request fetches, as before. One with none never fetches, so it offers no Test, fetch now or backfill, and shows no address. It keeps everything else a Custom source has: its name as its identity, an optional note, its Updates interval, its place in `personal-ledger.conf`, Edit and Delete. Its Updates interval reads as how often the person means to price its Units, so Out of date reminds them rather than marking a fetch that failed. A person may add as many as they like through the page's +.
- **The Price Sources table lists only sources the device keeps**: the built-ins and the Custom sources. The page's count follows the rows, and its footer says that a Unit with no source is priced by hand.
- **The Unit form hides the symbol** for no source and for a Custom source with no request, since a symbol only names the Unit to a request; the quote Unit stays, since Set price states the price in it.
- **Units' Add price source…**, offered on a Manual-entry Unit's pane since #1889, is offered on a Unit with no source.
- **Both Clients follow together**, through the `lib-prices` and `lib-units` Presenters; only the Views draw "—" and "None (priced by hand)".

## Considered options

- **Keep Manual entry as one pseudo-source and hide its row.** Rejected: it leaves a sentinel key beside Custom names, a source that can't be configured, and no way to name or time hand pricing.
- **A separate "manual source" kind beside Custom sources.** Rejected: "manual" already names the Manual only Updates setting, and an optional request gives the same thing with one term and one Dialog.

## Consequences

- Units' stored link becomes optional; the schema is in concept, so `create_units_table.sql` changes in place and the Sample Ledger is re-seeded, its Manual entry Units becoming Units with no source.
- Supersedes ADR-0043's Manual entry: "never Manual entry" in backfill's Which Units reads "never a Unit with no source or on a Custom source with no request", and `manual` leaves its fixed keys.
