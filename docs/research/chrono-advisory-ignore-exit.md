# Research: What would end the chrono advisory ignore

**Question** (#1615, on the map #1610). `deny.toml` ignores RUSTSEC-2026-0543 ("chrono is unmaintained"). The map assumed the ignore must stay until `gpui-component` and `fake` move off `chrono`, since they keep it in `Cargo.lock`. Do their upstreams plan to move, and to what? What signal would show it happened? Would a maintained fork or a revived `chrono` end the ignore on its own? What else in the lock pulls `chrono`?

Researched on 2026-12-02 against the `concept` branch (729b506): `cargo tree` and `cargo deny` run locally on a snapshot of it, plus the upstream repositories, crates.io metadata and the RustSec advisory database. Every claim below names its source.

## Answer in brief

- **The ignore is ours to end, not upstream's.** `deny.toml` sets `unmaintained = "workspace"`, and cargo-deny only fails an unmaintained advisory when a workspace crate depends on the crate *directly*. `gpui-component`, `fake` (through `chrono-tz`) and `sqlx` are transitive dependents, so they don't trip it. The ignore is needed exactly as long as one of our own crates names `chrono` in its `Cargo.toml` (normal, dev or build).
- **Proof in the lock today:** `chrono-tz` has its own unmaintained advisory, RUSTSEC-2026-0555, it is in `Cargo.lock` (through `fake`), and `deny.toml` doesn't ignore it, yet `cargo deny check advisories` passes. Only `chrono` fails when its ignore is removed.
- **The trigger:** the ignore can go in the commit where the last workspace crate drops `chrono` from its manifest, i.e. the end of the map's migration. cargo-deny will say so itself: the unused ignore then raises an `advisory-not-detected` warning.
- **Upstreams:** `gpui-component` already moved to `jiff` (0.11.0, 2026-11-23), but 0.11 runs on `gpui-pre`, which still depends on `chrono` until Zed's open PR lands. `fake` only pulls `chrono` because *we* turn on its optional `chrono` and `chrono-tz` features. `sqlx` keeps `chrono` as an optional feature, again ours to turn off. A fork or revival doesn't help: see below.

## Who pulls chrono, and why

`cargo tree -i chrono -e normal,dev,build --depth 1 --target all` on `concept` lists 32 direct dependents of `chrono` 0.4.45.

**Workspace crates (26), all through the root `Cargo.toml`'s `chrono = { version = "0.4.42", features = ["serde", "clock"] }`:** `bin_desktop`, `bin_sync_server`, `bin_tui`, `lib_account_deletion`, `lib_accounts`, `lib_bill_payments`, `lib_bills`, `lib_budgets`, `lib_category_deletion`, `lib_config`, `lib_core`, `lib_dashboard`, `lib_database`, `lib_documents`, `lib_inventory`, `lib_locale`, `lib_settings`, `lib_shell`, `lib_tag_removal`, `lib_tags`, `lib_transaction_import`, `lib_transactions`, `lib_unit_deletion`, `lib_units`, and `lib_rpc` as a dev-dependency (`crates/libs/lib-rpc/Cargo.toml`). These are what cargo-deny counts.

**Third-party crates (6), all transitive from cargo-deny's point of view:**

- **`gpui-component` 0.5.1** (`bin_desktop`): a non-optional `chrono = "0.4.38"` (its `Cargo.toml` in the registry source) for the Calendar, DatePicker and TimeField (`src/time/calendar.rs`, `src/time/date_picker.rs`).
- **`fake` 4.4.0** (`lib_core`, `lib_database`, as a normal dependency, since the dev seed `seed::fake` generates rows): `chrono` and `chrono-tz` are both *optional* in `fake` (`[dependencies.chrono] optional = true`, `[dependencies.chrono-tz] optional = true`). The root `Cargo.toml` turns on `fake`'s `"chrono"` and `"chrono-tz"` features. The workspace uses them once: `fake::faker::chrono::en::DateTimeAfter` in a test in `crates/libs/lib-core/src/row_id.rs`. Nothing references `chrono_tz`, and no `Dummy` derive covers a `chrono` field.
- **`chrono-tz` 0.10.4**: only because of `fake`'s `"chrono-tz"` feature above.
- **`sqlx-core`, `sqlx-sqlite`, `sqlx-postgres` 0.8.6**: only because the root `Cargo.toml` turns on `sqlx`'s optional `"chrono"` feature.

`gpui` 0.2.2, the toolkit `bin_desktop` uses today, does not depend on `chrono` (crates.io dependency list for `gpui` 0.2.2).

## How cargo-deny decides, and why the transitive ones don't matter

- `deny.toml` (`[advisories]`): `unmaintained = "workspace"`, with the comment "Only flag unmaintained crates we depend on directly; transitive ones (mostly under gpui) are the upstream crate's to replace, and we can't act on them." `unused-ignored-advisory` isn't set, so it defaults to `warn`.
- cargo-deny's docs ([cfg.md, `unmaintained`](https://github.com/EmbarkStudios/cargo-deny/blob/main/docs/src/checks/advisories/cfg.md)): "`workspace` (default) - Unmaintained advisories will only fail if they apply to a crate which is a direct dependency of one or more workspace crates." And for `unused-ignored-advisory`: "`warn` (default) - A warning is emitted for each advisory that appears in `advisories.ignore` but which is not used in any crate."
- cargo-deny's source ([src/advisories.rs](https://github.com/EmbarkStudios/cargo-deny/blob/main/src/advisories.rs)): for a `Workspace` scope it checks whether any direct dependent of the crate is a workspace member; if none is, it `continue`s to the next crate *before* the ignore is marked as hit. So once no workspace crate depends on `chrono` directly, the ignore is never hit and cargo-deny reports it as not encountered.
- Checked locally (cargo-deny 0.20.2, advisory DB fetched 2026-12-02): `cargo deny check advisories` on `concept` gives `advisories ok`. With the RUSTSEC-2026-0543 line removed it fails on `chrono` alone, listing the 32 dependents above. RUSTSEC-2026-0555 (`chrono-tz`) never appears, though `chrono-tz` is in the lock and not ignored, which is the transitive rule at work.

So the map's note that "`chrono` stays in `Cargo.lock` whatever we do" is true, but it doesn't keep the ignore alive. It would only matter if `deny.toml` moved to `unmaintained = "all"`.

## Each upstream's plans

### gpui-component (now longbridge/gpui-kit)

- The repository was renamed: `longbridge/gpui-component` redirects to [longbridge/gpui-kit](https://github.com/longbridge/gpui-kit); the crate is still published as `gpui-component`.
- [PR #4015 "calendar: Replace chrono with jiff"](https://github.com/longbridge/gpui-kit/pull/4015), merged 2026-11-17, replaced `chrono` with `jiff` 1.0 in the Calendar, DatePicker and TimeField and removed `chrono` from every manifest in that workspace, citing RUSTSEC-2026-0543 and [chronotope/chrono#1768](https://github.com/chronotope/chrono/issues/1768). It is breaking: `Date`, `Matcher`, `CalendarState` and `TimeFieldState` take `jiff::civil::Date` / `Time`.
- Released in [v0.11.0](https://github.com/longbridge/gpui-kit/releases/tag/v0.11.0) (2026-11-23); the latest is 0.12.0 (2026-11-30), whose `crates/component/Cargo.toml` depends on `jiff = "1.0"` and not `chrono`. 0.10.0 still depended on `chrono ^0.4.38` (crates.io).
- **The catch:** since 0.6.0, `gpui-component` builds on `gpui-pre` (a published snapshot of Zed's gpui), not `gpui` 0.2.x; 0.11.0 pins `gpui-pre = "=0.3.14"`, and `gpui-pre` 0.3.14 and 0.3.15 depend on `chrono ^0.4` (non-optional, crates.io). So upgrading `gpui-component` today swaps one transitive `chrono` for another, and it is a large jump for `bin_desktop` (0.5.1 to 0.11+, `gpui` to `gpui-pre`).
- Zed's [PR #67089 "scheduler: Use SystemTime instead of chrono for Clock::utc_now"](https://github.com/zed-industries/zed/pull/67089) (open, opened 2026-11-17) removes `chrono` from `gpui` and `scheduler`, so that "`cargo tree -p gpui --target all` no longer lists `chrono`". Zed's `crates/gpui/Cargo.toml` on `main` still has `chrono = { workspace = true, default-features = true }`. A `gpui-pre` snapshot taken after that PR merges would be `chrono`-free.

### fake (cksac/fake-rs)

- `master`'s `fake/Cargo.toml` is at 5.1.0 (crates.io: 5.1.0, 2026-03-16) and keeps `chrono` and `chrono-tz` as optional dependencies, beside the optional `time` one ([fake/Cargo.toml](https://github.com/cksac/fake-rs/blob/master/fake/Cargo.toml)).
- [Issue #271 "Support for `jiff`"](https://github.com/cksac/fake-rs/issues/271) (opened 2026-05-07) is open with no comments; no issue or PR mentions RUSTSEC. The last push to the repository was 2026-09-15.
- No upstream change is needed: dropping `"chrono"` and `"chrono-tz"` from the workspace's `fake` features removes both crates from `fake`'s side of the lock, and the one `DateTimeAfter` test can generate its timestamp another way (or through `fake`'s `time` feature, or `jiff` support if #271 lands).

### sqlx (now transact-rs/sqlx)

- The repository moved: `launchbadge/sqlx` redirects to [transact-rs/sqlx](https://github.com/transact-rs/sqlx). `main` is at 0.9.1; `chrono` and `time` are both optional features.
- [Issue #4532 "remove dependency on chrono following RUSTSEC-2026-0543"](https://github.com/transact-rs/sqlx/issues/4532) was closed as not planned. The maintainer: "`chrono` is an optional feature. You don't have to use it if you don't want to," with dropping it possible "over a couple of release cycles".
- [PR #4552 "Add support for jiff types behind optional feature"](https://github.com/transact-rs/sqlx/pull/4552) (open, opened 2026-11-24, its author still polishing it) fixes [issue #3487](https://github.com/transact-rs/sqlx/issues/3487). Until then [`jiff-sqlx`](https://crates.io/crates/jiff-sqlx) is the bridge.
- So `sqlx`'s `chrono` leaves the lock when the workspace drops the `"chrono"` feature, which the map's migration does anyway (its "`sqlx` type overrides" question).

### chrono-tz

- [chronotope/chrono-tz](https://github.com/chronotope/chrono-tz) is archived, last pushed 2025-10-10, and has its own advisory, [RUSTSEC-2026-0555](https://github.com/rustsec/advisory-db/blob/main/crates/chrono-tz/RUSTSEC-2026-0555.md) (unmaintained, 2026-09-14, no patched versions). It will not move to anything; it goes away when we stop enabling `fake`'s `chrono-tz` feature.

## The advisory, and whether a fork or a revival would end it

- [RUSTSEC-2026-0543](https://github.com/rustsec/advisory-db/blob/main/crates/chrono/RUSTSEC-2026-0543.md): `package = "chrono"`, dated 2026-09-14, `informational = "unmaintained"`, `patched = []`, "all versions are affected", recommending `jiff` and `time`. It points at [chronotope/chrono#1768](https://github.com/chronotope/chrono/issues/1768).
- In #1768 (closed) the maintainer, djc, soft-deprecated `chrono` and `chrono-tz` in January 2026, said he would consider a handover only to someone with "a reasonable amount of reputation/references/standing … strictly on my discretion", confirmed he filed the advisory (after holding it until `jiff` 1.0), and on 2026-12-01 wrote that he doesn't want to pursue a continuation and that "jiff is the state of the art in Rust datetime libraries". The repository is not archived, but the last `chrono` release is 0.4.45 (2026-06-04).
- **A revived `chrono`** would end the ignore only if RustSec withdrew or amended RUSTSEC-2026-0543 (a `withdrawn` date in that file). Nothing in #1768 points that way. The signal would be a change to that advisory file, which `cargo deny` would also surface as an unused ignore.
- **A fork** doesn't end it. Forks such as [`sad-chrono`](https://crates.io/crates/sad-chrono) (created 2026-11-18, versions 0.4.46 to 0.5.2, one star) and [`ironchrono`](https://crates.io/crates/ironchrono) are new crate names. Moving our own code to one is the same work as moving to `jiff` and puts our dates on a single-maintainer crate weeks old; it doesn't touch `gpui-pre`, `fake` or `sqlx`, which name `chrono`; and a `[patch.crates-io]` swap would need a 0.4-compatible version from an unvetted source. None is a reason to keep or drop the ignore.

## Proposed trigger for the ignore's reason

Replace the reason with one naming the trigger, along the lines of:

> chrono is unmaintained and RustSec gives no safe upgrade; it stays while a workspace crate depends on chrono directly (unmaintained = "workspace" ignores the transitive ones from gpui-component, gpui-pre, fake and sqlx). Remove when the last workspace crate drops chrono from its Cargo.toml (#1610), which cargo-deny reports as an unused ignore.

How we'd notice:

- **Automatically:** with `unused-ignored-advisory` at its default `warn`, `mise run deny` and the Lint workflow's `deny` job print an `advisory-not-detected` warning for RUSTSEC-2026-0543 the moment no workspace crate names `chrono`. Setting `unused-ignored-advisory = "deny"` would make it fail instead, so no stale ignore survives; that applies to every ignore, so it's a choice for the map, not this note.
- **By hand, at any time:** `cargo tree -i chrono -e normal,dev,build --depth 1 --target all` shows no `lib_*` or `bin_*` line, or `grep -rn '^chrono' crates/*/*/Cargo.toml Cargo.toml` finds nothing.

For `chrono` to leave `Cargo.lock` altogether (not needed for the ignore, but it would also matter if the policy ever moved to `unmaintained = "all"`), all four must happen:

1. The workspace drops `chrono` (the map's migration).
2. The workspace drops `fake`'s `"chrono"` and `"chrono-tz"` features and `sqlx`'s `"chrono"` feature (ours to do, in the same migration).
3. `bin_desktop` upgrades `gpui-component` to 0.11 or later, which means moving from `gpui` 0.2 to `gpui-pre`.
4. Zed merges [zed-industries/zed#67089](https://github.com/zed-industries/zed/pull/67089) and a `gpui-pre` snapshot after it reaches a `gpui-component` release. Watch that PR; check with `cargo tree -i chrono --target all` printing "package ID specification `chrono` did not match any packages".
