# AI assistants (development)

End-user documentation: [Settings › AI assistants](../settings.md#ai-assistants).

## Overview

Assistant Access lets an AI assistant read, and where a domain allows change, the open Ledger through an MCP server that either Client, the Desktop or the TUI, runs on loopback. The decisions are ADR-0067 to ADR-0075.

## Crates

- `lib-assistant` is the feature crate: the page's Presenter, the Add, Edit and Revoke assistant and Rotate token Dialogs' Presenters, their Interactors, token hashing and the ports `AssistantsFile`, `TokenMint`, `AssistantServer` and `AssistantDomains` (ADR-0071).
- `lib-mcp` is an adapter crate and the Assistant host both Clients share: rmcp on axum, the bearer and Origin checks, the access filter per request (the rule itself is `Access::allows`, on the Entity), the approval round trip and the server's lifecycle; the device ports over `lib-config` and the OS random source (`AssistantsConfFile`, `OsTokenMint`, `ConfSwitch`, `ToolDomains`); and `AssistantHosting`, which builds the page's `AssistantPorts` from a Client's clipboard. It holds no rule, and its server never reads `assistants.conf`: `lib-assistant` hands it the served assistants through `set_assistants`. Each Client keeps only its clipboard, and the bound `AssistantTools` beside the hosting, handed to it as an `Arc<dyn AssistantToolbox>`.
- `lib-config` owns `assistants.conf` (the format, the `0700` folder, the `0600` create-new-and-rename writer and the Unix owner and mode check, ADR-0067), and `lib-mcp`'s `AssistantsConfFile` answers `AssistantsFile` over it.
- `lib-viper` holds `AssistantTool` and the `AssistantToolbox` trait, which `lib-mcp` reaches the tools through.
- `lib-database` binds the tools: `AssistantTools` implements `AssistantToolbox`.
- `viper_dependencies.rs` and `deny.toml` enforce the dependency rules: no feature crate names `rmcp`, `axum` or `tokio`, and only the bins depend on `lib-assistant` or `lib-mcp`.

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

The registry test holds the tool list. `lib-database`'s snapshot tests check the snapshot over `seed::sample_ledger` matches `FakeStores::sample`, and `lib-mcp` has transport tests over the bearer, access filter, approval and the busy limit.
