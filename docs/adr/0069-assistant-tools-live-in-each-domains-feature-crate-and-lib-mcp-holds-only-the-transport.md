# Assistant tools live in each domain's feature crate, and lib-mcp holds only the transport

[ADR-0034](0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) gave Assistant Access a read-only MCP server in `lib-mcp` and left open what it exposes. [ADR-0068](0068-the-mcp-server-follows-its-clients-open-ledger-through-its-own-read-only-pool.md) settled how the server reaches the Ledger. This ADR settles what an Assistant can read and where that is declared. Decided in the grilling of [the read-only MCP surface](https://github.com/IanTeda/Personal-Ledger/issues/1740) on the [Settings › AI Assistants map](https://github.com/IanTeda/Personal-Ledger/issues/1735).

## Decision

- **Each domain declares its own Assistant tools** in its feature crate's `assistant.rs`: each tool's name, description, input and output types, and a pure handler over the crate's own read ports. A domain without an `assistant.rs` exposes nothing to an Assistant, so the files are the list of what Assistants can read.
- **The file is transport-free.** Its types derive `serde` and `schemars::JsonSchema`, and the crate never depends on `rmcp`, `axum` or `tokio` (`deny.toml` and `viper_dependencies.rs` enforce it). The file is named after the domain term **Assistant**, not the protocol, so it stays right if the transport changes.
- **`lib-mcp` holds only the transport:** rmcp on axum, the bearer check (ADR-0067), and a registry that collects every crate's tools.
- **Tools only**, no MCP Resources or Prompts. Each tool returns `structuredContent` JSON and a text copy of it.
- **The v1 tools**, each owned by one crate:

  | Crate | Tool | Returns |
  | --- | --- | --- |
  | `lib-accounts` | `ledger_overview` | The base Unit, today, Account counts by Account Kind, and Net Worth as the Accounts page shows it: a base-Unit net figure, with other Units listed and never summed |
  | `lib-accounts` | `list_accounts` | Every Account of all four Account Kinds, with its Unit, Institution, and its Balance, Outstanding Principal or Quantity |
  | `lib-categories` | `list_categories` | The Category tree, with each Category's Category Type and parent |
  | `lib-payees` | `list_payees` | Payees and their Payee Aliases |
  | `lib-tags` | `list_tags` | Tags, retired ones included |
  | `lib-transactions` | `search_transactions` | Transactions with their Splits, filtered by date range, Account, Category (descendants included), Payee, Tag, Transaction Status, memo text and amount range |
  | `lib-transactions` | `spending_totals` | Totals over a date range, grouped by Category, Payee, Tag or month, one total per Unit |
  | `lib-budgets` | `budget_month` | One Budget's figures for one month (the default Budget when none is named): each Category Limit's Budget Amount, the amount spent and what remains |
  | `lib-bills` | `bills` | Bill Schedule entries in a date range, each with its Bill Plan, Amount and status |

- **Deliberately not exposed:** Documents (their files, metadata and Extracted Facts), Inventory, Balance Checks, Unit prices and Price Sources (a Unit is only its code on other results), Ledger history, and Configuration, logs, `assistants.conf` and any file path.
- **Wire format:** amounts are decimal strings, signed as stored (`"-123.45"`), each with its Unit code beside it, never floats or Locale-formatted. Dates are ISO `YYYY-MM-DD`. Filters take `RowID`s, which the `list_*` tools hand out, never names.
- **Paging and size:** `search_transactions` returns 100 results by default and 500 at most, newest date first and then by id, paged by an opaque `cursor`, with `total_count` on every response. `bills` and `spending_totals` must have a date range, of at most about 5 years. The `list_*` tools aren't paged.
- **Figures come from the domain rules.** Balance, Net Worth (`lib_accounts::net_worth`), Budget figures (`lib-budgets`' figures over `BudgetReads`) and Bill status (`lib_bills::status`) are worked out by the domain crates' existing rules over rows loaded into their types, never a second time in SQL, so an Assistant always agrees with the screen.
- **Today** is the Clock's day, which the Client hands the server, so Bill status and the current month match the UI. `lib_database`'s `AssistantTools::bound` takes the `lib_core::Clock` each Client already builds, and each call hands a handler that needs it the day as a `Date`; no handler builds a Clock.
- **The day reaches a handler as `ToolContext`**, `lib_viper::assistant::ToolContext { today }`, which the binder builds from that Clock once per call (a read, a preview or a write) and hands every read and write handler beside its ports, so no domain's ports or Assistant trait carries the day. Decided in [where a tool handler gets Today from](https://github.com/IanTeda/Personal-Ledger/issues/1785).
- **The Accounts tools read today's Account model**, one record with an `AccountType` and one stored `balance`, not the four record shapes the glossary describes. Each Account reports `kind` as an Account Kind with a stable token (`transaction`, `credit_card`, `loan`, `investment`), and a Transaction Account also its `transaction_account_type` (`cash` or `bank`); `ledger_overview` counts all four Kinds, a Kind with no Accounts as 0. Each Account carries exactly one of `balance` (Transaction and Credit Card Accounts), `outstanding_principal` (Loan) or `quantity` (Investment), each the stored `balance` signed as stored, so a debt is negative and the figures add up to `ledger_overview`'s Net Worth. Its Institution is `{ id, name }` and its Unit `{ id, code }`. Accounts have no closed state yet, so `list_accounts` has no closed field; when they gain one, it lists closed Accounts too, marked `closed: true`, never hiding them. Decided in [the Accounts read tools against today's Account model](https://github.com/IanTeda/Personal-Ledger/issues/1766).
- **Errors:** a bad id or a range that is too long is an MCP tool error carrying a Message, not a protocol error. A tool's name and description are English constants in `assistant.rs`, not Messages, because they are instructions to a model, not text a person reads in a Client.
- **One list, held by a test:** `docs/settings.md`'s AI assistants section lists every tool and what it returns, and a test in `lib_database`, which alone holds the bound list, checks it against that list ([lib-mcp's server port and how it runs the bound tools](https://github.com/IanTeda/Personal-Ledger/issues/1765)), as `lib-commands`' `reference` test checks `docs/commands.md`.

## Considered Options

- **Every tool in `lib-mcp`,** which the map first assumed. Rejected: what an Assistant can read would be hidden in an adapter crate, away from the domain's rules, and a domain's Entity changing wouldn't touch its tools.
- **`mcp.rs` in each feature crate.** Rejected for the name: the crate holds what an Assistant may read, not the protocol, and the transport's name stays in `lib-mcp`.
- **The tool definitions on `rmcp`'s types in each feature crate.** Rejected: it would put a transport, and through it `tokio`, in every feature crate. `serde` and `schemars` derives describe the types without choosing a transport.
- **MCP Resources for the lists.** Rejected: every read takes parameters, and Assistants handle Tools best.
- **Filters by name.** Rejected: Account names aren't unique, so a name can be ambiguous (`lib_accounts::find_by_name`), while an id never is.
- **Totals worked out by the Assistant from the search.** Rejected: the search is paged, so an Assistant can't reliably add up a year of Transactions.

## Consequences

- A feature crate may now depend on `serde` and `schemars` (`docs/development/viper-architecture.md`, Dependencies).
- Who answers the tools' read ports over ADR-0068's read-only pool (`lib-database` or `lib-mcp`) is left to [the feature and adapter crates' shape](https://github.com/IanTeda/Personal-Ledger/issues/1742).
- A new tool is a change to its domain's `assistant.rs` and to `docs/settings.md`, and the test fails until both are made. Exposing a new domain, such as Documents, means giving it an `assistant.rs`, and that needs its own decision.
