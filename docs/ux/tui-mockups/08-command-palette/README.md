# TUI command palette

`Ledger TUI Command Palette.dc.html` (open in a browser; `support.js` must sit beside it) draws the TUI's command palette: TUI-005, moved here from the Shell deck, and one card per domain (TUI-067–081).

| ID | Domain | Drawn as |
| --- | --- | --- |
| TUI-082 | — | the empty state: just opened, nothing typed, every command at rest under its domain header |
| TUI-005 | Budgets | the original design card: `:bud` with the argument preview |
| TUI-067 | Ledger | at rest, no Ledger open: `open [path]`, `new [path]`, `close` |
| TUI-068 | Ledger | at rest, no Ledger open: `exit` (`ctrl+w`) selected, the Quit group folded into Ledger |
| TUI-069 | Help | `:help`, no Ledger open |
| TUI-070 | Dashboard | `:dashboard` |
| TUI-071 | Accounts | `:account` |
| TUI-072 | Balance checks | `:check` |
| TUI-073 | Budgets | `:budget` |
| TUI-074 | Categories | `:category` |
| TUI-075 | Payees | `:payee` |
| TUI-076 | Reports | `:report` |
| TUI-077 | Settings | `:settings`, with `set`, `data`, `sync` and `backup` |
| TUI-078 | Tags | `:tag` |
| TUI-079 | Transactions | `:txn` |
| TUI-080 | Units | `:unit` |
| TUI-081 | Toasts | at rest: `toasts`, `toasts toggle`, `toasts test` |
| TUI-083 | — | unavailable at rest, no Ledger open: the Ledger-only groups muted, `:dashboard` selected, the status line reading unavailable |
| TUI-084 | Ledger | a mixed group, no Ledger open: `:close` muted and selected among available rows |
| TUI-085 | Accounts | `:account` with no Ledger open: every match muted |

Each domain card is the registry in `crates/bins/bin-tui/src/popup/command/commands/` as it stands: name and argument syntax, chord, description and the selected row's argument preview, all from the `en-US` Catalogue. A filtered list has no headers, so a typed noun shows its own commands first and any other match dimmed below; a group with no shared noun is drawn at rest, scrolled to its header. When a command is added to the registry, add its row to the card for its domain.

A command that can't run right now (TUI-083–085) stays listed but muted: name, description and chord fainter than a dimmed other-domain match. The cursor still lands on it, and the palette's status line then reads `unavailable — <reason>` in place of `tab complete` and `enter run`; enter does nothing.

Read the geometry in terminal cells, not pixels, as in the Shell deck's README.
