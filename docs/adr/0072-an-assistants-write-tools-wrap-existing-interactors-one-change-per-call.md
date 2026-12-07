# An Assistant's write tools wrap existing Interactors, one change per call

[ADR-0069](0069-assistant-tools-live-in-each-domains-feature-crate-and-lib-mcp-holds-only-the-transport.md) gave each domain's `assistant.rs` its read tools, and [ADR-0070](0070-an-assistants-access-is-set-per-domain.md) offers a domain Read & write only once it declares a write tool. This ADR settles which write tools there are and what they take and return. Decided in the grilling of [the write MCP surface](https://github.com/IanTeda/Personal-Ledger/issues/1744) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **A write tool wraps an Interactor a Client already has.** It runs the same feature-crate Interactor a Dialog runs, with no tool-only path and no Interactor written for an Assistant ahead of the UI. A domain whose Clients can't yet make a change offers no tool for it.
- **Nothing destructive.** Write tools add or change rows. No delete, deactivate, archive, merge, remove or revoke, in any domain. Skip bill is a soft change and is offered.
- **One change per call.** A tool makes one change; an Assistant wanting ten makes ten calls. No batch tools until approval and undo are settled.
- **Each tool writes only its own domain,** so the domain's Read & write level is the only gate.
- **The first tools:**

  | Crate | Tool | Wraps | Input |
  | --- | --- | --- | --- |
  | `lib-payees` | `add_payee` | `AddPayee` | name, Default category id (optional), aliases |
  | `lib-payees` | `edit_payee` | `EditPayee` | Payee id and the fields to change |
  | `lib-tags` | `add_tag` | `AddTag` | name, colour (optional) |
  | `lib-tags` | `edit_tag` | `EditTag` | Tag id and the fields to change |
  | `lib-categories` | `add_category` | `AddCategory` with `BudgetChange::Keep` | name, Category Type, parent id (optional) |
  | `lib-categories` | `rename_category` | `RenameCategory` | Category id, name |
  | `lib-budgets` | `set_monthly_limit` | `SetMonthlyLimit` | Budget id (the default Budget when omitted), Category id, amount, or `null` to stop, from the current month |
  | `lib-bills` | `match_bill` | `MatchBill` | Bill Schedule entry (Bill Plan id and due date), Split id |
  | `lib-bills` | `skip_bill`, `unskip_bill` | `SkipBill`, `UnskipBill` | Bill Schedule entry |

  Accounts and Transactions offer no write tool, so their Read & write stays dim.
- **Inputs follow ADR-0069:** references are `RowID`s from the read tools, amounts are signed decimal strings, dates ISO `YYYY-MM-DD`, and today is the Client's Clock. `bills` and `search_transactions` hand out the entry and Split ids `match_bill` takes.
- **Edit tools take only the fields to change.** An omitted field stays, an explicit `null` clears an optional one, and a list (a Payee's aliases) is replaced whole. The tool reads the row, merges the change and hands the Interactor its full draft, so the Interactor's rules are unchanged.
- **A write returns the row as it now stands,** in the shape its domain's read tool returns it, with `changed: true` or `false` so a no-op shows. A refusal is an MCP tool error carrying the Interactor's Message.

## Considered Options

- **Build Transaction Interactors for the Assistant** (categorise, tag), ahead of the Clients. Rejected: it would make the Assistant the first and only path through new write rules, untested by anyone using a Client. Transaction writes wait for the Clients to edit Transactions.
- **Expose `lib-bill-payments`' Pay it.** Rejected for now: it writes a Transaction and a Bill Schedule entry, has no domain row of its own under ADR-0070, and would need a rule over several domains' levels.
- **Batch tools.** Rejected for now: how a batch is approved and undone is open, and single-change tools force neither question. A batch tool can be added beside them later.
- **Destructive tools.** Rejected: the Clients guard them with their hardest Dialogs (typed-back confirmation, the cross-domain deletions), which an approval prompt doesn't match.
- **Edit tools that take every field.** Rejected: an Assistant restating a Payee to rename it can drop its aliases by mistake.
- **`add_category` setting a Monthly budget.** Rejected: it would write Budgets from a Categories tool, behind the wrong level.
- **`move_category`, Budgets' `SetAmount`, `Fill` and `CycleRollover`, Bill Plan add and edit, Account add and edit.** Left out of the first version: re-parenting moves Budget roll-ups, the Plan grid's spans and Rollovers are too fiddly for a first tool, and the rest are rare asks of an Assistant.

## Consequences

- Payees, Tags, Categories, Budgets and Bills offer Read & write once their write tools are built.
- `docs/settings.md`'s tool list, held by `lib-mcp`'s test (ADR-0069), gains the write tools.
- How the user approves these changes, how they reach the open Ledger past ADR-0068's read-only pool, and how they are attributed and undone are the map's remaining write tickets. ADR-0034's "starts read only" is superseded when those close.
- Transaction writes and Pay it are outside the AI Assistants map, waiting on the Clients' Transaction editing.
