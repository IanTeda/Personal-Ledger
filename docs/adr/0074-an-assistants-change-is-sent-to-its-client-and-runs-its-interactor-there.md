# An Assistant's change is sent to its Client and runs its Interactor there

[ADR-0068](0068-the-mcp-server-follows-its-clients-open-ledger-through-its-own-read-only-pool.md) gave the MCP server its own read-only pool, apart from `LedgerPorts`, whose stores hold `Rc<RefCell<…>>` and live on the Client's main thread. [ADR-0072](0072-an-assistants-write-tools-wrap-existing-interactors-one-change-per-call.md) made each write tool wrap an Interactor a Client already runs, and [ADR-0073](0073-an-assistants-change-is-approved-in-the-assistant-through-elicitation.md) has the user approve each change in the Assistant before it runs. This ADR settles how an approved change reaches the Open Ledger. Decided in the grilling of [how an Assistant's write reaches the Ledger](https://github.com/IanTeda/Personal-Ledger/issues/1746) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **The change runs on the Client's main thread, through its Interactor.** Once a write tool's call is approved, the server sends it to its Client over a channel. On the main thread, the tool's Interactor runs on `LedgerPorts`' stores, and its writes go through the one writer thread (ADR-0046), as any other change does. No View and no Presenter takes part: the Views only repaint from the commit. Reads stay on ADR-0068's read-only snapshot.
- **The whole write step runs there.** Reading the row, merging the changed fields (ADR-0072), running the Interactor and building the returned row with `changed` all run on the main thread, so the merge and the commit see the same rows. `lib-database` binds the write tools' descriptors to `LedgerPorts`' ports, not to the snapshot. The server's threads keep the transport, the bearer and Origin checks, the access filter, input validation and the elicitation round trip, whose question reads the row from the snapshot.
- **One input, one commit.** In the Desktop the call is one input through `input.rs`' `send`: one commit, `Committed { wrote, cascaded }`, the cascade reload, one `LedgerChanged` and the drain of its Notices. The TUI runs it the same way through its commit. An Assistant's change and the user's own changes are therefore ordered by the one writer and seen the same way by every View.
- **The channel.** Each bin builds an async mpsc channel beside `lib-mcp` (ADR-0071). A message carries the tool, its arguments, the Ledger path its approval is bound to and a oneshot reply. The Desktop awaits the receiver in a task on gpui's foreground executor; the TUI adds it to its event loop. Neither polls.
- **The server waits 30 seconds.** The handler awaits the reply for up to 30 seconds, then returns a tool error saying Personal Ledger didn't answer and the change wasn't made. Before it runs a call, the main thread checks the reply is still awaited and drops a call the server has given up on, so a timeout never hides a change that was made. Quitting drops the receiver, and a waiting call fails the same way.
- **Only on the approved Ledger.** If the Open Ledger isn't the file the approval names, or no Ledger is open, the main thread refuses the call with a tool error and writes nothing.
- **An open Dialog doesn't hold it back.** The call runs between the user's inputs, never inside one. The Views reading the changed domain repaint; an open Dialog on the same row keeps its draft, and if the user saves it, the user's change wins, as their own later edit would.
- **The Toast goes with the commit.** A committed change queues ADR-0073's Info Toast, from the tool's Message, as a Notice in the same input. A refused or failed change raises no Toast; the Assistant gets the error.

## Considered Options

- **A second writer on the server's threads, with the Client told to reload.** Rejected: two writers on the same rows, and until the reload the Client's stores disagree with the file, so the user's next change is built on stale rows and may write them back.
- **Making the per-request snapshot writable.** Rejected for the same reason, and it skips `Committed`, the cascade reload and History.
- **The server reading and merging, and sending only the Interactor's draft.** Rejected: the merge would read the snapshot while the Interactor runs on the stores, which can differ.
- **Waiting without a time limit.** Rejected: a busy or quitting Client would hold the Assistant's call open forever.
- **Queuing the call behind an open Dialog.** Rejected: the Assistant's call would wait on the user's UI for as long as a Dialog stayed open.

## Consequences

- ADR-0068's "its own read-only pool, not `LedgerPorts`" now holds for reads only; its rejection of a relay to the main thread was about reads stalling while the UI is busy, which is acceptable for a rare, already-approved change.
- A write call takes as long as the main thread takes to reach it, so a busy Client slows an Assistant's writes, never its reads.
- In the Desktop an Assistant's change becomes one History entry, like any input's. Whether that is how the user undoes it, and how the change is attributed to its Assistant, is [attributing and undoing an Assistant's change](https://github.com/IanTeda/Personal-Ledger/issues/1747)'s to decide.
- The TUI runs an Assistant's change on its stores even where its Views still draw fixtures; those Views show it once they run on `LedgerPorts`.
