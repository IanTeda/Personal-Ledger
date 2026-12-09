# An Assistant's access is set per domain: Off, Read, or Read & write

[ADR-0034](0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) gave Assistant Access one Access level, Read only or Read & write, for the whole server. [ADR-0067](0067-assistant-tokens-are-kept-as-hashes-in-a-restricted-config-folder.md) moved it onto each Assistant. This ADR splits it by domain. Decided in the grilling of [the page and its Dialogs](https://github.com/IanTeda/Personal-Ledger/issues/1741) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **Access is set per Assistant, per domain.** Each Assistant's entry in `assistants.conf` holds one level for each domain that declares Assistant Tools: **Off**, **Read** or **Read & write**. It replaces ADR-0067's single `access` value. The page has no Access row of its own. *Amended by [ADR-0076](0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md): the levels live in each Ledger's Assistant Permission, set on Settings › Permissions.*
- **The list is the domains with an `assistant.rs`** (ADR-0069): today Accounts, Categories, Payees, Tags, Transactions, Budgets and Bills. A domain with no Assistant Tools isn't listed, and giving one an `assistant.rs` adds its row.
- **Read & write is offered only where the domain declares a write tool.** Elsewhere it's drawn dim. Hovering it on the Desktop shows a tooltip, and choosing it in either Client raises an Info Toast saying Assistants can't change that domain yet.
- **A new Assistant starts with every domain on Read,** never Read & write. *Amended by [ADR-0076](0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md): an Assistant starts Off on every Ledger until that Ledger gives it an Assistant Permission.* Edit assistant changes the name and the levels without making a new token.
- **The server filters by level.** An Assistant's `tools/list` holds only the tools its levels allow (a domain's read tools at Read, and its write tools too at Read & write). Calling any other tool gets the same "unknown tool" error. A change takes effect on the Assistant's next request, with no reconnect. An Assistant with every domain Off is allowed and sees no tools.
- **Off hides a domain's tools, not its ids.** Another domain's results can still carry its `RowID`s (a Transaction's Payee id with Payees Off), but never its names or figures. The page says so in one line.

## Considered Options

- **One level for every domain** (ADR-0034, 16v's Access row). Rejected: a user who wants an Assistant to see their Budgets shouldn't have to show it every Transaction.
- **Levels set once for the device, shared by every Assistant.** Rejected: Assistants differ in trust, and each already has its own token to revoke.
- **List every domain, the unexposed ones dim.** Rejected: rows that can never be turned on are noise, and the `assistant.rs` files are already the list.
- **Strip a hidden domain's ids from other domains' results.** Rejected: it puts per-Assistant filtering into every tool, and an id alone reveals nothing.
- **Offer Read & write on every domain.** Rejected: a level that changes nothing would mislead.

## Consequences

- **Writing is now inside the map's destination**, but what it means is still open: the write tools, approving a change, how a write reaches the Ledger (which reopens ADR-0068's read-only pool), and attribution and undo each have their own ticket on the map. Until they close, no domain declares a write tool, so Read & write is dim everywhere. ADR-0034's "starts read only" is superseded by the ADR that closes them, not by this one.
- Supersedes ADR-0067's single `access` field: an Assistant's entry holds one level per domain.
- The Desktop's and the TUI's AI Assistants page draws an ASSISTANTS list whose ACCESS column summarises the levels, an Add assistant Dialog with the domain list before Create, and an Edit assistant Dialog (mockups 16v, 16y·new, 16y, 16y·edit, DESKTOP-148, DESKTOP-161 and TUI-034).
