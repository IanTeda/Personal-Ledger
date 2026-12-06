# TUI command palette

`Ledger TUI Command Palette.dc.html` (open in a browser; `support.js` must sit beside it) draws the TUI's command palette: TUI-005, moved here from the Shell deck, and one card per domain (TUI-067–081).

| ID | Domain | Drawn as |
| --- | --- | --- |
| TUI-082 | — | the empty state: just opened, nothing typed, the recent group (`:budgets set-amount dining 300` selected, `:transactions import`, `:settings display`), then every Command at rest under its group header, 128 in all |
| TUI-095 | — | the empty state at the 96 × 24 minimum: 88 cells wide, 11 list rows, the description bar and "… 123 more below" |
| TUI-005 | Budgets | the original design card: `:bud`, the argument preview in the status line |
| TUI-067 | Ledger | at rest, no Ledger open: `open` selected, `new`, `close`, `exit` |
| TUI-068 | Ledger | at rest, no Ledger open: `exit` (`ctrl+w`) selected, `close` muted |
| TUI-069 | Help | `:help`, no Ledger open |
| TUI-070 | Dashboard | `:dashboard` |
| TUI-071 | Accounts | `:accounts` |
| TUI-072 | Balance checks | `:balance-checks` |
| TUI-073 | Budgets | `:budgets` |
| TUI-074 | Categories | `:categories` |
| TUI-075 | Payees | `:payees` |
| TUI-076 | Reports | `:reports` |
| TUI-077 | Settings | `:settings` and one row per page (`settings general`, `settings logs`, `settings backups`, …) |
| TUI-078 | Tags | `:tags` |
| TUI-079 | Transactions | `:transactions`, with `import` |
| TUI-080 | Units | `:units` |
| TUI-081 | Toasts | at rest: `toasts`, `toasts toggle`, `toasts test`, then the screens not yet built Unavailable |
| TUI-083 | — | unavailable at rest, no Ledger open: the Commands that need a Ledger muted, `:dashboard` selected, the status line reading `unavailable — No Ledger open` |
| TUI-084 | Ledger | a mixed group, no Ledger open: `:close` muted and selected among available rows |
| TUI-085 | Accounts | `:accounts` with no Ledger open: every match muted |
| TUI-086 | Balance checks | `:balance-checks`, a signature too long for the name column cut with `…` and given whole in the status line |

Each domain card is the Command reference, `docs/commands.md`, as it stands: every row that names a Command, with its name, Argument placeholder, key and description, and the selected row's argument preview drawn in the status line. A filtered list has no headers, so a typed noun shows its own Commands first and any other match dimmed below; a group with no shared noun is drawn at rest, scrolled to its header. When the reference gains a Command, add its row to the card for its group.

A Command that can't run right now (TUI-081, TUI-083–085) stays listed but muted: name, description and key fainter than a dimmed other-group match; a screen not yet built (`:notifications`, `:cash`, `:credit-cards`, `:investments`, `:loans`, `:inventory`) is muted whether or not a Ledger is open. The cursor still lands on it, and the palette's status line, the bottom row below the description bar, then reads `unavailable — <reason>` (`No Ledger open` or `not yet built`) in place of `tab complete` and `enter run`; enter does nothing.

Read the geometry in terminal cells, not pixels, as in the Shell deck's README.

## Recent

At rest, above the first group, a Recent group lists the last three Commands run (TUI-082), newest first, read from the palette's history: each as it was typed, its Arguments filled in rather than placeholders, with its Command's description and key. A Command run twice shows once, at its newest place. The newest is selected, so `:` then enter runs the last Command again. Recent counts toward neither the `N of 128` total nor the "… N more below" line, as its rows repeat Commands listed below. Typing filters the list and drops the headers, Recent with them. With an empty history there is no Recent group and the first Command is selected. A recent Command that can't run right now is muted like any other.

## Argument placeholders

A Command's Argument placeholder (TUI-086) is drawn after its name in the name column, muted, and never in the description: `<required>` and `[optional]`, one bracket per Argument, as the Command is typed (`:balance-checks new <account> <date> <balance>`). On a dimmed other-group match it is fainter again, and on a muted row it is muted with the rest. The name column and the key column are as wide as the widest signature and key over every Command the input lists, in view or not, so they hold still while the list scrolls and change only as the input does; the name column is up to half the row; the description takes what is left, cut with `…`. In cells, a signature longer than half the row is cut with `…` too, and while its row is selected the status line gives it whole, in place of `↑↓ select` and `^r history`. As an Argument is typed it replaces its placeholder in the input, and the status line shows what the selected Command's Argument resolves to (TUI-005: `arg 1 <category> dining · limit 300.00 · …`), with `tab complete · enter run · esc close` beside it. The status line shows one thing: an Unavailable row's reason first, then the resolved Argument, then a cut signature, else the keys.

## Description bar

Below the list's rule, one row gives the selected Command's description from `docs/commands.md` in full (every card), since a row's description column is cut with `…` when the name column takes the room. It carries the description and nothing else: never the signature, the resolved Argument or an Unavailable reason, which stay on the status line below it. A Recent row shows its Command's description, an Unavailable row its own (TUI-083, TUI-084), and while an Argument is typed the bar keeps the description (TUI-005). With no match the row is blank but keeps its shade and rules. It is always drawn, one row, and a description wider than the bar is cut with `…`, never wrapped.

It is muted italic on its own shade, lighter than the status line's chrome and darker than the background (`palette_description`; `DIM | ITALIC` with no fill in terminal colours), with a `─` rule above it and another between it and the status line. So the palette's chrome is 7 rows: the prompt, its rule, the "… N more below" line's place, the list's rule, the description bar, its rule and the status line, leaving `height − 2 − 7` rows for the list: 17 at 128 × 30 and 11 at 96 × 24.

## Scroll bar

The palette is a fixed 120 cells wide, centred: the 128-column Medium frame less a 4-cell margin each side, and the same margin on a narrower terminal (88 cells at the 96-column minimum). It no longer mirrors the Desktop's width. Its height is fixed too, from row 2 (under the title bar and one blank row) to two rows above the hint bar, `height − 4` rows (26 at 30 rows, 20 at 24), so it never jumps as typing filters the list: a short list leaves blank rows above the bottom rule, and the rule, the description bar and the status line stay pinned to the bottom. Every card draws it at 128 × 30 except TUI-095, which draws it at the 96 × 24 minimum.

A row list taller than the palette draws a thin scroll bar one column in from the overlay's right border: a ratatui `Scrollbar` (`VerticalRight`) whose thumb is `▐` in the muted role, with no track and no begin or end symbol (`track_symbol(None)`, `begin_symbol(None)`, `end_symbol(None)`). It spans the row list only, from the input's rule to the "… N more below" line, which stays as it is, full width below the list and gone once the last row is in view. The thumb is sized to the share of the list's lines in view (domain headers count) and moves as the list scrolls. It draws whenever the list overflows, at rest or filtering, and a list that fits draws none, giving its column back to the rows (TUI-071). The deck draws it on every card whose list overflows at the fixed height: TUI-082, 067, 068, 077, 081, 083 and 084.
