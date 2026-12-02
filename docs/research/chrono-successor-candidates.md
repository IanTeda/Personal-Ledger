# Research: how jiff, time and a chrono fork meet our date needs

**Question** (#1614, on the map #1610). How well does each candidate (`jiff`, `time`, and any maintained `chrono` fork) meet what this workspace needs from a date library: the advisory's advice, maintenance, `sqlx` 0.8 on SQLite (byte for byte against the TEXT `chrono` writes today), `serde`, ICU4X, the calendar arithmetic in `lib-core/src/budget_period.rs`, and `fake`?

**Method.** Primary sources only: the RustSec advisory file, `chrono`'s own issue #1768, the crates.io API (versions, MSRVs, features, dependencies, owners), the published source of `sqlx-sqlite` 0.8.6 and 0.9.1, `jiff-sqlx` 0.1.1 and 1.0.0 and `jiff-icu` 1.0.1, `jiff`'s CHANGELOG, the `sad-chrono` README, and the GitHub API for commit activity. The byte formats were then checked by a throwaway probe (not committed) that ran each crate's SQLite encoding and `serde_json` side by side with `chrono` 0.4.45, `jiff` 1.1.0, `time` 0.3.55 and `jiff-icu` 1.0.1. Local usage was read on `concept`. Checked 2026-12-02.

This supersedes the premise of [`chrono-alternatives.md`](chrono-alternatives.md) (commit fd7ebd2), which found no deprecation and no `jiff` `sqlx` support: both have changed since.

## The advisory

[RUSTSEC-2026-0543](https://github.com/rustsec/advisory-db/blob/main/crates/chrono/RUSTSEC-2026-0543.md), dated 2026-09-14, is `informational = "unmaintained"`: "The chrono crate is unmaintained; all versions are affected", with `patched = []`. It recommends exactly two alternatives: [`jiff`](https://crates.io/crates/jiff) and [`time`](https://crates.io/crates/time). It names no fork.

Its URL is [chrono#1768, "Soft-deprecating chrono and chrono-tz"](https://github.com/chronotope/chrono/issues/1768), opened by maintainer djc in January 2026. From that thread:

- djc: "with jiff there is now an alternative I feel comfortable recommending", and on 2026-12-01: "For all intents and purposes, I think jiff is the state of the art in Rust datetime libraries."
- The advisory was held back "until after the jiff 1.0 release so as to minimize the number of ecosystem transitions" (2026-09-15). jiff 1.0.0 shipped 2026-11-15.
- `chrono-tz` will no longer get time zone database updates (2026-08-02).
- djc declined a handover to a volunteer without "sufficient standing in the crates.io ecosystem", and declined adding `jiff` conversions to `chrono`; a third party published [`jiff-chrono-conversions`](https://crates.io/crates/jiff-chrono-conversions) instead.

`chrono`'s last release is 0.4.45 (2026-06-04, per the [crates.io API](https://crates.io/api/v1/crates/chrono)) and its last commit on `main` is 2026-08-02.

## Comparison

| Need | `chrono` 0.4.45 (today) | `jiff` 1.1 | `time` 0.3.55 | `sad-chrono` (fork) |
|---|---|---|---|---|
| Advisory | RUSTSEC-2026-0543, unmaintained, no patch | Recommended | Recommended | Not mentioned |
| Releases | Last 2026-06-04; last commit 2026-08-02 | 83 versions since 2024-02; 1.0.0 on 2026-11-15, 1.1.0 on 2026-12-01; "an indefinite commitment to 1.x.y" | 135 versions; last 2026-08-01; still 0.x | 6 versions, all 2026-11-18 to 2026-11-23; repo created 2026-11-18 |
| Maintainers | djc, stepping away | BurntSushi, effectively sole (721 commits; next is 7) | jhpratt, effectively sole (1,253 commits; next is 26) | Two crates.io owners ("Sadco Security Team"); 1 GitHub star, 2 reverse dependencies |
| MSRV | 1.62 | 1.85 (`jiff-sqlx` 1.0 needs 1.94) | 1.88 | 0.5: 1.85; 0.4 line: 1.62 |
| `sqlx` support | Native `chrono` feature, 0.8 and 0.9 | No `sqlx` feature in 0.8.6 or 0.9.1. Companion [`jiff-sqlx`](https://docs.rs/jiff-sqlx): 0.1.x for `sqlx` 0.8 + `jiff` 0.2; 1.0 for `sqlx` 0.9 + `jiff` 1.x. Wrapper types (`jiff_sqlx::Date`, `Timestamp`), not impls on `jiff`'s own types | Native `time` feature, 0.8 and 0.9 (`Date`, `OffsetDateTime`, `PrimitiveDateTime`, `Time`; not `UtcDateTime`) | `sqlx`'s `chrono` feature only sees upstream `chrono`; works only by vendoring the 0.4 line as `[patch.crates-io] chrono` |
| SQLite `NaiveDate` TEXT | `2026-01-05` | `2026-01-05`, identical | `2026-01-05`, identical | Identical (same code) |
| SQLite `DateTime<Utc>` TEXT | `2025-12-02T09:31:00.120+00:00`: `+00:00`, 0, 3, 6 or 9 fraction digits | `2025-12-02T09:31:00.12Z`: `Z`, fewest fraction digits. Not byte-identical; reads `chrono`'s text back exactly | `2025-12-02T09:31:00.12Z` (`OffsetDateTime`, RFC 3339). Not byte-identical; reads `chrono`'s text back exactly | Identical (same code) |
| `serde` | Date `"2026-01-05"`; timestamp `"…T09:31:00.120Z"` | Date `"2026-01-05"`; timestamp `"…T09:31:00.12Z"`; optional `serde` feature | Date `"2026-01-05"` only with `serde-human-readable` (else a `[year, ordinal]` tuple); `OffsetDateTime` default is `"2025-12-02 09:31:00.12 +00:00:00"`, RFC 3339 only via `#[serde(with = "time::serde::rfc3339")]` | Identical |
| ICU4X | Hand-converted in `lib-locale` (`Date::try_new_iso(y, m, d)`, `Time::try_new`) | [`jiff-icu`](https://docs.rs/jiff-icu) 1.0.1 (`icu_calendar` ^2.2, matches our 2.3): `Date`→`Date<Iso>` and `Time`→`icu::Time` infallible, reverse fallible, plus weekday, offset and time zone | No bridge crate found; hand-convert as today | As `chrono` |
| Add months, clamped | `checked_add_months(Months::new(n))` | `date.checked_add(n.months())`; 31 Jan + 1 month = 28 Feb (probe) | None: hand-roll with `replace_month` and `Month::length` | As `chrono` |
| Monday week start | `weekday().num_days_from_monday()` | `weekday().to_monday_zero_offset()` | `weekday().number_days_from_monday()` | As `chrono` |
| Day difference | `(a - b).num_days()` | `(a - b).get_days()` or `a.until(b)` | `(a - b).whole_days()` | As `chrono` |
| First and last of month | Hand-built (`from_ymd_opt(y, m, 1)`, next month minus a day) | `first_of_month()`, `last_of_month()`, `days_in_month()` built in | `replace_day(1)`, `replace_day(month.length(year))` | As `chrono` |
| `fake` 4.4 (and 5.1) | `chrono`, `chrono-tz` features | No feature; build values from faked integers or a `Dummy` impl on our own type | `time` feature (already on in `Cargo.toml`) | Not supported (`fake` names upstream `chrono`) |

The workspace pins Rust 1.98 in `mise.toml`, so every MSRV above is met.

## Findings worth weighing

**SQLite formats.** Dates (`NaiveDate`, most of our 170 uses) are byte-identical in all three: `YYYY-MM-DD` from `chrono`'s `%F`, `time`'s `[year]-[month]-[day]` and `jiff`'s `Display` (source: `sqlx-sqlite` [`types/chrono.rs`](https://docs.rs/crate/sqlx-sqlite/0.8.6/source/src/types/chrono.rs) and [`types/time.rs`](https://docs.rs/crate/sqlx-sqlite/0.8.6/source/src/types/time.rs); `jiff-sqlx` [`sqlite.rs`](https://docs.rs/crate/jiff-sqlx/1.0.0/source/src/sqlite.rs)). UTC timestamps are not: `chrono` encodes with `to_rfc3339_opts(SecondsFormat::AutoSi, false)`, so `+00:00` and 3, 6 or 9 fraction digits, while `time` and `jiff` both write `Z` and trim trailing zeros. Both successors decode every form `chrono` wrote, so no data migration is needed to read old rows; new rows would differ in text. Our schema already mixes forms: the `created_on`/`updated_on` defaults are `strftime('%Y-%m-%dT%H:%M:%fZ','now')` (`Z`, 3 digits), unlike what `chrono` binds. Any SQL that compares or sorts timestamp TEXT is therefore already format-sensitive, and a successor's form (`Z`) matches the defaults better than `chrono`'s does.

**`jiff` pulls a `sqlx` upgrade with it.** `jiff-sqlx` 1.0 requires `sqlx` ^0.9 and `jiff` ^1.0; the only `sqlx` 0.8 bridge is `jiff-sqlx` 0.1.1 on `jiff` 0.2, which is now pre-1.0 and would mean a second move later. `sqlx-sqlite` 0.9.1 accepts `libsqlite3-sys` `>=0.30.1, <0.41.0`, so the same upgrade would also clear the `deny.toml` ignore of RUSTSEC-2026-0459 (whose reason says it needs a `sqlx` upgrade). `jiff-sqlx`'s types are wrappers, so query structs and `sqlx` macro type overrides name `jiff_sqlx::Date` and convert, unlike `chrono` and `time`, whose own types implement `sqlx`'s traits. Its docs say upstreaming into `sqlx` "may be prudent" in future; no `sqlx` release has a `jiff` feature today.

**`time` is native to `sqlx` but thin on calendar arithmetic.** It has no month addition at all, so `lib-bills`' `checked_add_months` schedule and the TUI fixtures' month steps would be hand-written, along with first and last of month. Its `serde` defaults are not ISO or RFC 3339 and need feature flags and per-field attributes to keep today's wire format. It has no ICU4X bridge, but neither does `chrono` today.

**ICU4X.** `jiff-icu` would replace `lib-locale`'s hand conversions in `format/date.rs` and `format/time.rs` with `ConvertFrom`. `format/time.rs`' special case for `chrono`'s leap second (second 59 with nanoseconds ≥ 1e9) disappears with either successor, since neither represents a leap second. `format/input.rs` builds dates from parts (`from_ymd_opt`) and steps by `Duration`, which all three support.

**The forks are not yet a maintained `chrono`.** [`sad-chrono`](https://github.com/sadco-io/sad-chrono) forked after 0.4.45 two weeks ago; its 0.5 line is "chrono 0.4's API with current dependencies" and its 0.4 line takes security fixes only. Its README warns that a `package = "sad-chrono"` rename gives distinct types that `sqlx`'s `chrono` feature rejects, and that `[patch.crates-io]` only works by vendoring a 0.4 tag with its package name changed to `chrono`. That route would replace `chrono` for `gpui-component` and `fake` too, which nothing else can, but it trades one unknown maintainer for another with two weeks of history and no ecosystem standing, which is exactly what djc declined to hand over to. [`ironchrono`](https://crates.io/crates/ironchrono) has one release and 9 downloads. Neither is named by the advisory.

**`fake`.** Neither `fake` 4.4 nor 5.1 has a `jiff` feature. With `jiff`, test data comes from faked integers (days from an epoch, a year range) turned into dates, or a `Dummy` impl on a `lib-core` seam type; `time` keeps `fake`'s feature.

**What stays regardless.** `gpui-component` 0.5.1 and `fake`'s `chrono-tz` keep `chrono` in `Cargo.lock` whatever we pick (map #1610's Notes), so the RUSTSEC-2026-0543 ignore outlives any move of our own code.

## What this means for the decision (#1617)

- The advisory and `chrono`'s own maintainer both point to `jiff` first; `time` is the other named option; no fork is endorsed, and the forks are days old.
- `jiff` meets every need except `fake` natively, and gives the closest fit for `budget_period.rs` and `lib-bills` (clamped month addition, first and last of month) and an off-the-shelf ICU4X bridge. Its cost is `jiff-sqlx`'s wrapper types and a `sqlx` 0.9 upgrade first, which also clears another advisory ignore.
- `time` keeps native `sqlx` and `fake` support on `sqlx` 0.8, but needs hand-written month arithmetic and `serde` configuration to match today's wire format, and is still 0.x with one maintainer.
- Either successor reads every stored value as is; only newly written UTC timestamps change text form (`Z`, trimmed fraction), and dates do not change at all. Whether to normalise old rows is a choice, not a requirement.
- Every option has one dominant maintainer; `jiff` is the only one with a 1.0 stability promise.

## Sources

- RustSec: [RUSTSEC-2026-0543](https://github.com/rustsec/advisory-db/blob/main/crates/chrono/RUSTSEC-2026-0543.md)
- chrono: [issue #1768](https://github.com/chronotope/chrono/issues/1768), [crates.io](https://crates.io/crates/chrono), [repository](https://github.com/chronotope/chrono)
- jiff: [crates.io](https://crates.io/crates/jiff), [CHANGELOG](https://github.com/BurntSushi/jiff/blob/master/CHANGELOG.md) (1.0.0 and 1.1.0 entries), [`civil::Date` docs](https://docs.rs/jiff/1.1.0/jiff/civil/struct.Date.html)
- jiff-sqlx: [docs](https://docs.rs/jiff-sqlx/1.0.0/jiff_sqlx/), [crates.io versions and dependencies](https://crates.io/crates/jiff-sqlx/versions)
- jiff-icu: [docs](https://docs.rs/jiff-icu/1.0.1/jiff_icu/)
- time: [crates.io](https://crates.io/crates/time), [`Date` docs](https://docs.rs/time/0.3.55/time/struct.Date.html), [`time::serde`](https://docs.rs/time/0.3.55/time/serde/index.html)
- sqlx: [`sqlx` 0.9.1 features](https://docs.rs/crate/sqlx/0.9.1/features), [`sqlx-sqlite` 0.8.6 `chrono.rs`](https://docs.rs/crate/sqlx-sqlite/0.8.6/source/src/types/chrono.rs), [`time.rs`](https://docs.rs/crate/sqlx-sqlite/0.8.6/source/src/types/time.rs)
- fake: [crates.io](https://crates.io/crates/fake) (4.4.0 and 5.1.0 dependencies)
- Forks: [sad-chrono README](https://github.com/sadco-io/sad-chrono/blob/HEAD/README.md), [ironchrono](https://crates.io/crates/ironchrono)
- Local: `crates/libs/lib-locale/src/format/{date,input,time}.rs`, `crates/libs/lib-core/src/budget_period.rs`, `crates/libs/lib-bills/src/lib.rs`, root `Cargo.toml` (`chrono`, `fake`, `sqlx` features), `deny.toml`, `mise.toml`, the `created_on` defaults in `crates/libs/lib-database/migrations/client/`
