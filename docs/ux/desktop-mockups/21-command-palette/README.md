# Desktop command palette

`Command Palette.dc.html` draws the Desktop's command palette: DESKTOP-004, moved here from the Shell deck, and one card per domain (DESKTOP-190–204).

| ID | Domain | Drawn as |
| --- | --- | --- |
| DESKTOP-205 | — | the empty state: just opened, nothing typed, the Recent group (`:budgets set-amount dining 300` selected, `:transactions import`, `:settings display`), then every Command at rest under its group header, 128 in all |
| DESKTOP-004 | Budgets | the original design card: `:bud`, the argument preview in the status line (`budgets set-amount [category] [amount]`) |
| DESKTOP-190 | Ledger | at rest, no Ledger open: `open` selected, `new`, `close` muted, `exit` (`ctrl+w`) |
| DESKTOP-191 | Navigation | at rest: `help`, `sidebar toggle`, then the Dashboard's `g d`; the screens not yet built Unavailable, with no jump |
| DESKTOP-192 | Settings | `:settings` and one row per page (`settings general`, `settings logs`, `settings backups`, …) |
| DESKTOP-193 | Accounts | `:accounts`, with the argument row |
| DESKTOP-194 | Institutions | `:institutions new`, `edit`, `delete` and `:settings institutions` |
| DESKTOP-195 | Units | `:units new`, `edit`, `delete`, `reactivate`, `set-base`, `set-price`, `fetch`, `fetch-all` and `test` |
| DESKTOP-196 | Categories | `:categories` |
| DESKTOP-197 | Tags | `:tags` |
| DESKTOP-198 | Payees | `:payees` |
| DESKTOP-199 | Transactions | `:transactions`, with `import` |
| DESKTOP-200 | Bills | `:bills` |
| DESKTOP-201 | Budgets | `:budgets` |
| DESKTOP-202 | Documents | `:documents` |
| DESKTOP-203 | Inventory | `:inventory`, Unavailable as not yet built |
| DESKTOP-204 | Toasts | at rest, no Ledger open: `toasts`, `toasts toggle`, `toasts test`, then the Dashboard group and the Settings pages |
| DESKTOP-206 | — | unavailable at rest, no Ledger open: the Commands that need a Ledger muted, `:dashboard` selected, the status line reading `unavailable — No Ledger open` |
| DESKTOP-207 | Ledger | a mixed group, no Ledger open: `:close` muted and selected among available rows |
| DESKTOP-208 | Accounts | `:accounts` with no Ledger open: every match muted |
| DESKTOP-209 | Balance checks | `:balance-checks`, a signature too long for the name column cut with `…` and given whole in the status line |
| DESKTOP-217 | Settings | the mouse: `:settings ` typed, `settings general` selected and the pointer over `settings logs`, on the hover shade, its description on the bar |

Each domain card is the Command reference, `docs/commands.md`, as it stands: every row that names a Command, with its name, Argument placeholder, key and description, in the reference's group order. A module's rows are listed only while its page is hosted, so with a Ledger open. A filtered list has no headers, so a typed noun shows its own rows first and any other match dimmed below; a group with no shared noun is drawn at rest, scrolled to its header. When a keymap lists a new binding, add its row to the card for its domain.

A Command that can't run right now (DESKTOP-206–208) stays listed but muted: name, description and key fainter than a dimmed other-group match. With no Ledger open that is every Command the reference marks as needing one, listed rather than left out, and `:close`; a screen the Desktop hasn't built (`:notifications`, `:cash`, `:credit-cards`, `:investments`, `:loans`, `:inventory`, DESKTOP-191 and DESKTOP-203) is muted whether or not a Ledger is open. The cursor still lands on a muted row, and the palette's status line, the bottom row below the description bar, then reads `unavailable — <reason>` (`No Ledger open` or `not yet built`) in place of `tab complete` and `enter run`; enter does nothing.

The rows take the mouse: a click selects a row and the input keeps focus, so typing goes on filtering; a double-click runs it as enter does (an Unavailable row refused with its reason); hovering a row (DESKTOP-217) draws it on the hover shade, under the selection's highlight, and shows its description on the bar without moving the selection, which leaving the rows gives back; and the wheel moves the selection one row a notch, a trackpad one row per row height.

## Recent

At rest, above the first group, a Recent group lists the last three Commands run (DESKTOP-205), newest first, read from the palette's history: each as it was typed, its Arguments filled in rather than placeholders, with its Command's description and key. A Command run twice shows once, at its newest place. The newest is selected, so `:` then enter runs the last Command again. Recent counts toward neither the `N of 128` total nor the "… N more below" line, as its rows repeat Commands listed below. Typing filters the list and drops the headers, Recent with them. With an empty history there is no Recent group and the first Command is selected. A recent Command that can't run right now is muted like any other.

## Argument placeholders

A Command's Argument placeholder (DESKTOP-209) is drawn after its name in the name column, muted, and never in the description: `<required>` and `[optional]`, one bracket per Argument, as the Command is typed (`:balance-checks new <account> <date> <balance>`). On a dimmed other-group match it is fainter again, and on a muted row it is muted with the rest. The name column is as wide as the widest signature in view, up to half the row; the description takes what is left, cut with `…`. A signature longer than half the row is cut with `…` too, and while its row is selected the status line gives it whole, in place of `↑↓ select` and `^r history`. As an Argument is typed it replaces its placeholder in the input, and the status line shows what the selected Command's Argument resolves to (DESKTOP-004: `arg 1 <category> dining · limit 300.00 · …`), with `tab complete · enter run · esc close` beside it. The status line shows one thing: an Unavailable row's reason first, then the resolved Argument, then a cut signature, else the keys.

## Description bar

Between the list's rule and the status line, one row gives the selected Command's description from `docs/commands.md` in full (every card), since a row's description column is cut with `…` when the name column takes the room. It carries the description and nothing else: never the signature, the resolved Argument or an Unavailable reason, which stay on the status line below it. A Recent row shows its Command's description, an Unavailable row its own (DESKTOP-206–208), and while an Argument is typed the bar keeps the description (DESKTOP-004). With no match the row is blank but keeps its shade and rules. It is always drawn, one row, and a description wider than the bar is cut with `…`, never wrapped.

It is padded `8px 16px`, 12px italic in the muted ink on its own shade (`palette_description`, `#eeeded` in Light), lighter than the status line, which now sits on the chrome shade (`#eae9e9`), and darker than the panel, with a 1px `#d7d3d3` rule on each side. The palette's width is unchanged and it grows by the bar and its two rules (34px and two 1px rules), since the Desktop panel is as tall as its rows and its height still follows them. From the top the palette is the input, its rule, the list, "… N more below", a rule, the description bar, a rule and the status line.

## Scroll bar

A row list taller than the palette draws a thin scroll bar inside its right edge: a 3px rounded `#605d5d` thumb at 70% opacity, 3px in from the panel's inner edge and 4px from the list's top and bottom, with no track. It spans the row list only, from the input's rule to the "… N more below" line, which stays as it is, full width below the list and gone once the last row is in view. The thumb is sized to the share of the list's lines in view (group headers count), at least 16px, and moves as the list scrolls. It draws whenever the list overflows, at rest or filtering, and a list that fits draws none (DESKTOP-193). The thumb sits in the rows' 16px right padding, so no column gives up width. The deck draws it on every card whose list overflows: DESKTOP-205, 190, 191, 192, 201, 204, 206 and 207.
