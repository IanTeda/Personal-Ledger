# Assistant Access is lib-assistant and lib-mcp, and lib-database binds the Assistant Tools

[ADR-0068](0068-the-mcp-server-follows-its-clients-open-ledger-through-its-own-read-only-pool.md) gave the MCP server its own read-only pool, [ADR-0069](0069-assistant-tools-live-in-each-domains-feature-crate-and-lib-mcp-holds-only-the-transport.md) put each domain's Assistant Tools in its feature crate's `assistant.rs`, and [ADR-0070](0070-an-assistants-access-is-set-per-domain.md) set an Assistant's access per domain. This ADR settles the crates that carry them and who answers the tools' read ports. Decided in the grilling of [the feature and adapter crates' shape](https://github.com/IanTeda/Personal-Ledger/issues/1742) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **Two crates.** `lib-assistant` is the feature crate: the AI assistants page's Presenter, the Add, Edit and Revoke assistant Dialogs' Presenters, their Interactors, token hashing (SHA-256, pure) and its ports. It is named after the domain term, like each domain's `assistant.rs`. `lib-mcp` is an adapter crate: rmcp on axum, the bearer and Origin checks, per-request filtering by an Assistant's access, and the server's lifecycle. It holds no Presenter and no rule.
- **`lib-assistant`'s ports and who answers them:**

  | Port | What it does | Answered by |
  | --- | --- | --- |
  | `AssistantsFile` | Reads and writes `assistants.conf`: each Assistant's name, token hash, access per domain and when it was added | Each bin, as a thin shim over `lib-config`'s assistants file (as `DeviceFile` is answered over `ConfigWriter`) |
  | `TokenMint` | Makes a new `plk_` token | The bin, over the OS random source; tests use a fixed one |
  | `AssistantServer` | Start, stop, status (Off, On, Not running with a reason), and `set_assistants` (each hash with its access) | `lib-mcp` |
  | `AssistantDomains` | The domains with Assistant Tools and whether each has a write tool | The bound tool list below, which the bin hands over |

- **`lib-config` owns `assistants.conf`, and the bins answer `AssistantsFile`.** `lib-config` holds the whole file format (section, key names, how a domain's access is spelled, the date format), the 0700 folder, the 0o600 create-new-and-rename writer and the Unix owner and mode check (ADR-0067). It exposes its own plain record (id, name, token hash, created, last used, and per domain key its own access enum, a missing key being Off) and refuses an unknown or garbled value when it reads the file. A domain key is a string there, since `lib-config` can't name `lib-assistant`'s domains. Each bin implements `AssistantsFile` over it, mapping types only, as `bin-desktop/src/settings/device.rs` answers `DeviceFile`. Decided in [how lib-config answers the AssistantsFile port](https://github.com/IanTeda/Personal-Ledger/issues/1764).
- **An adapter crate that isn't built only by the Clients never depends on a feature crate.** It exposes its own types and the bin implements the feature crate's port over them. `lib-config` is built by the Sync Server and `lib-database` too, so depending on `lib-assistant` would compile a feature crate into the Sync Server; `lib-price-feed`, built only by the Clients, may depend on `lib-units` (ADR-0062).
- **`lib-mcp` never reads `assistants.conf`.** `lib-assistant` calls `set_assistants` after every start, Add, Edit and Revoke, and `lib-mcp` holds that list behind a lock and checks each request against it. Revoke ends the Assistant's open streams at once (ADR-0068).
- **`lib-database` answers the tools' read ports, through a per-request snapshot.** For each request, inside one `spawn_blocking`, `lib-database` opens a read-only connection on the path the Client handed the server (ADR-0068), loads the rows of the domains that have tools through each adapter's existing `read`, builds the same in-memory stores, and answers each domain crate's **existing** read ports. The tool's handler runs there, and only its JSON result leaves the thread, so the `Rc` stores never cross threads. No new read port traits; SQL and the `.sqlx` cache stay in `lib-database`.
- **One tool list.** The transport-free descriptor type (`AssistantTool`: name, description, its domain's key, `ToolAccess::{Read, Write}`, input and output schema, handler) lives in `lib-viper`. Each `assistant.rs` returns descriptors generic over its own read ports; `lib-database` binds them to the snapshot and erases them into one list. The bin hands that list to `lib-mcp` (to serve and filter `tools/list` and calls) and to `lib-assistant` (as `AssistantDomains`), so the page's domain list and its dimmed Read & write never drift from what the server serves.
- **Hosting.** The Desktop hosts the page as a Settings `ModulePage<P>` and its Dialogs from `assistant/`. The TUI hosts the same Presenters in place of the wireframe in `view/settings/ai_assistants.rs`. Each bin builds `lib-mcp` on its tokio runtime and holds it beside `LedgerPorts`, not inside it, as it holds `lib-price-feed`, and tells it the open Ledger's path (or none) on each open or close, and the Clock.
- **Dependency rules.** `lib_assistant` joins `viper_dependencies.rs`' `FEATURE_CRATES`, and `lib_mcp` its `ADAPTER_CRATES`. `lib_mcp` may depend on `lib-core`, `lib-viper` and its transport crates only: no feature crate, not `lib-database`. Only the two bins may depend on either. `deny.toml` lets only `lib_mcp` wrap `rmcp` (and `axum` beside `bin_sync_server`), keeps `rmcp`, `axum` and `tokio` out of every feature crate (ADR-0069), and allows `reqwest` in `lib_mcp` as a dev-dependency only, as in `bin_sync_server`.
- **Read-only first.** `ToolAccess::Write` exists so the shape doesn't rule out writing, but how a write reaches the Ledger is [its own ticket](https://github.com/IanTeda/Personal-Ledger/issues/1746); the snapshot is read-only.

## Testing

Unit tests alone don't reach the transport: the bearer and Origin checks, `tools/list` filtered per Assistant per domain, Revoke, `AddrInUse` and the no-Ledger tool error live there. So Assistant Access is tested in layers:

1. **Unit:** `lib-assistant`'s Presenters and Interactors over fake ports; each `assistant.rs` handler over `FakeStores::sample` (paging, ranges too long, figures agreeing with the domain rules).
2. **Contract:** `lib_assistant::contract`, behind a `test-support` feature, checks the `AssistantsFile` port's behaviour (round trip, Add, Edit, Revoke, an empty file, the `last_used` update) over the fake and over each bin's shim. The file itself is `lib-config`'s own unit tests, Unix-gated where they must be: the 0700 folder and 0o600 file, the create-new-and-rename writer, and the refusal of a loosened folder or file naming the `chmod` fix. A fake has no modes, so these can't be in the contract.
3. **`lib-database` (`sqlx::test`):** the snapshot over `seed::sample_ledger` matches `FakeStores::sample`, and the read-only connection reads while the writer holds a write.
4. **End to end, in `lib-mcp`:** a real listener on port 0, driven by `reqwest` JSON-RPC posts over a sample Ledger file: 401, a refused Origin, a filtered `tools/list`, a real `tools/call`, Revoke cutting an Assistant off, and the registry checked against `docs/settings.md` (ADR-0069). It follows `bin-sync-server`'s `auth_flow.rs`.
5. **UI:** the Desktop's `ai_assistants_keyboard.rs` and `ai_assistants_mouse.rs` over a fake `AssistantServer`, so no UI test binds a socket; the TUI's page tests likewise.
6. **By hand:** connecting Claude Code (`claude mcp add`) and Claude Desktop (through `mcp-remote`) is a checklist in the build ticket and at the parent's close, not automated, since it needs those apps and a Node bridge.

## Considered Options

- **The page's Presenters in `lib-mcp`.** Rejected: an adapter crate holds no rule, and the page's tests would compile rmcp, axum and tokio.
- **The Presenters in each Client.** Rejected: two copies of the same rules that drift.
- **The Presenters in `lib-settings`.** Rejected: only the Desktop may depend on it until the TUI's redesign (#805), and an Assistant's access per domain is domain language, not a device setting.
- **`lib-mcp` holding its own SQL for the tools.** Rejected: duplicate queries, a second `.sqlx` cache, and figures that could disagree with the screen.
- **New `Send` read ports for the tools.** Rejected: a per-request snapshot on one thread lets the crates' existing read ports serve, and loading a personal Ledger per request is cheap enough; a cache can come later.
- **`lib-mcp` reading `assistants.conf` itself.** Rejected: two readers of one file, and a Revoke would wait on a file watch.

## Consequences

- Each request loads the tool domains' rows afresh, so an Assistant sees every committed write without a cache to invalidate.
- `lib-viper` gains the `AssistantTool` descriptor, and a feature crate's `assistant.rs` depends on it.
- A new domain's tools reach both the server and the page by being bound in `lib-database`; the `docs/settings.md` test fails until the list there is updated too.
