# AI assistants (development)

End-user documentation: [Settings › AI assistants](../settings.md#ai-assistants).

## Overview

Assistant Access lets an AI assistant read, and where a domain allows change, the open Ledger through an MCP server that either Client, the Desktop or the TUI, runs on loopback. The decisions are ADR-0067 to ADR-0076; ADR-0076 supersedes ADR-0067's file and amends ADR-0070's per-device access. ADR-0079 adds the device's tools, which read the device rather than a Ledger.

## Crates

- `lib-assistant` is the feature crate: the page's Presenter, the Add, Edit and Revoke assistant and Rotate token Dialogs' Presenters, their Interactors, token hashing and the Permissions page's Presenter, and the ports `AssistantsFile`, `AssistantPermissions`, `PermissionReader`, `TokenMint`, `AssistantServer` and `AssistantDomains` (ADR-0071, ADR-0076). There is no Edit assistant: the name is fixed, and the levels and Approve changes are the Ledger's.
- `lib-mcp` is an adapter crate and the Assistant host both Clients share: rmcp on axum, the bearer and Origin checks, the access filter per request (the rule itself is `Access::allows`, on the Entity), the approval round trip and the server's lifecycle; the device ports over `lib-config` and the OS random source (`ConfAssistantsFile`, `OsTokenMint`, `ConfSwitch`, `ToolDomains`); and `AssistantHosting`, which builds the page's `AssistantPorts` from a Client's clipboard. It holds no rule, and its server never reads the configuration files: `lib-assistant` hands it the served assistants through `set_assistants`, and it reads the Open Ledger's Assistant Permission afresh on each request through `PermissionReader`. Each Client keeps only its clipboard, and the bound `AssistantTools` beside the hosting, handed to it as an `Arc<dyn AssistantToolbox>`.
- `lib-config` owns the device's Assistants (ADR-0076): `assistant_sections.rs` reads each `[AI-Assistant-<slug>]` section of every configuration file layer, strictly (an unknown or repeated key, a stray line or a missing key refuses that file's Assistants, naming the line), merging by name key with a higher layer replacing the whole section and each Assistant keeping its source file for the Override tag. The Unix ownership check (owner or group, no access for others, no symlink, opened `O_NOFOLLOW` and checked through the handle) runs on the user's file on every read and on every other file that holds an Assistant; a file that fails gives no Assistants and is reported with its path and `chmod`, never repaired. Environment variables can't define an Assistant. `ConfigWriter` (`writer.rs`) adds, replaces a token hash and removes a section in the user's file, creating a new file `0600` and its folder `0700` and keeping an existing file's mode. `lib-mcp`'s `ConfAssistantsFile` answers `AssistantsFile` over it, refusing Rotate token and Revoke for an Override.
- `lib-database` keeps the Permissions (ADR-0076): the Client Ledger tables `assistant_permissions` and `assistant_permission_levels` (one `create_<table>_table.sql` each), `adapter/assistant_permissions.rs` holding the rows in memory and writing through the shared writer (a write replaces a Permission whole, levels included; a use writes only `last_used`, outside History), and `ports/assistant_permissions.rs` answering `AssistantPermissions` over the store by name key. `AssistantTools` answers `PermissionReader` for the server over its read-only pool.
- `lib-viper` holds `AssistantTool` and the `AssistantToolbox` trait, which `lib-mcp` reaches the tools through, and the narrower `DeviceToolbox` (`tools` and `call`, no Ledger and no `preview`) with `DeviceTools<P>`, which binds a feature crate's device tools to the ports they read.
- `lib-database` binds the tools: `AssistantTools` implements `AssistantToolbox`.
- `lib-logs` declares the one device tool, `read_log`, in its `assistant.rs`, over `LogReads` (its `TracingLog` capture and the Clock its times are read through). The Desktop builds a `DeviceTools` over `lib-tracing`'s `CaptureLog` (`assistant::device_tools`) and hands it to `AssistantHosting::device` beside `AssistantTools`; the TUI captures no log and hands none.
- `viper_dependencies.rs` and `deny.toml` enforce the dependency rules: no feature crate names `rmcp`, `axum` or `tokio`, and only the bins depend on `lib-assistant` or `lib-mcp`.

## Permissions

An Assistant is who it is (name, token hash, created: device Configuration) and what it may do (an Assistant Permission: a level per domain, Approve changes and Last used: Ledger data that syncs). A name matches by `name_key`, trimmed and case-folded, so a Permission follows the name across devices and across a Revoke and re-Add. Deny by default: an Assistant with no Permission on the Open Ledger has every domain Off, lists no tools, its `initialize` instructions name the reason and every call answers with it; a Permission with a domain Off gives that domain's tools as unknown. The server sends each use to the Client, which writes `last_used` at most once a day through `record_use`. The Permissions page is `presenter/permissions_page.rs`: its list is the device's Assistants plus every Permission whose name the device doesn't know, tagged not on this device, and each change is one port write the Client's input commits as one History entry. A device file that won't read lists the Ledger's Permissions alone. Both Clients host both pages.

## Device tools

