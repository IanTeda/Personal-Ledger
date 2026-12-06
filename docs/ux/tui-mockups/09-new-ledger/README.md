# TUI New Ledger

`Ledger TUI New Ledger.dc.html` (serve with `mise run mockups`; `support.js` must sit beside it) draws `:new` in the TUI as the Desktop draws it (`../../desktop-mockups/22-new-ledger/`): the same three steps, File, Base unit and Ledger, then the Dashboard the new Ledger opens on, and the refusals. The deck's **terminal** property switches the cards between light and dark.

Read the geometry in terminal cells, as in the Shell deck's README. Drawn at 96 × 30 cells.

## Cards

| ID | Step | Drawn as | Desktop twin |
| --- | --- | --- | --- |
| TUI-089 | 1 · File | the New-mode explorer popup, `teda-2027` typed, **[ next ]** live | DESKTOP-180 |
| TUI-090 | 2 · Base unit | AUD, Currency, Australian dollar, 2, from the Locale | DESKTOP-212 |
| TUI-091 | 3 · Ledger | Ledger name, Owner, Financial year starts with its list open on July | DESKTOP-213 |
| TUI-092 | Created | the Dashboard listing the setup order, the Success Toast **Created ledger teda-2027.pldb** | DESKTOP-214 |
| TUI-093 | refusal | File name `teda` already in the folder, **[ next ]** off | DESKTOP-215 |
| TUI-094 | refusal | Ledger name blank, **[ create ]** off, the reason on the hint bar | DESKTOP-216 |

## The popup

One popup, 76 cells wide (the folder picker's `WIDTH`), centred over the dimmed View, for all three steps, so the frame holds still as the steps change; its height follows the step. Its parts, top to bottom:

- **Heading:** **Create ledger** bold on the left, over a thick rule; on the right, muted, `in <folder>` on step 1 and the file name on steps 2 and 3.
- **Strip:** `1 · File   2 · Base unit   3 · Ledger`, three cells apart. The current step is bold, accent and underlined; a step done is muted with `✓ `; a step to come is muted.
- **Body:** the step's fields, one per row: the label in a 22-cell column (bold while focused), the value underlined across the rest (accent while focused, with the `▌` caret; error colour while refused), its help muted on the rows under it, aligned with the value. A select ends in `▾`; `enter` opens its list where it fits inside the popup (TUI-091 opens upward), scrolled to the value chosen.
- **Chips:** right-aligned, `[ cancel ]`, `[ back ]` on steps 2 and 3, and the forward chip, `[ next ]` or `[ create ]`, in the accent while the step is valid and muted while not.

The hint bar leads with the step, **Base unit** (2 of 3), then the step's keys; a refusal follows in the error colour (TUI-094).

## Keys

| Key | Step 1 · File | Steps 2 and 3 |
| --- | --- | --- |
| letters | type the file name | type into the focused field |
| `tab` | name ⇄ listing | next field, cycling within the step |
| `j/k` | (listing) move | (open list) move |
| `l`, `enter` | (listing) into the folder | — |
| `h`, `backspace` | (listing) up | — |
| `enter` | (name) **next** | **next** / **create**; on a select, open or pick |
| `esc` | cancel | close an open list, else **back**, keeping everything typed |

`ctrl+enter` isn't used, since many terminals send it as `enter` (as TUI-064). `:new <path>` skips step 1 and opens on Base unit with that file.

## What changes from today

The TUI's `:new` creates the Ledger at once, asking nothing (`shell.rs`' `new_ledger`, #758): the Locale's Currency, the file's name, no Owner. The deck makes it the Desktop's flow:

1. The TUI hosts the Desktop's Presenters, `lib-shell`'s `ExplorerPresenter` in `ExplorerMode::New` and `lib-ledger-creation`'s `CreateLedgerPresenter`, so the labels, prefills, help and refusals are the shared Messages, in sentence case as on the Desktop.
2. A name already in the folder is refused in the popup (TUI-093), so `tui-status-ledger-file-exists` and `tui-status-new-needs-path` go.
3. The Desktop changes the deck proposes (one Create, three steps, Back from Base unit) apply to both Clients; see the Desktop package's README.
4. The empty-Ledger Dashboard (TUI-092) is new; the TUI's Dashboard otherwise waits on its redesign (#805).
