# The MCP server follows its Client's open Ledger through its own read-only pool

[ADR-0034](0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) put Assistant Access on a loopback MCP server that runs only while its Client runs, on port 7421 by default. This ADR settles that server's lifecycle in a Client. Decided in the grilling of [the MCP server's lifecycle in a Client](https://github.com/IanTeda/Personal-Ledger/issues/1739) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735), on the findings of [serving MCP over loopback HTTP](https://github.com/IanTeda/Personal-Ledger/issues/1736).

## Decision

- **Off until switched on.** `personal-ledger.conf`'s `[AI-Assistants]` holds `enabled` (default `false`), which the Settings page writes (ADR-0057), and `port` (default `7421`), which is set by hand. Nothing else goes in that section. Its comment in the shipped example config says Assistants are kept in `assistants.conf`, which the Client writes, creating each token's hash itself (ADR-0067). The server always binds `127.0.0.1`; the address can't be configured.
- **Starts and stops with the switch and the Client.** Switching it on starts the server at once, and switching it off stops it. A Client that starts with it on brings it up as it starts. Quitting cancels the server's `CancellationToken` and gives in-flight responses about a second. The server binds even with no Assistants, answering 401 to every request. The Desktop and the TUI behave the same.
- **It serves whichever Ledger is open at the time.** The server is stateless (MCP `2026-07-28`, no legacy sessions), so each request reads the Ledger its Client has open at that moment. Opening, closing or switching a Ledger needs no reconnect. With no Ledger open, the server stays up, and each tool returns an MCP tool error saying no Ledger is open in Personal Ledger.
- **Its own read-only pool, not `LedgerPorts`.** `LedgerPorts` holds `Rc<RefCell<…>>` and lives on the UI thread, while the server's handlers run on tokio workers. The Client hands the server the open Ledger's path, or none, on each open or close, and the server reopens a read-only SQLite pool on that file. It sees every committed write, and is the same in both Clients.
- **One port, no retry.** A second Client on the same machine gets `AddrInUse`. The page names the port and says another Personal Ledger Client is probably using it. Switching off and on again retries; nothing polls. Changing the port means editing the config file by hand, since every Assistant's config holds the URL too.
- **Three states.** **Off**, **On** (`127.0.0.1:<port>`), and **Not running**, with a reason: the port is in use, the permission check failed (ADR-0067, with the `chmod` fix), or the bind failed another way. A failure while the Client is starting also raises an Error Toast. A failure after switching it on from the page shows only in the page's status.

## Considered Options

- **Relay requests to the UI thread over a channel and answer from `LedgerPorts`.** It would see exactly what the UI shows. Rejected: it ties request handling to gpui's and ratatui's event loops, and requests stall while the UI is busy.
- **Bind each Assistant to the Ledger open when it was added.** Rejected: Assistants belong to the device (ADR-0067), and the stateless server has no session to hold a Ledger on.
- **Retry the port in the background, or fall back to another port.** Rejected: a retry needs polling, and a fallback port breaks every Assistant's saved URL.
- **The port on the page.** Rejected for now: a change has to be copied into every Assistant's config, so it isn't a casual setting.

## Consequences

- **An Assistant can read any Ledger opened on the device,** not only the one open when it was added. Revoke is per device.
- The server reads the Ledger file outside `lib-database`'s writer thread (ADR-0046) and its in-memory stores (ADR-0041). Reads only see committed rows, and the pool has to coexist with the writer's connection (journal mode and busy timeout). How the read-only tools reach that pool is the crate-shape decision's to make.
- Revoke still ends an Assistant's open streams at once, through a per-Assistant `CancellationToken` (the transport research, §4).

## Amendment (2026-12-07): an Assistant's change runs on the main thread

The read-only pool serves reads only. An approved write tool's call is sent to the Client over a channel and runs its Interactor on `LedgerPorts`' stores, as one input with one commit ([ADR-0074](0074-an-assistants-change-is-sent-to-its-client-and-runs-its-interactor-there.md)). The relay rejected above stays rejected for reads.
