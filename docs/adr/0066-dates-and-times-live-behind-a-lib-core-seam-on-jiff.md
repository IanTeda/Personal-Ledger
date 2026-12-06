# Dates and times live behind a `lib-core` seam, on `jiff`

RUSTSEC-2026-0543 (2026-09-14) marks every `chrono` version unmaintained, with no patch, and recommends `jiff` or `time`. `chrono-tz` gets no more tzdata updates. [#1607](https://github.com/IanTeda/Personal-Ledger/issues/1607) ignored the advisory in `deny.toml` for now. At the time, 25 workspace crates named `chrono` directly, across 277 files. Under `unmaintained = "workspace"`, the ignore can end only when none does. Decided on the [What replaces chrono map](https://github.com/IanTeda/Personal-Ledger/issues/1610), in the grillings of [The shape of lib-core's date seam](https://github.com/IanTeda/Personal-Ledger/issues/1616) and [Move off chrono or stay, and to what](https://github.com/IanTeda/Personal-Ledger/issues/1617), on the findings of [How jiff, time and a chrono fork meet our date needs](https://github.com/IanTeda/Personal-Ledger/issues/1614).

## Decision

- **`lib-core` owns the app's date and time types.** `lib_core::time` holds opaque newtypes with private fields, re-exported at the crate root: `Date`, `Timestamp` (an instant in UTC), `LocalDateTime`, `TimeOfDay` and `Elapsed`. `UtcDateTime` folds into `Timestamp`, and the HLC's `physical` is a `Timestamp`. No other crate names the library. There's no zone type: local time comes only from `Clock`.
- **The surface grows from need.** `Date` has a fallible `new` and a panicking literal `ymd`, plus `add_days`, a clamped `add_months`, `days_until`, first and last of month, and ISO `Display`/`FromStr`. `Timestamp` adds and subtracts `std::time::Duration`, and `since` returns `Elapsed`. There's no `format(&str)`: people read dates only through `lib-locale`, which builds ICU values from the seam's plain parts. A new need is added to the seam, never met by reaching past it.
- **`now` has one door, enforced by lint.** `Clock` is `Send + Sync`, and `Clock::system()` is the one reader of the real time and the device's zone. `Timestamp::now` is private to `lib-core` and called only by `Clock::system()`. Clippy's `disallowed_methods` bans calling `Clock::system()` and `std::time::SystemTime::now`, so each composition root (each bin's start, the Sync Server's `main`, `db-seed`) builds the one Clock under an `#[expect]` and hands it on. Every other caller gets the day or the instant from `Clock` or from its caller. Tests never read the real time of day or the date; the one exception is `lib-tracing`'s log-file test, which calls `std::time::SystemTime::now` behind an `#[expect]` only to make a temp folder name unique. The HLC and the Sync Server's auth read now from the Clock their composition root builds (#1691).
- **`jiff` 1.x is the library behind the seam.** `Clock::system()` reads the system zone through a seam constructor, using `jiff`'s default features: system zoneinfo, with tzdata bundled on Windows.
- **The glue is the seam's own.** `lib-core` holds:
  - `sqlx` `Type`/`Encode`/`Decode` on Sqlite, behind its `sqlx` feature;
  - `serde`.

  So `jiff-sqlx` isn't needed, and the workspace turns off the `chrono` features of `sqlx` and `fake`.
- **One stored text per type.** A date is `YYYY-MM-DD`. A `Timestamp` holds whole milliseconds, and every way to build one truncates to the millisecond, toward the past. It is written as `YYYY-MM-DDTHH:MM:SS.sssZ`, in UTC with exactly 3 fraction digits, the form the schema's `strftime('%Y-%m-%dT%H:%M:%fZ','now')` defaults already write. This is its one text form: `Display`, `serde` and the HLC's wire text (`<stored form>:<logical>`) all write it. The seam also reads `chrono`'s `+00:00` form and 0, 6 or 9 fraction digits, truncating, so rows and HLC text already written need no migration. New rows are all one fixed width and sort as text.
- **Toasts and logs hold instants.** Toast history and the log buffer store `Timestamp`s, and turn them into local time only when drawing, through `Clock::local_time`.

## Considered Options

- **Stay on `chrono` until a named trigger.** Rejected: there's no credible trigger. The advisory covers every version, there's no patch, and `chrono-tz` has stopped.
- **`time` 0.3.** It supports `sqlx` 0.8 and `fake` natively. Rejected: it's still 0.x, it has no month arithmetic (we have 9 clamped-month callers), and its `serde` defaults differ from today's text. Once the seam owns the `sqlx` glue, its integrations count for nothing.
- **A `chrono` fork (`sad-chrono`).** Rejected: it's weeks old, with one maintainer, and could be used only through `[patch]`.
- **`jiff` without a seam, through `jiff-sqlx` and hand-built test dates.** Rejected: `jiff-sqlx` 1.0 needs `sqlx` 0.9, and every crate would name `jiff`, so the next unmaintained advisory would cost the same sweep again.
- **Type aliases (`pub use jiff::civil::Date`).** Rejected: an alias hands every caller the library's whole API, so the library isn't hidden.
- **Pin `chrono`'s `+00:00` timestamp text.** Rejected: the schema's defaults already write the `Z` form, so the database would keep holding two forms.

## Consequences

- The migration starts with the seam in `lib-core`, then moves crate by crate. Its order and halfway state belong to the migration spec, not to this ADR.
- The `deny.toml` ignore of RUSTSEC-2026-0543 ends when the last workspace crate drops `chrono`. `chrono` stays in `Cargo.lock` through `gpui-component` until that crate moves.
- Moving library again, should `jiff` stall, touches only `lib-core`.
- Timestamps lose sub-millisecond precision, in memory as well as stored, so an instant reads back from a row, `serde` or the HLC's wire text equal to the one written (#1693).
- Upgrading `sqlx` to 0.9 is no longer tied to this choice.