A device tool reads the device, not a Ledger (ADR-0079). `lib-mcp` lists the device's tools after the Ledger's and routes a call to the `DeviceToolbox` before it reads any Permission, so a device tool answers with no Ledger open and whatever the Open Ledger's Permission says. Each is gated by a device setting kept with the Assistant instead: `lib-assistant`'s `ServedAssistant` carries a `DeviceAccess`, and `DeviceAccess::sees` matches a tool's `domain` to its setting (`logs` to Log Access). A tool it doesn't see is unlisted and a call is answered as an unknown tool. `SetLogAccess` hands the server the Assistants afresh, so a change applies from the next request. A device call takes no snapshot slot, and it is no use of the Ledger: the bearer check sends a request's use once it is answered, unless the handler marked it a device call, so it never dates Last used.

## Rotating a token

`RotateToken` mints a new `plk_` token through `TokenMint` and replaces only the entry's `token_sha256`, keeping the name, `created`, access, `approve` and `last_used`; `token_sha256` stays required, so there is no tokenless entry (#1793). The Interactor hands the server the Assistants afresh on success, as Add, Edit, Revoke and `StartServer` do, so no Presenter does and any caller leaves the server current. `lib-mcp`'s served map is keyed by the hash, so the old hash dropping out cancels its requests in flight and refuses it from then on, with the server on or off. An approval's `requestState` is signed against the token's hash as well as the Assistant (ADR-0073), so a rotation voids the Assistant's open approvals. The Info Toast and the one `info` line name the Assistant, the line by its id only, never the token.

## The detail pane

At X-Large the page docks a detail pane (DESKTOP-148), following Units': the Desktop's `cued` turns `PageCue::Framed` into `AssistantsPageEvent::SetDocked`, which the Presenter takes only as a change, and `assistants_pane.rs` builds `AssistantsPageViewModel::pane` (`AssistantsPane`, `None` undocked) from the selected Assistant: ASSISTANT, ACCESS and ACTIVITY, or with none SERVER and Add. Its buttons send `EditRow` and `RevokeRow`, the events the row menu's `MenuAction`s run. The Desktop draws it in `assistant/view/page/pane.rs`; the TUI ignores it.

Every Success and Info outcome lands through the page Presenter's `land`: a Toast undocked, an ACTIVITY line docked. So the Dialogs raise no Success or Info Toast themselves; each closes with its `AssistantsOutcome`, and the page words it on `DialogClosed`, taking a revoked Assistant's name from the list it read before. Edit assistant's **Revoke assistant…** (`AssistantFormEvent::Revoke`) closes Edit unsaved with `AssistantChange::RevokeAsked`, which lands nothing: the page opens Revoke assistant on that id instead, as `RevokeRow` does, so the Dialog-to-Dialog hand-off stays in `lib-assistant` and each Client's Dialog host only swaps the hosted Dialog. Errors still toast from wherever they arise (ADR-0027).

## The snapshot

A read tool never touches `LedgerPorts`, whose stores are `Rc` and live on the main thread (ADR-0068). For each request, inside one `spawn_blocking`, `lib-database` opens a read-only connection on the open Ledger's path, loads the rows of the domains that have tools through each adapter's existing `read`, builds the same in-memory stores and runs the handler over each crate's existing read ports. Only the JSON result leaves the thread. At most four calls hold a snapshot at once, and one that waits 10 seconds is refused as `Busy`.

## The write path

A write tool wraps an Interactor a Dialog already runs (ADR-0072), one change per call, and never deletes (ADR-0072).

- **Approval.** On Ask each time, `lib-mcp` asks the Assistant's client through MCP form elicitation, naming the change and the open Ledger (ADR-0073). The question comes from a dry run, `AssistantToolbox::preview`: `lib-database` runs the write tool's own handler over a read-only load of the Ledger and never commits it. A dry run that is refused answers with the refusal, and one that changes nothing asks nothing. An approval lasts 10 minutes, is used once and is voided when the server restarts. A client that can't elicit is refused with a message to set Don't ask.
- **Running.** An approved call goes to the Client over a channel and runs on the main thread, through the Interactor on `LedgerPorts`' stores, as one input with one commit (ADR-0074). It waits 30 seconds for the reply, and runs only on the Ledger the approval names. In the Desktop it goes through `input.rs`' `send`.
- **History.** The change is one History entry named for its Assistant, with an Info Toast (ADR-0075).

## Adding a tool

1. In the domain's feature crate, add the tool to `assistant.rs`: a name, description, input and output types deriving `serde` and `schemars::JsonSchema`, and a handler over the crate's own ports, returned as an `AssistantTool` with its `ToolAccess`. The file stays transport-free (ADR-0069).
2. A write tool wraps an existing Interactor, merges only the fields sent and returns the row with `changed` (ADR-0072).
3. Bind it in `lib-database`'s `AssistantTools`: a read tool to the snapshot, a write tool to `LedgerPorts`.
4. Add the tool to the registry test's list, and to the tool table in `docs/settings.md`. Read & write turns on for the domain by itself once it has a write tool.
5. Follow ADR-0069's wire format: amounts as signed decimal strings with their Unit code, dates as ISO `YYYY-MM-DD`, references as `RowID`s the read tools hand out.

## Tests

The registry test holds the tool list. `lib-database`'s snapshot tests check the snapshot over `seed::sample_ledger` matches `FakeStores::sample`, and `lib-mcp` has transport tests over the bearer, access filter, approval, the busy limit and the device tools' Log Access gate. `lib-logs`' `assistant.rs` tests `read_log`'s level, limit and entry shape.
