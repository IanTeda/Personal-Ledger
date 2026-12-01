# Desktop command palette

`Command Palette.dc.html` draws the Desktop's command palette: DESKTOP-004, moved here from the Shell deck, and one card per domain (DESKTOP-190–204).

| ID | Domain | Drawn as |
| --- | --- | --- |
| DESKTOP-205 | — | the empty state: just opened, nothing typed, every command at rest under its group header |
| DESKTOP-004 | Budgets | the original design card: `:bud`, the argument preview in the status line |
| DESKTOP-190 | Ledger | at rest, no Ledger open: `open [path]`, `new [path]`, `close`, `exit` (`ctrl+w`) |
| DESKTOP-191 | Navigation | at rest: the `g` jumps and the Shell's own keys; the screens not yet built Unavailable, with no jump |
| DESKTOP-192 | Settings | `:settings`, the pages (the `theme` and `appearance` rows share the group but not the noun) |
| DESKTOP-193 | Accounts | `:accounts`, with the argument row |
| DESKTOP-194 | Institutions | `:institutions` |
| DESKTOP-195 | Units | `:units` |
| DESKTOP-196 | Categories | `:categories` |
| DESKTOP-197 | Tags | `:tags` |
| DESKTOP-198 | Payees | `:payees` |
| DESKTOP-199 | Transactions | `:transactions`, with `import` |
| DESKTOP-200 | Bills | `:bills` |
| DESKTOP-201 | Budgets | `:budgets` |
| DESKTOP-202 | Documents | `:documents`, with the Document types |
| DESKTOP-203 | Inventory | `:inventory` |
| DESKTOP-204 | Toasts | at rest, no Ledger open: `toasts`, `toasts toggle`, `toasts test` |
| DESKTOP-206 | — | unavailable at rest, no Ledger open: the module groups muted, `:dashboard` selected, the status line reading unavailable |
| DESKTOP-207 | Ledger | a mixed group, no Ledger open: `:close` muted and selected among available rows |
| DESKTOP-208 | Accounts | `:accounts` with no Ledger open: every match muted |
| DESKTOP-209 | Balance checks | `:balance-checks`, a signature too long for the name column cut with `…` and given whole in the status line |

Each domain card is the palette's rows as they stand: `COMMANDS` in `crates/bins/bin-desktop/src/navigation/command.rs` for the rows no keymap has, and every `Listed` binding in `lib-shell`'s global keymap and each `lib-<domain>/src/keymap.rs`, with its default key and its description Message. A module's rows are listed only while its page is hosted, so with a Ledger open. A filtered list has no headers, so a typed noun shows its own rows first and any other match dimmed below; a group with no shared noun is drawn at rest, scrolled to its header. When a keymap lists a new binding, add its row to the card for its domain.

A command that can't run right now (DESKTOP-206–208) stays listed but muted: name, description and key fainter than a dimmed other-group match. With no Ledger open that is every module's rows, listed rather than left out, and `:close`. The cursor still lands on a muted row, and the palette's status line then reads `unavailable — <reason>` in place of `tab complete` and `enter run`; enter does nothing.

## Argument placeholders

A Command's Argument placeholder (DESKTOP-209) is drawn after its name in the name column, muted, and never in the description: `<required>` and `[optional]`, one bracket per Argument, as the Command is typed (`:balance-checks new <account> <date> <balance>`). On a dimmed other-group match it is fainter again, and on a muted row it is muted with the rest. The name column is as wide as the widest signature in view, up to half the row; the description takes what is left, cut with `…`. A signature longer than half the row is cut with `…` too, and while its row is selected the status line gives it whole, in place of `↑↓ select` and `^r history`. As an Argument is typed it replaces its placeholder in the input, and the status line shows what the selected Command's Argument resolves to (DESKTOP-004: `arg 1 <category> dining · limit 300.00 · …`), with `tab complete · enter run · esc close` beside it. The status line shows one thing: an Unavailable row's reason first, then the resolved Argument, then a cut signature, else the keys.

## Scroll bar

A row list taller than the palette draws a thin scroll bar inside its right edge: a 3px rounded `#605d5d` thumb at 70% opacity, 3px in from the panel's inner edge and 4px from the list's top and bottom, with no track. It spans the row list only, from the input's rule to the "… N more below" line, which stays as it is, full width below the list and gone once the last row is in view. The thumb is sized to the share of the list's lines in view (group headers count), at least 16px, and moves as the list scrolls. It draws whenever the list overflows, at rest or filtering, and a list that fits draws none (DESKTOP-193). The thumb sits in the rows' 16px right padding, so no column gives up width. The deck draws it on every card whose list overflows: DESKTOP-205, 190, 191, 192, 201, 204, 206 and 207.
