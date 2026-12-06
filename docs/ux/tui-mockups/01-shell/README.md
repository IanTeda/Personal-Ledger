# Handoff: Personal Ledger TUI — shell, command palette & help

## Overview
The application shell, its navigation model and its help window for `personal-ledger` — a keyboard-only, local-first personal finance ledger (single user, SQLite, no auth, no cloud dependency), built against `docs/product-requirements.md` in `IanTeda/Personal-Ledger`.

Five states are specified, and together they are the entire navigation model:

| id | state |
| --- | --- |
| `1a` | **Shell with no Ledger open** — status line, a centred note pointing at `:new` / `:open`, keybind hints |
| `1b` | **Shell with a ledger loaded** — status line, full-bleed chart-led dashboard, keybind hints |
| `2a` | **`:help` window** — search + the full command list, at rest |
| `2b` | **`:help` window** — filtered by a search term |
| `3a` | **Command palette** — floating fuzzy-find window, the only way to navigate |

The command palette is included even though the ask was "shell and help": with no menus and no persistent nav, the palette *is* the shell's navigation, and help is its slower, browsable twin. All three read from **one shared action registry** — implement that registry first.

The remaining screens (account ledger, transaction form, accounts, categories, budgets, reconcile, spending report, units) are wireframed separately and re-host inside this same shell.

