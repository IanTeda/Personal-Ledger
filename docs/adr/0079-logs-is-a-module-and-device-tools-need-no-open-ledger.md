# Logs is a module, and device tools need no open Ledger

Settings › Logs's Presenters, its `LogLine` and its `TracingLog` port live in `lib-settings`, the Settings frame's module, and every Assistant tool reads a Ledger: [ADR-0069](0069-assistant-tools-live-in-each-domains-feature-crate-and-lib-mcp-holds-only-the-transport.md) has each domain declare its tools, and `lib_database::AssistantTools`, the one toolbox, refuses every call with no Ledger open. Letting an Assistant read the device's log, to help diagnose a failure, fits neither: the log belongs to the device, not to a Ledger or to the Settings frame. Decided in the grilling of [CORE: an AI assistant can read the device's log](https://github.com/IanTeda/Personal-Ledger/issues/1964).

## Decision

- **`lib-logs` is a feature crate for the device's log**, as `lib-prices` is for Price Sources. It takes from `lib-settings` the Logs page's Presenter, the Clear logs Dialog's Presenter, `LogLine`, `LogsLevel`, their keymap entries and the `logs-` Messages, and declares its read port, which is `Send + Sync` so a tool can read it off the UI thread. It depends only on `lib-core`, `lib-viper`, `lib-locale` and `lib-toast`, and joins `FEATURE_CRATES`.
- **The Desktop is the adapter.** Its `CaptureLog` answers `lib-logs`' port over `lib-tracing`'s `LogBuffer`; `lib-tracing` depends on no feature crate, so the Sync Server and `lib-config` compile no Presenter. When the TUI captures a log, the adapter moves to a shared adapter crate, as `lib-prices-fetch` is for `lib-prices`.
- **`lib-settings` keeps the frame only:** `SettingsPage::Logs` stays a page the frame lists, and the Desktop hosts the page from `lib-logs`, as it hosts the Units page from `lib-units`.
- **`lib-logs` declares one Assistant tool, `read_log`,** in its `assistant.rs` (ADR-0069's rule): the newest `limit` entries (default 200, at most the capture's 1000) at `level` or more serious (`error`, `warn`, `info` or `debug`, default `info`), oldest first, each with its local time, level, target, message and fields, unfiltered.
- **Device tools sit beside the Ledger's.** A Client hands `lib-mcp` a device toolbox beside `lib_database::AssistantTools`. A device tool answers with no Ledger open, touches no Ledger's Last used, and is gated by a device setting kept with the Assistant, never by a Ledger's Assistant Permission.
- **Log Access gates `read_log`:** `log_access` in the Assistant's `[AI-Assistant-<slug>]` section of `personal-ledger.conf`, off by default, set on the AI assistants page. With it off, `read_log` is left out of that Assistant's tool list, as an Off domain's tools are.
- **Desktop only for now.** The TUI captures no log, so it hands `lib-mcp` no device toolbox and shows no Log Access: the AI assistants page's Presenters are given the device domains their Client serves, read once from that toolbox as the Ledger domains are, and with no `logs` among them show no Log access row and no `· log`, and ignore the Log Access events. The keymap stays one for both Clients, so the TUI lists `:assistants log` not yet built (#1983).

## Considered Options

- **Put the Logs module and `read_log` in `lib-tracing`.** Rejected: `lib-tracing` is the adapter every bin and `lib-config` depend on, and no feature crate may; Presenters, Messages and tool schemas there would mix the layers and pull the VIPER and Locale crates into the Sync Server.
- **`lib-tracing` answers the port.** Rejected: it pulls `lib-viper` and `lib-locale` into `lib-config`.
- **A port crate under both.** Rejected: a new crate with one user.
- **Keep the Logs module in `lib-settings` and add `read_log` there.** Rejected: `lib-settings` is the Settings frame, and its `TracingLog` is `Rc`-bound to the UI thread; the log is a domain of its own.
- **Gate `read_log` per Ledger, as a Logs pseudo-domain on Settings › Permissions.** Rejected: the log is device data, and a Ledger failing to open is when it is most wanted.
- **One device-wide switch for every Assistant.** Rejected: access is given per Assistant everywhere else.
- **Send only our own crates' lines, or redact library lines.** Rejected: [ADR-0047](0047-interactors-log-ledger-changes-and-presenters-never-log.md) keeps our lines free of names and amounts, the person turns Log Access on deliberately, and library lines often explain a failure. The AI assistants page says what the log can hold.

## Consequences

- `lib-settings`' `log.rs`, `presenter/logs.rs`, `presenter/clear_logs.rs` and `TracingLog` move out; `lib-settings` no longer depends on `lib-tracing`.
- `deny.toml` and `viper_dependencies.rs` learn `lib_logs`: only the two Clients and `lib_commands` may depend on it.
- `lib-mcp`'s tool list and call routing grow a second toolbox, and its "with no Ledger open, every tool says so" holds for Ledger tools only.
- CLAUDE.md's workspace layout and `docs/settings.md`'s AI assistants and Logs sections change with the build.
