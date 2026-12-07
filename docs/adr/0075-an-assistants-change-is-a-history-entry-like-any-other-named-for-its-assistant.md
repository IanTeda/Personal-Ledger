# An Assistant's change is a History entry like any other, named for its Assistant

[ADR-0034](0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) started Assistant Access read only because a write needed approval, attribution in History, and an Undo that holds on every Client. [ADR-0073](0073-an-assistants-change-is-approved-in-the-assistant-through-elicitation.md) settled approval, and [ADR-0074](0074-an-assistants-change-is-sent-to-its-client-and-runs-its-interactor-there.md) made each approved call one input on the Client's main thread, so in the Desktop it already becomes one History entry. This ADR settles how that entry names its Assistant and how it is undone, and with it supersedes ADR-0034's "starts read only". Decided in the grilling of [attributing and undoing an Assistant's change](https://github.com/IanTeda/Personal-Ledger/issues/1747) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **Undone like any other change.** In the Desktop, `u` undoes an Assistant's change and `ctrl r` redoes it, by History's rules ([ADR-0059](0059-history-starts-in-memory-client-local-and-session-only.md)). History stays linear: when the Assistant's change is the newest, `u` undoes it before the user's own last change. There is no command for undoing only an Assistant's changes, and no Assistant Tool that undoes.
- **Named by its label.** The entry's label is the tool's Message that ADR-0073's Toast reads ("Claude Code renamed Payee *Woolies* to *Woolworths*"), raised as the input's `Notice::Changed`, so the dropdown and the Undo Toast name the Assistant too. History's `Entry` gains no author field.
- **One call, one entry.** Each approved tool call is its own entry. Several calls in one Assistant turn are several entries, never grouped: MCP gives no reliable boundary across calls, and each change was approved on its own. The dropdown's step-through undoes a run in one click.
- **Frozen at the time of the change.** The label keeps the name the Assistant had when it made the change. Renaming or revoking the Assistant changes nothing in History, and its entries still undo and redo, since the user is the one stepping them.
- **It clears Redo.** An Assistant's change is a new change, so it discards what could be redone, as the user's own would.
- **The TUI keeps no History.** An Assistant's change through the TUI can't be undone there, the same as the user's own changes; its Toast is its only attribution.
- **Nothing synced.** No Client writes Change Sets yet and History is session-only, so nothing beyond the label records which Assistant made a change. Whether a Change Set names its author, Client and Assistant, is for the effort that syncs History.

## Considered Options

- **An author field on History's entry, drawn as a column.** Rejected: the label already names the Assistant, and a column means something only once History records another device's changes.
- **Grouping an Assistant's calls into one entry.** Rejected: no boundary across calls marks one request, and grouping would undo changes approved separately as one.
- **Keeping an Assistant's changes out of History, undone from the page.** Rejected: a second undo path, and the user's next `u` would skip the newest change.
- **Keeping Redo across an Assistant's change.** Rejected: History would branch, which ADR-0059's linear rule leaves out.

## Consequences

- ADR-0034's "starts read only" is superseded: writes ship behind per-domain Read & write ([ADR-0070](0070-an-assistants-access-is-set-per-domain.md)), with approval (ADR-0073), the write path (ADR-0074) and this ADR's attribution and undo. ADR-0034's Undo "on every Client" through Change Sets waits on synced History.
- An Assistant's change landing after the user's Undo loses that Undo's Redo. The Toast says the change was made.
- A persisted or synced History ([ADR-0059](0059-history-starts-in-memory-client-local-and-session-only.md)'s Consequences) must decide how an entry records its author before a renamed Assistant's past changes could show differently.
