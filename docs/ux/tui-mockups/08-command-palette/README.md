# TUI command palette

`Ledger TUI Command Palette.dc.html` (open in a browser; `support.js` must sit beside it) draws the TUI's command palette: TUI-005, moved here from the Shell deck, and one card per domain (TUI-067–081).

| ID | Domain | Drawn as |
| --- | --- | --- |
| TUI-082 | — | the empty state: just opened, nothing typed, every command at rest under its domain header |
| TUI-005 | Budgets | the original design card: `:bud`, the argument preview in the status line |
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
| TUI-086 | Balance checks | `:balance-checks`, a signature too long for the name column cut with `…` and given whole in the status line |

Each domain card is the registry in `crates/bins/bin-tui/src/popup/command/commands/` as it stands: name and argument syntax, chord, description and the selected row's argument preview (drawn in the status line), all from the `en-US` Catalogue. A filtered list has no headers, so a typed noun shows its own commands first and any other match dimmed below; a group with no shared noun is drawn at rest, scrolled to its header. When a command is added to the registry, add its row to the card for its domain.

A command that can't run right now (TUI-083–085) stays listed but muted: name, description and chord fainter than a dimmed other-domain match. The cursor still lands on it, and the palette's status line then reads `unavailable — <reason>` in place of `tab complete` and `enter run`; enter does nothing.

Read the geometry in terminal cells, not pixels, as in the Shell deck's README.

## Argument placeholders

A Command's Argument placeholder (TUI-086) is drawn after its name in the name column, muted, and never in the description: `<required>` and `[optional]`, one bracket per Argument, as the Command is typed (`:balance-checks new <account> <date> <balance>`). On a dimmed other-group match it is fainter again, and on a muted row it is muted with the rest. The name column is as wide as the widest signature in view, up to half the row; the description takes what is left, cut with `…`. In cells, a signature longer than half the row is cut with `…` too, and while its row is selected the status line gives it whole, in place of `↑↓ select` and `^r history`. As an Argument is typed it replaces its placeholder in the input, and the status line shows what the selected Command's Argument resolves to (TUI-005: `arg 1 <category> dining · limit 300.00 · …`), with `tab complete · enter run · esc close` beside it. The status line shows one thing: an Unavailable row's reason first, then the resolved Argument, then a cut signature, else the keys.

## Scroll bar

A row list taller than the palette draws a thin scroll bar one column in from the overlay's right border: a ratatui `Scrollbar` (`VerticalRight`) whose thumb is `▐` in the muted role, with no track and no begin or end symbol (`track_symbol(None)`, `begin_symbol(None)`, `end_symbol(None)`). It spans the row list only, from the input's rule to the "… N more below" line, which stays as it is, full width below the list and gone once the last row is in view. The thumb is sized to the share of the list's lines in view (domain headers count) and moves as the list scrolls. It draws whenever the list overflows, at rest or filtering, and a list that fits draws none, giving its column back to the rows (TUI-071). The deck draws it on every card whose list overflows: TUI-082, 067, 068, 074, 081, 083 and 084.