## About the design files
`Ledger TUI Shell.dc.html` (open in a browser; `support.js` must sit beside it) is a **design reference drawn in HTML**. It is not code to port. HTML was only a fast way to draw a character-grid interface — the target is **Rust + [ratatui](https://ratatui.rs) + crossterm**, using the repo's existing crate layout, domain types and SQLite access layer.

Every px value in the HTML is an artifact of drawing. Read the geometry in **terminal cells** only.

## Fidelity
**Low-to-mid fidelity.** Authoritative about information priority, pane structure, keybindings, the command grammar, and which ratatui widget each element implies. Not authoritative about exact colors, borders or padding — apply the repo's own theme module. All numbers, payees and account names are fake.

---

## Terminal geometry

Drawn at a **96 × 30 cell** minimum (one cell ≈ 6.6 × 16.5 px in the HTML).

```
row 0        status line       reversed Block — "Personal Ledger" (the View names itself in its own heading)   right: `✓ Synced HH:mm`, blank with no Ledger open
rows 1..n-2  view region       exactly ONE view, full bleed — no tab strip, no sidebar, no tree
row n-1      keybind hint bar   dim; contextual to the focused view. The only row under the view: no command-line row
```

Everything is a `Layout` of `Constraint::Length` / `Percentage` / `Min`. No absolute positioning; no fixed heights on anything holding a table.

The TUI arranges itself by the Desktop's Window Sizes, read in columns ([ADR-0050](../../../adr/0050-the-tui-takes-the-desktops-window-sizes-in-columns.md)): Medium 96–159, Large 160–213, X-Large 214 and over. Below 96 columns or 24 rows the Shell draws a "terminal too small" screen, naming the current and minimum size, in place of the View; there is no narrower layout.

---

## 1a — Shell with no Ledger open

The state on cold start and after `:close`: no Ledger file is open until `:open` or `:new`. Status line (`Personal Ledger` on the left, the right side blank: there is nothing to have synced) and, on the key-hint bar, the mode (`NORMAL`) at the far left, the key hints (`: command · ? help`) and a right-aligned `No Ledger open` label at the far right, with a single centred note in the view region. No dashboard, no other views. Once a Ledger is open the label names its Ledger file.

Note copy, two lines, centred horizontally and vertically in the view region: `No Ledger open.` then `Use :new to create a Ledger or :open to open one.` Only `:new`, `:open`, `:help`, `?`, quit and Settings' this device pages are live until a Ledger is open (`:settings` and `g s` open General or the remembered this device page, `../05-settings/` TUI-059, #910); anything else, other `g` jumps included, answers `No Ledger open: :open or :new first` on the status line. `:open [path]` opens `path` or the configured `file`; `:new <path>` refuses a path that exists. Built in #871.

## 1b — Shell with a ledger loaded (dashboard / financial position)

The default view once a ledger is open. Chart-led by design: the tables live on their own screens, and this one answers "where do I stand" in one glance. Priority order, top to bottom:

**1. Headline row** — 3 rows. Net position as a large figure (bold, flush left), then 30-day delta, assets, liabilities as label-over-value pairs on one line. Labels dim and uppercase; values bold. Liabilities render in the accent.

**2. Net worth · 18 months** — `Chart` with one `Dataset`, `GraphType::Line`, 18 monthly points. ~60% width, 7 rows. X-axis labelled at first / mid / last month (`mar 25 · sep 25 · sep 26`). No Y-axis labels — the headline figure carries the magnitude.

**3. Income vs expense · 6 months** — divergent bars, right pane ~28 cols, sharing row 2's vertical band. A 3-col month gutter down the middle: expense grows leftward, income grows rightward. Label the two directions under the bars. Two horizontal `BarChart`s mirrored about the gutter, or draw the bars directly.

**4. Where it went · 30 days** — doughnut, left pane ~26 cols. Not in ratatui core: draw with `canvas::Circle` (outer arc + background-filled inner) or half-block arc segments. Legend of exactly 5 slices as `swatch category NN%`, largest first, `other` always last.

**5. Budgets this period** — up to 4 rows, right of the doughnut, each row: category label (12 cols), a **spend bar with a period-progress marker**, then `actual / limit` right-aligned.

The bar is one track, not two: fill length is `actual / limit`, and a 1-cell `│` marker sits at `elapsed_days / period_days`. Fill short of the marker is behind pace, fill past it is ahead of pace, and over-budget clamps the fill full and flips fill, figure and label to the accent. That single comparison is the whole point of the widget — do not split it into two stacked bars.

Not a `Gauge` (it can't carry the marker). Draw the track as a `Line` of block glyphs and overwrite the marker cell:

```
track  20 cells   ░ empty · ▓ fill (dim) · █ fill (accent, over budget)
marker 1 cell     │ at round(elapsed_ratio * 20), replacing that cell's glyph
```

The section header carries the period and its own miniature elapsed bar: `sep · day 21/30  ▓▓▓▓▓▓▓│░░░  70% elapsed`. One dim legend row under the list explains the marker, and must fit one line: `│ = period progress · bar = spent / budget`.

Marker contrast matters: fill is dim, the marker is full-strength ink, so it stays visible inside the filled region. On an over-budget (accent) bar the marker still renders in ink.

**6. Needs attention** — 2–3 lines only, each naming the command that resolves it (`14 unreconciled transactions → :balance-checks`). Deliberately last, and deliberately not a table.

**Footer hints (1b):** `: command · a add txn · ? help`.

---

## 3a — Command palette

`:` opens a **centred floating overlay** — `Clear` + bordered `Block`, a fixed 120 cells wide (the 128-column Medium frame less 4 cells each side, the same margin on a narrower terminal: 88 at the 96-column minimum) and a fixed height, from row 2 to two rows above the hint bar, so it never jumps as the list filters. The current design is the Command Palette deck (`../08-command-palette/README.md`); this section is the original handoff. It is a window, not an inline dropdown, and it is the primary navigation affordance.

Contents, top to bottom:

1. **Prompt row** — `> bud▌` flush left, match count right-aligned (`7 of 62`), separated from the results by a strong rule. Block cursor in the accent.
2. **Results** — as many rows as the fixed height leaves (17 at 128 × 30, 11 at 96 × 24), each `action → effect → binding`:
   - the matched substring is emphasised **anywhere in the string**, not just as a prefix — `bud` also surfaces `report budget variance` and `category set budget…`
   - direct-noun matches rank above incidental ones; the selected row is a full-width reversed block
   - the binding column shows the shortcut where one exists, `—` where none does
3. **Argument preview** — on the footer row, below the description bar, naming the next expected argument and resolving it against real data: `arg 1 <category> — dining · limit 300.00 · actual 412.00` with `over by 112.00` right-aligned in the accent. **Show this before the command runs.** In a UI with no menus it is the only confirmation the user gets that they are about to act on the right record.
4. **Description bar** — one muted italic row on its own lighter shade, ruled off above and below, giving the selected Command's description in full and nothing else.
5. **Window footer** — its own dim hint row inside the border: `↑↓ select · tab complete · enter run · ^r history · esc close`.

While the window is open:
- the view behind it stays **visible and heavily dimmed** (`Modifier::DIM`), never hidden or cleared — context is the point
- the app's own footer hints grey out too and gain `esc close command window`
- the status line shows `COMMAND` as the mode

Keys: `Esc` close · `↑`/`↓` select · `Tab` complete · `^r` history · `Enter` run.

---

## 2a / 2b — `:help` window

Same floating-window treatment as the palette, but a **reference rather than a runner**: the palette is for people who know the verb, help is for people who don't. Toggled with `?`.

**No title row.** The search row *is* the header — it carries the strong 2px rule and the match count:

```
/ ▌ help — filter by command, binding or description              62 of 62
```

Typed state (2b) replaces the hint with the term and folds the group count into the same right-hand slot: `/ bud▌` … `6 of 62 · 2 groups`.

**Body** — the command list, grouped by noun with **NAVIGATE first**, each row `:command  <binding>  description`:

```
NAVIGATE
:dashboard                 g d    financial position — the default view
:accounts                  g a    your Accounts grouped by type
:categories                g c    your Categories as a tree
:budgets                   g b    your Budgets against their Category Limits
:reports                   g r    net worth, spending and variance reports
:balance-checks           g k    your Balance Checks by Account
:transactions              g t    your Transactions, newest first
TRANSACTIONS
:transactions new [account] n    add a Transaction
:transactions edit         e      edit the selected Transaction
:transactions delete       d      delete — confirms by Payee and amount
UNITS & PRICES
:units new [code]          n      add a Unit
…
```

Screen jumps are their own group at the top rather than scattered through their nouns — "how do I get to X" is the most common reason the window is open.

**Search matches command, binding and description.** `bud` surfaces `:budgets` and its Commands, with the match highlighted in each name. Groups collapse to what matched, and a dim line names the groups with no hits so the absence is explicit rather than ambiguous.

**Footer rows** — a counter and scroll hint (`showing 14 of 62 · j/k scroll · g group jump`) with the status-glyph legend right-aligned, then the window's own hint row: `/ search · ↑↓ select · enter run it · y copy command · esc close`.

`Enter` runs the highlighted command, so help doubles as a slower palette; 2b states what Enter will do (`enter runs :budgets — help closes and the view opens`) so it isn't a surprise.

**Sizing:** the window is **content-sized** — it is as tall as its rows. Do not give the list a leftover height inside a fixed-height window; a partially drawn row is wrong on a character grid, where a row is whole or absent. Compute how many rows fit the terminal, draw that many whole, and scroll the rest.

---

## The action registry

The palette, the help list, the footer hint bars and the keymap must all be generated from **one registry**, so a new action gets its palette entry, its binding column, its help row and its hint for free. Each entry needs:

```
name          ":budgets set-amount" canonical, noun-first
args          [<category>, [limit]] with a resolver per arg for the preview line
effect        "set limit"           palette's middle column
description   "change the limit or period"   help's third column
binding       Some("b e") | None    rendered as "—" in help when None
group         Navigate | Transactions | Units | Budgets | …
```

### Command grammar
Noun-first, space-separated, tab-completable at every position:

```
account   ledger <name> | list | new | edit <name> | reconcile <name> | deactivate <name>
budget    list [period] | new <category> <limit> | edit <category> [limit] | deactivate <category> | period <len>
category  list | new <name> <type> | edit <name> | merge <from> <into>
unit      list | new <code> <type> [precision] | edit <code> | delete <code>
price     set <unit> <date> <close> | import <path.csv>
report    category [range] | payee [range] | networth [range] | variance
check     new <account> <date> <balance> | import <path.csv>
txn       new [account] | edit | delete | status <state> | recent
sync      now | status
dashboard
help
```

**Every action must be reachable by name.** Keybindings are shortcuts, not the only path — a hard requirement given the shell has no visible menu.

---

## Interactions & behaviour
- **Modal, vim-flavoured.** `NORMAL` at rest, `INSERT` only inside forms, `COMMAND` while the palette is open, `HELP` while help is open. Show the mode in the status line whenever it is not NORMAL.
- **Motion:** `j/k` row · `g/G` top/bottom · `^d/^u` page · `l`/`Enter` open · `h` back.
- **Jumps:** `g d` dashboard · `g a` accounts · `g l` account ledger · `g c` categories · `g u` units · `g b` budgets · `g r` reports · `g k` reconcile · `g t` recent transactions.
- **Global:** `:` palette · `?` help · `a` add txn from anywhere · `S` sync now · `y` yank as CSV · `q` close view (returns to the dashboard) · `ctrl+w` quit. There is no global `/` search (Command reference, #1576).
- Destructive commands confirm in a small overlay that names the record.
- No mouse support required. No animation beyond an optional 1-cell sync spinner.
- Redraw is event-driven (key or DB change), not on a timer.

## State
Shell: focused view id · view stack for `q` · mode. Palette: input buffer · filtered candidates + selection · history ring (`^r`) · resolved argument preview. Help: search buffer · filtered registry + selection + scroll offset · collapsed-group list. Dashboard: the derived aggregates (net position, 30-day delta, 18-month series, 6-month income/expense, 30-day category split, active budgets with elapsed ratio, attention items) — query them, do not cache in view state. Plus last sync time and result for the status line.

## Style
The wireframe's colours (ink `#201e1d` on ground `#f3f2f2`, a single accent `#ec3013`, dim-text greys, a dark variant on `#161413`) are the Modernist Colour Theme, the default of five built-in Colour Themes. Code draws them through Colour Roles and calculated colours on the Shell's `Colours` (`src/colours.rs`), never literal RGB: see `docs/colour-themes-design.md`.

The TUI draws the resolved Colour Theme in RGB by default, like the Desktop (ADR-0024): truecolor when `COLORTERM` is `truecolor`/`24bit`, otherwise the nearest of the 256 colours. On a 16-colour terminal, or with `terminal_colours = true` in `[Display]`, it draws the terminal's own colours through the design doc's "TUI fallback to terminal colours" table. System Colour Appearance asks the terminal (mode 2031, OSC 11, then `COLORFGBG`) once at start; no answer means dark.

One accent only. Never rely on color alone: negatives also carry `−`, over-budget also overshoots its track, flagged rows also carry `⚑`.

## Status & flag glyphs
`○` open · `◐` cleared · `●` reconciled · `⚑` flagged (independent of status). Provide an ASCII fallback (`o` `/` `x` `!`) behind a config flag for terminals without the glyphs — the same flag should cover the `│` budget marker and the `🔒` locked-field glyph used on the unit forms.

## Files
- `Ledger TUI Shell.dc.html` — turns 1 (shell), 2 (help) and 3 (command palette). Open in a browser with `support.js` beside it.
- `support.js` — runtime for the HTML file, not part of the deliverable.

## Suggested Claude Code prompt
> Read `docs/ux/tui-mockups/01-shell/README.md` and open `docs/ux/tui-mockups/01-shell/Ledger TUI Shell.dc.html` in a browser for reference. Build, in this order: (1) the action registry described in the README, since the palette, help window, keymap and footer hints all generate from it; (2) the shell — status line, single full-bleed view region, command line, keybind hint bar, mode handling; (3) the floating command palette with its fuzzy matcher and argument-preview row; (4) the `:help` window over the same registry; (5) the chart-led dashboard view. Follow the existing crate layout and SQLite layer, put the shell, each window and each view in their own modules with their own state structs, and use Colour Roles (`docs/colour-themes-design.md`) rather than the hex values. The budget bar is a custom track with a period-progress marker cell, not a `Gauge`.
