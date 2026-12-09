# Handoff: Personal Ledger TUI — Settings (index page, keyboard first)

## Overview

The Settings destination for the `bin-tui` Client. It carries the **same nineteen pages, in the same order, with the same content** as Desktop Settings ([`../../desktop-mockups/16-settings/`](../../desktop-mockups/16-settings/README.md), DESKTOP-063–DESKTOP-083), re-hosted in the TUI's one-view shell and reinterpreted for a keyboard-only terminal.

**Navigation follows the Desktop's, per Window Size** (see [Window Sizes](#window-sizes)). At **Medium** it is the Desktop's Medium navigation ([`../../desktop-mockups/01-shell/README.md`](../../desktop-mockups/01-shell/README.md#medium-settings-navigation-turn-2), DESKTOP-119 and DESKTOP-120, decided in [#692](https://github.com/IanTeda/Personal-Ledger/issues/692)): `g s` lands on a full-page **Settings index**, `enter` opens a page in its place, and on a page `esc` goes back to the index, `p` opens the page picker and `[` / `]` step through the pages in index order. At **Large** and **X-Large** `g s` lands on the same index in the View, beside the docked index (DESKTOP-181, DESKTOP-182); once a page is open the index is docked beside it, and at X-Large the index view and a list page also dock a detail pane. The Settings index is Settings' resting view at every size.

This package replaces the earlier "database-backed settings" draft (a generic key/value `settings` table with defaults in a code registry). That model contradicted [ADR-0014](../../../adr/0014-preferences-table-and-leaner-sync-server-config.md), which chose typed Preference tables over a key/value store, and the Desktop design, so it is retired. Settings groups its pages by scope, as the Desktop does (`GLOSSARY.md` **Preference**, [ADR-0051](../../../adr/0051-colour-theme-appearance-and-date-style-are-client-scoped.md)):

- **This device:** General, Display, AI assistants, Price sources, Logs, About. What belongs to the device: Client-scoped Preferences and Configuration (`personal-ledger.conf`, the OS keychain, local files). These pages never sync and work with no Ledger open.
- **This Ledger:** Ledger, Units, Institutions, Accounts, Categories, Tags, Payees, Documents, Inventory, Permissions, Sync server, Backups, History. What is stored in the Open Ledger and syncs as Change Sets, or acts on its file. With no Ledger open they are drawn dim and refused.

The index page, the picker and the docked index draw the two groups under their headings, which replace the earlier `●` / `○` scope glyphs and legend. On the index page each heading also carries its page count and sync scope on the right (`6 pages`, `13 pages · synced with the Ledger`) and a dim line under it that explains the divide: this device *Stays on this computer, in its configuration file. Applies whichever Ledger is open, or none.*; this ledger *Saved in the Ledger and synced with it, so every device that opens it shares them.*

### Changes since 8 December 2026 (9 December 2026)

- **Permissions, a new this ledger page, and AI assistants without levels** ([#1828](https://github.com/IanTeda/Personal-Ledger/issues/1828), [ADR-0076](../../../adr/0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md)). Permissions (TUI-100) sits between Inventory and Sync server in the index, the picker and every docked index: the assistants on the left, the selected one's domains on the right, `←/→` level, `a` approve, `x` remove with a confirm (TUI-101). AI assistants (TUI-034) is redrawn as the Desktop's D: a link line to Permissions, NAME · ADDED and the row's keys, no `e` edit, an Override's assistant named with its file and refused `r` and `x`; TUI-102 draws the ownership check failing. Add assistant (TUI-096) loses its levels and approve changes, and the Rotate token overlays (TUI-097, TUI-098) say each Ledger's Permission stays.

Thirty-two cards are drawn: the index page and the page picker, then one per page plus General after Test, General's Locale and Data folder states, the Settings-with-no-Ledger-open frame, the Ledger editing states, the AI assistants overlays, Permissions with its remove confirm and the Sync Server dialog:

| ID | Local | Page or state | Desktop equivalent |
| --- | --- | --- | --- |
| TUI-047 | — | Settings index page, back from Display | DESKTOP-119 |
| TUI-048 | — | Page picker, a centred popup over Ledger | DESKTOP-120, as a popup |
| TUI-058 | — | General | DESKTOP-178 |
| TUI-061 | — | General, after Test: the four test Toasts | DESKTOP-184 |
| TUI-062 | — | General, Locale changed: saved, applies at the next start | DESKTOP-185 |
| TUI-063 | — | General, Locale and Data folder overridden | DESKTOP-186 |
| TUI-064 | — | General, the Data folder picker | DESKTOP-187 |
| TUI-065 | — | General, after Use | DESKTOP-188 |
| TUI-059 | — | Settings with no Ledger open | DESKTOP-179 |
| TUI-032 | 4d | Display | DESKTOP-064 (16f) |
| TUI-034 | 4f | AI Assistants, redrawn without levels (#1828) | DESKTOP-072 (16v) |
| TUI-102 | — | AI Assistants, the ownership check failed | DESKTOP-230 |
| TUI-097 | — | AI Assistants, Rotate token confirmation | DESKTOP-221 (16y·rotate) |
| TUI-098 | — | AI Assistants, Rotate token, the new token shown once | DESKTOP-222 (16y·rotated) |
| TUI-099 | — | AI Assistants, Change port, port in use | DESKTOP-223 (16y·port), DESKTOP-224, DESKTOP-225 |
| TUI-096 | — | AI Assistants, Add assistant without levels | DESKTOP-218 (16y·new), DESKTOP-086 (16y) |
| TUI-087 | — | Price sources | DESKTOP-211 |
| TUI-038 | 4j | Logs | DESKTOP-075 (16m) |
| TUI-039 | 4k | About | DESKTOP-077 (16n) |
| TUI-019 | 4a | Ledger (was General) at rest | DESKTOP-063 (16a), DESKTOP-126 |
| TUI-020 | 4b | Ledger, editing a field in place | 16a field edit |
| TUI-021 | 4c | Base unit guard (typed confirm) | TUI-only, see below |
| TUI-033 | 4e | Units | DESKTOP-065 (16g) |
| TUI-040 | 4l | Institutions | DESKTOP-066 (16h) |
| TUI-041 | 4m | Accounts | DESKTOP-067 (16o) |
| TUI-042 | 4n | Categories | DESKTOP-068 (16i) |
| TUI-043 | 4o | Tags | DESKTOP-069 (16j) |
| TUI-044 | 4p | Payees | not drawn on Desktop; built to its spec |
| TUI-045 | 4q | Documents | DESKTOP-070 (16p) |
| TUI-046 | 4r | Inventory | DESKTOP-071 (16q) |
| TUI-100 | — | Permissions | DESKTOP-227 |
| TUI-101 | — | Permissions, Remove from this ledger confirmation | DESKTOP-229 |
| TUI-035 | 4g | Sync Server, Edit dialog with a failed test | DESKTOP-073 (16k) + DESKTOP-082 (16s) |
| TUI-036 | 4h | Backups | DESKTOP-074 (16l) |
| TUI-037 | 4i | History | DESKTOP-076 (16u) |

The index page and picker come first, then the pages in index order. The IDs are not consecutive because TUI-019–021 keep their IDs from the earlier draft and new cards take the next free numbers, in the order they were added (see [`../../mockup-ids.md`](../../mockup-ids.md)).

## About the design files

`Ledger TUI Settings.dc.html` (open it in a browser with `support.js` beside it) is a **design reference drawn in HTML**. It is not code to port. The target is Rust + ratatui + crossterm. Read the geometry in **terminal cells**: every px value is an artifact of drawing.

## Fidelity

**Low-to-mid fidelity.** Authoritative about the pages and their order, what each page shows, scope (synced or this device), pane structure and keyboard. For field lists and sample data the Desktop README is the source. Not authoritative about colours, borders or padding: use the theme roles. All figures are fake.

---

## How the Desktop maps to the TUI

| Desktop | TUI interpretation |
| --- | --- |
| Settings is a destination with the primary rail kept open | Settings is one View in the shell. There is no primary rail. `g s` or `:settings` always opens the index, never a page; `:settings <page>` opens a page directly. |
| Every size: `g s` opens the Settings index, Settings' resting view (DESKTOP-119, DESKTOP-181, DESKTOP-182) | The same. The index page lists the 19 pages under the headings **this device** and **this ledger**, each heading with its scope line and each page with a one-line description, and `enter` opens the selected page in its place (TUI-047). At Large and X-Large it fills the View beside the docked index. |
| Medium: the breadcrumb heading **Settings › <Page> ▾**; **Settings** goes back to the index | The page heading is the breadcrumb `Settings › <Page>`, without the caret, since the picker isn't anchored to it. `esc` is the way back to the index, with the page you left still selected. |
| Medium: the caret (or `p`) drops the page picker under the page name (DESKTOP-120) | `p` opens the picker as a **centred popup** over the dimmed page, the command popup's treatment rather than a drop-down: the 19 pages in index order under the two headings, all of them in view at once, so there is no filter, `enter` to open, `esc` to close (TUI-048). A terminal has no pointer to anchor a drop-down to, and a centred popup is where the TUI's other popups already open. |
| Medium: `[` / `]` step to the previous and next page | The same keys, running from this device into this ledger (`]` on About opens Ledger). `[` does nothing on General and `]` nothing on History. |
| The index grouped THIS DEVICE / THIS LEDGER, and a scope note on each page header | The same: the index page, the picker and the docked index draw the two group headings, and the scope note stays on every page heading. |
| No Ledger open: THIS LEDGER entries dimmed and refused (DESKTOP-179) | The same: this ledger rows are drawn dim, and opening one answers `No Ledger open: :open or :new first` on the status line (TUI-059). |
| Click a field; fields save on change | Move to a field (`j/k`), and `enter` opens it **in place**. `enter` saves, `esc` keeps the old value. Saving on commit is the TUI equivalent of "saved automatically". |
| Segmented controls, radios, checkboxes | Segmented row with `←→` · checkbox `[x]` with `space` · text fields become a one-line input. |
| `+ Add …` buttons on list pages | The key shown in the block heading (`n add unit`). `n` always adds to the focused block. |
| Row actions (edit · delete · test …) | Keys in the hint bar acting on the selected row (`e`, `d`, `t` …). |
| Modal dialogs, 420–540px | Centred floating overlay (`Clear` + bordered `Block`, ~76% width, top third) over the dimmed page, the same treatment as the command palette. |
| Status bar NORMAL chip + hints | Hint bar per page. The status line shows the mode (`INSERT`, `CONFIRM`) when it isn't NORMAL, and `✓ Synced HH:MM` on the right. |
| Medium status line `j/k section · [/] pages · p picker · esc settings` | The page's own keys, then `[/] pages · p picker · esc settings` at the end of every page's hint bar. |
| Header breadcrumb | The page heading carries it: `Settings` on the index page, `Settings › <Page>` on a page, the page name in sentence case. The status line shows only `Personal Ledger`, as for every View, so the View name is not doubled. |

**List pages and the full views.** Units, Accounts, Categories, Tags and Payees already have their own full TUI views (`../02-accounts`, `../03-categories`, `../04-payees`, `../06-tags`, `../07-units`). Their Settings pages are the compact management lists Desktop shows, and they use **the same forms and keys** as those views (`n`/`e`/`d`, typed delete confirm). `o` opens the full view, and `esc` from it returns to the Settings page. Their existing `g` jumps stay as they are.

**Earlier decision, superseded:** one layout at every width, the Desktop's Medium, was first chosen because the 96-col minimum is closest to it. It is now Medium's layout only: the TUI takes the Desktop's Breakpoints, so a terminal as wide as a Large window gets the Large layout ([Window Sizes](#window-sizes)). The Medium reasoning stands: the index page has room to say what each page holds, and the picker and `[` / `]` keep any page one step from any other.

## Window Sizes

The TUI uses the Desktop's three Window Sizes and Breakpoints ([ADR-0042](../../../adr/0042-window-size-from-window-width-with-a-medium-floor.md)), read in columns at **7.5 logical px per cell** (and 15px per row). The scale is chosen so the TUI's existing 96-column floor is exactly the Desktop's 720px minimum.

| Window Size | Desktop width | Columns | Reference frame (cells) | Settings index | Detail pane |
| --- | --- | --- | --- | --- | --- |
| Medium | 720 – 1199 | 96 – 159 | 128 × 69 (960 × 1040) | the full-page index (TUI-047), breadcrumb heading, `p` picker | none |
| Large | 1200 – 1599 | 160 – 213 | 171 × 53 (1280 × 800) | `g s` shows the index page in the View; docked, 31 columns (232px), beside it and beside every page | none |
| X-Large | ≥ 1600 | ≥ 214 | 256 × 72 (1920 × 1080) | as Large | the index page and list pages dock a 53-column (400px) pane at the View's right edge |

- **Width alone picks the size**, from `frame.area().width` on every draw, as the Desktop reads `viewport_size()`. Height never picks one; a short terminal scrolls or clips the page. Nothing stores the size, so a resize across a Breakpoint redraws in the new layout with the same page, selection and focus.
- **Below 96 columns or 24 rows** is below the floor ([ADR-0050](../../../adr/0050-the-tui-takes-the-desktops-window-sizes-in-columns.md)). A terminal can't be held to a minimum size, so the Shell draws a "terminal too small" message instead of the View; that screen belongs to the Shell package, not Settings.
- **Content width:** a page caps its content at **112 columns** (840px) at every size, as on the Desktop. The rest of the View stays empty.
- **Cards:** turn 5 of the deck draws TUI-049–057, TUI-060 and TUI-088 at each size's reference frame. A card is as wide as its Desktop counterpart in px.

| ID | Size | Card | Desktop equivalent |
| --- | --- | --- | --- |
| TUI-049 | Medium | General at 128 × 69 | DESKTOP-126 |
| TUI-050 | Large | General, the page focused, index docked | DESKTOP-127 |
| TUI-051 | Large | the Settings index page beside the docked index, where `g s` lands | DESKTOP-181 |
| TUI-060 | X-Large | the Settings index page with the detail pane for the page under the cursor | DESKTOP-182 |
| TUI-052 | X-Large | General, no detail pane | DESKTOP-128 |
| TUI-053 | Medium | Units at 128 × 69 | Units Medium card |
| TUI-054 | Large | Units, index docked | Units Large card |
| TUI-055 | X-Large | Units with the detail pane and ACTIVITY | DESKTOP-125 |
| TUI-088 | X-Large | Price sources with the detail pane and ACTIVITY | DESKTOP-140 |
| TUI-056 | X-Large | Accounts with the detail pane | DESKTOP-142 |
| TUI-057 | X-Large | History with the detail pane, no ACTIVITY | DESKTOP-151 |

### Large and X-Large: the index page and the docked index

The docked index is the index page's list in a 31-column column: the `Settings · 19 pages` heading, then the page names (no descriptions) under the two group headings. Settings has the same two places at every size, the **index page** and a **page** (`showing: Index | Page`); Large and X-Large only add the docked index beside them, and it never takes focus.

- **The index page** (DESKTOP-181, DESKTOP-182): `g s` and `:settings` land here. The index page, with its scope lines and descriptions, fills the View at the 112-column cap; the docked index selects nothing and marks the page under the cursor with a dim `▸`, so the two lists read as one. At X-Large it docks the 53-column detail pane for the page under the cursor: **PAGE** (its name, scope note, what it is for and its current values, read-only) and **THIS DEVICE OR THIS LEDGER** (where each kind of setting is stored and whether it syncs).
- **A page** (TUI-050): the page takes the View and the docked index marks it with the accent bar (`cur`).

| Key | Index page | A page |
| --- | --- | --- |
| `j` / `k`, `g` / `G` | move the cursor; the docked index's `▸` follows | the page's own rows or fields |
| `enter` | open the page | the page's own `enter` |
| `esc` | leave Settings | back to the index page, this page under the cursor |
| `[` / `]` | — | previous / next page |
| `p` | — | nothing: the docked index already lists every page, so there is no picker |

The page heading is the page name alone, no breadcrumb. Each page's hint bar ends `[/] pages · esc index` instead of `[/] pages · p picker · esc settings`.

## Terminal geometry

Drawn at the shell's **96 × 30 cell** minimum, the floor of Medium. The Window Size cards (turn 5) are drawn at each size's reference frame.

```
row 0        status line   Personal Ledger                          [MODE ·] ✓ Synced HH:MM
rows 1..n-2  view          the index page, or one page, Min(0)
row n-1      hint bar      the index page's keys, or the page's keys then [/] pages · p picker · esc settings;  right: Ledger file, or the configuration file
```

- **The hint bar's right side** names the Open Ledger's file, or `No Ledger open`, on the index page and every this ledger page. On a **this device** page (General, Display, AI assistants, Price sources, Logs, About) it names instead the **configuration file** Settings writes, the user's `personal-ledger.conf`, `~`-shortened, with or without a Ledger open (DESKTOP-178, DESKTOP-179). It is fitted to the room the hints leave: the full path when it fits, otherwise as many trailing folders as fit behind `…/`, never shorter than `…/personal-ledger.conf`. It is drawn after the hints, as the Ledger name is, so where even that doesn't fit (General at the 96-column floor with Toasts selected) the hints' tail is clipped under it (TUI-061).

- **Index page (TUI-047):** heading row (`Settings` bold on the left, `19 pages` dim on the right) over a strong rule, then the `THIS DEVICE` group heading (dim caps over a rule) and its 6 rows, the `THIS LEDGER` heading and its 13 rows, then `Min(0)`. A row is the page name (16 cols), the one-line description, dim, and a dim `›` at the right edge. With no Ledger open the this ledger rows are drawn dim (TUI-059). The selected row is reversed. The descriptions are Messages; they clip with `…` rather than wrap.
- **Page:** heading row (the breadcrumb `Settings › <Page>` on the left, `Settings ›` dim; the scope note dim on the right) over a strong rule, then the page body across the whole View. Bodies are `Length` blocks over a `Min(0)`. Pages that fill the height (Logs, History) give the `Min(0)` to their list.
- **Page picker (TUI-048):** a popup centred in the View, 40 cols wide and 24 rows tall (`Clear` + bordered `Block`): a title row (`Go to Settings Page` bold, `19 pages` dim) over a strong rule, then all 19 pages in index order under the two group headings, with a `•` on the page you are on. The page beneath dims.
- **Below 96 columns** the Shell's "terminal too small" screen replaces the View (see [Window Sizes](#window-sizes)), so Settings has no narrower layout.

## Keyboard

Settings has two places: the **index page** and a **page**. With no Ledger open, `g s` and `:settings` still open on the index page, its this ledger rows drawn dim; a this ledger page can't be opened by `enter`, `[` / `]`, the picker or `:settings` (TUI-059). Opening a page from the index, `[` / `]` and the picker all swap what Settings shows in place. None of them push onto the Shell's view stack, so `esc` on a page always comes back to the index, and `esc` on the index leaves Settings.

| Key | Index page | A page |
| --- | --- | --- |
| `j` / `k` | next / previous page | next / previous field or row |
| `g` / `G` | first / last page | first / last field or row |
| `enter` / `l` | open the selected page | open the field to edit (form pages); page-specific on list pages |
| `[` / `]` | — | previous / next page in index order |
| `p` | — | open the page picker |
| `esc` | pop the view stack (leave Settings) | back to the index page, with this page selected; inside an editor, picker or dialog, close that first |
| `tab` | — | next block on pages with two (Backups) |
| `u` / `ctrl r` | undo / redo the last change, anywhere in the app (History) | same |

In the Data folder picker (TUI-064): `j` / `k` (or `↑` / `↓`) move · `l` or `enter` into the folder under the cursor (`../` goes up; a file does nothing) · `h` or `backspace` up · `u` use the folder shown · `esc` close with nothing changed. It opens in the current Data folder and the mode stays `NORMAL`. `u` stands in for the Desktop's `ctrl-enter`, which many terminals send as `enter`.

In the page picker: `j` / `k` (or `↑` / `↓`) move · `g` / `G` first / last · `enter` opens the selected page · `esc` closes the picker and stays on the page. It opens with the current page selected. There is no filter: all 19 pages are in view, and the mode stays `NORMAL`.

Inside an open field (mode `INSERT`): `←→` choose · `space` toggle · `enter` save · `esc` keep the old value · `tab` save and move to the next field.

Page keys (shown in the hint bar):

| Page | Keys |
| --- | --- |
| Units, Institutions, Accounts, Categories, Tags, Payees, Documents, Inventory | `n` add · `e` edit · `d` delete (typed confirm) · `o` open the full view where one exists. Plus Desktop's per-page keys: Tags `x` remove, `m` merge · Documents and Inventory areas `J`/`K` reorder · Categories and Inventory `→`/`←` expand / collapse · Inventory `a` new area · Accounts `enter` open the account's ledger · Units `t` test the unit's price source, `s` open it on Price sources |
| Price sources | `n` add a Custom source · `e` edit · `d` delete, Custom sources only (typed confirm) · `t` test the selected source |
| AI Assistants | `n` add assistant · `x` revoke · `r` rotate token (`:assistants rotate`) · `s` switch the server on or off · `:assistants port` change port (no letter key); no `e`, since a name is fixed once added (#1828) |
| Permissions | `j/k` assistant · `tab` into the domains, then `j/k` domain · `←/→` level · `a` approve changes · `x` remove from this ledger (confirm, `:permissions remove`) |
| Sync Server | `s` sync now · `e` edit (dialog) |
| Backups | `B` back up now · `X` export ledger (CSV) · `e` edit Git backup (dialog) · `P` push now |
| History | `enter` restore to here (or redo to here, on a greyed row) · `f` area filter |
| General | `enter` edit; on Data folder, `enter change` opens the folder picker · `space` toggle Toasts · `t` test Toasts, with Toasts selected (`t test` joins the hints only then) |
| Logs | `←→` level · `j/k` scroll · `g/G` newest / oldest · `C` clear · `y` copy line |
| About | `j/k` link · `enter` open in the browser · `y` copy link |

Dialogs: `tab` next field · `ctrl t` test (where there is a Test) · `enter` save, only when enabled · `esc` cancel. The hint for a disabled `enter` is drawn dim.

### Command grammar

Every action is reachable by name ([`../navigation.md`](../navigation.md)):

```
settings   [page]              opens that page directly; without a page, the index page
set        <field> [value]     edits a Preference or Configuration field; without a value, opens it in place
sync       now | edit
backup     now | export | git
toasts     test                raises one Toast of each kind, as General's [ test ] does
data                           opens the Data folder picker, as General's [ change… ] does
undo | redo
```

`:toasts test` works from any View, with or without a Ledger open: Success, Info, Warning, then Error, a second apart, each with its own test Message. `lib-toast` shows at most three, so the Error evicts the Success; the Toast History holds all four, and running it again merges each into its twin (`×2`). With Toasts Off the first three echo on the hint bar in turn and only the Error toasts (ADR-0027). It takes no path; the picker is the one way in, as on the Desktop. `<page>` completes on the 18 index labels. With no Ledger open, `:settings <this ledger page>` answers `No Ledger open: :open or :new first` and opens nothing. A page opened by name sits on the index as if it had been opened from there, so `esc` goes back to the index page with it selected. `<field>` completes on the field names of the form pages (`fy-start`, `base`, `date-style`, `glyphs` …). TUI-020 shows the command line echoing the equivalent `:set`, which is how users learn the typed form.

---

## Pages

The content of each page is the Desktop's (see its Pages table). Only TUI-specific changes are listed here.

| Page | Scope | TUI notes |
| --- | --- | --- |
| **General** (TUI-058, TUI-061–066) | this device | Fields: **on start** (reopen last ledger · start with no ledger open, a segmented row), **start view** (the View the TUI opens on, a choice opened in place), **toasts** (`[x]`, moved from Display, [ADR-0027](../../../adr/0027-toasts-off-is-a-client-scoped-preference-and-errors-always-toast.md), with a **`[ test ]`** chip beside the checkbox: `t` while Toasts is selected, no row of its own, raises one Toast of each kind, see TUI-061), **locale** ([ADR-0021](../../../adr/0021-locale-owns-formatting-and-replaces-number-and-date-preferences.md), [ADR-0057](../../../adr/0057-the-configuration-files-sections-mirror-the-settings-pages.md)), a segmented row of **system** (`now en-AU`, the Locale it resolves to), en-AU, en-GB and en-US, never the pseudo-Locale, opened in place; `enter` writes `[General] locale` at once (system removes the key) and a note says it applies at the next start (TUI-062). **Data folder** (was ledger folder, `data`), where Ledger files (`.pldb`) are looked for and Documents kept and where `:open` and `:new` start, with a **`[ change… ]`** chip: `enter` opens the Data folder picker, a popup over the page that picks the folder it shows (TUI-064), writes `[General] data` at once and returns with a Success Toast (TUI-065); the folder already set writes nothing. A Locale or Data folder overridden by a flag, an environment variable or a higher file stays editable, with a note naming the override and the value in effect (TUI-063). Below them a THIS DEVICE box: the last ledger, which on start reopens, and the config file in use. |
| **Display** (TUI-032) | this device | Wholly this device ([ADR-0051](../../../adr/0051-colour-theme-appearance-and-date-style-are-client-scoped.md)): **Appearance** (light · dark · system), **Colour Theme** and **Date style** are Client-scoped Preferences ([ADR-0023](../../../adr/0023-colour-theme-preferences-and-theme-role-overrides.md)), the rest Configuration, so the rows carry no scope glyph. `enter` on Colour Theme opens the existing theme list popup. Desktop's Date format and Separator controls are replaced to follow [ADR-0021](../../../adr/0021-locale-owns-formatting-and-replaces-number-and-date-preferences.md): **Date style** (locale default · short · medium · long · iso) replaces date format, and there is no separator control. **Toasts** and the read-only **Locale** have moved to General. Status glyphs (unicode / ascii) carry over. TUI-only changes: **Row density** and **Hide sidebar** don't apply. **Terminal colours** (theme RGB / terminal palette, [ADR-0024](../../../adr/0024-tui-draws-colour-themes-in-rgb-with-opt-in-terminal-colours.md)) is added. Desktop's **Show keyboard navigation hints** becomes **hint bar**. The preview box redraws as you choose. |
| **AI Assistants** (TUI-034, TUI-102, TUI-096, TUI-097, TUI-098, TUI-099) | this device | Assistant Access only (Model providers are out of scope for map #1735), redrawn as the Desktop's D (#1828, [ADR-0076](../../../adr/0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md)): who each assistant is belongs to this device, what it may do to each Ledger's Permissions (TUI-100). Under the heading, the link line "what each assistant may do is set per ledger: this ledger › permissions · :settings permissions". The server row (`○ off`, `● on`, `■ not running` with its reason; the ownership check failing names the file and the `chmod 600` / `chmod 700` that fix it, `n` Unavailable and the file's assistants not listed, TUI-102), **reachable from** `this device only` with the dim line "assistants on this computer can connect; nothing on your network can", **port** and **address**, the full URL `http://127.0.0.1:<port>/mcp` (`127.0.0.1` is never a label), and the ASSISTANTS list, NAME · ADDED and the row's keys; no ACCESS or LAST USED column. Status is a glyph plus a word, never colour alone. An assistant from a layer above the user's file is an Override: its row names the file and `r` and `x` on it are refused with an Info Toast. Add assistant (TUI-096) asks only the name, fixed once added; it then shows the address and token once, `c` copies it, and ends with the pointer to Permissions for the Open Ledger. There is no Edit assistant. `x` revokes after a plain confirm that says each Ledger keeps its Permission. `r` opens Rotate token (TUI-097): "Rotate token for <name>? The current token stops working at once", `enter` rotate · `esc` cancel; the old token stops at once and the overlay then shows the new token once (TUI-098), and Done raises an Info Toast, "Rotated the token for <name>". `:assistants port` opens Change port (TUI-099), as 16y·port: a whole number from 1024 to 65535, the current port and anything else refused on the dim line under the field, and a warning that every assistant's saved address changes; with the server on, `enter` binds the new port first and, if it is in use, changes nothing and says why in place; with the port overridden by a flag or `PERSONAL_LEDGER_AI_ASSISTANTS__PORT`, the overlay shows the override note and writes nothing. |
| **Price sources** (TUI-087, TUI-088) | this device | After AI assistants. A Price Source and its API key are the same whichever Ledger is open, so the page belongs to the device, works with no Ledger open and names the configuration file on the hint bar's right. One list, A–Z with nothing pinned: NAME · SOURCE · VALUES · LAST UPDATED, every built-in (CoinGecko, Frankfurter, Yahoo Finance), every Custom source and Manual entry. VALUES names the open Ledger's units priced from each source (empty with no Ledger open), so the link to Units reads both ways. `n` adds a Custom source, `e` edits (a built-in keeps only its name and Updates), `d` deletes a Custom source after you type its name (drawn dim on a built-in), `t` tests it and writes nothing. Manual entry takes no keys. A source never fetched reads `✗ not fetched yet` in dim, not the accent. Two dim notes under the list say what a built-in allows and that the sources belong to this device. At X-Large (TUI-088) the pane follows the selected source as DESKTOP-140's does: price source, values, activity. |
| **Logs** (TUI-038) | this device · diagnostic | The level filter and `C clear logs` share one row. The log box takes the `Min(0)` and always draws the 1-col scrollbar. Lines are `[hh:mm:ss] <subsystem>: <message>`, newest first. |
| **About** (TUI-039) | — | "Built with Rust + ratatui + SQLite". Links are rows (`j/k`, `enter` opens in the browser, `y` copies). The copyright is pinned to the bottom. |
| **Ledger** (TUI-019/020, was General) | preferences · synced | Fields: ledger name, owner, financial year starts, base unit. Desktop's side-by-side THIS LEDGER summary sits below the fields as a 4-cell box. The editor (TUI-020) shows what the change does: for financial year, the resulting year range, the old value, and what it affects. Changing **base unit** goes through the guard (TUI-021). |
| **Units** (TUI-033) | ledger data | One UNITS block; the price sources moved to their own this device page. SOURCE names each unit's price source, and `s` opens Price sources with it selected. The base and default flags are drawn as outlined chips. A note for the selected unit states its usage, as Desktop's Edit unit (16c) does. Add, edit and delete reuse the TUI unit forms (TUI-028–031). |
| **Institutions** (TUI-040) | ledger data | INSTITUTION · ACCOUNT TYPES · UNIT · ACCOUNTS, A–Z, then a `selected` box naming the institution's accounts and the full account-type set (chosen types bright, the rest dim). Account types use **one enum** shared with the account form (savings · offset · credit card · loan · investment), fixing Desktop known inconsistency 3. Institution names are the stored names the Accounts page shows, fixing inconsistency 2. |
| **Accounts** (TUI-041) | ledger data | Grouped tables by type (BANK, CREDIT CARD, LOAN, INVESTMENT), each with a dim `type · count` label. NAME · INSTITUTION · UNIT · BALANCE, negatives in the accent. Net worth sits in the heading note. `enter` opens the account's ledger, as on Desktop. Add and edit reuse the TUI account form (TUI-007/008). |
| **Categories** (TUI-042) | ledger data | A tree per kind (EXPENSE, INCOME), with `▾`/`▸` on parents, `├`/`└` connectors and an `n subcategories` note. `→`/`←` expand and collapse. `n` adds a top-level category and `s` adds a subcategory under the selected row, replacing Desktop's `+ sub` row action. No spend or budget columns. Counts are derived (Desktop said "3 levels deep" with only 2 drawn). |
| **Tags** (TUI-043) | ledger data | A–Z with a 1-cell colour swatch and the name in bold. A likely duplicate carries `⚑ looks like a duplicate of "…"` in words plus an inline `m merge`. The box below says what the merge does before you press it. `x` removes, as on Desktop. The merge form is the Tags view's (TUI-025). |
| **Payees** (TUI-044) | ledger data | Desktop indexes Payees but never drew the page. This one follows its spec: NAME · CATEGORY (default) · MATCH RULES, A–Z, without count or spend columns. The `selected` box shows all match rules, the rename aliases ([ADR-0012](../../../adr/0012-payee-entity-with-rename-aliases.md)) and the default category. Draw the Desktop page from this when it's designed. |
| **Documents** (TUI-045) | ledger data | Document types in Documents type-filter order ([ADR-0031](../../../adr/0031-document-types-are-user-managed-ledger-data.md)): TYPE · TRACKS · REMIND · TAX YEAR · FILES. `J`/`K` reorder. The three Desktop notes become four dim lines under the table. |
| **Inventory** (TUI-046) | ledger data | A locations tree, NAME only, as Desktop's 16q. Location rows show the name and a muted "n areas · n items" note; Area rows are indented under them, name only. Address and cover are kept on the register in Inventory, not here. `n` new location (name and Unit only), `a` new area under the selected location, `J`/`K` reorder areas, `x` remove (asks where to move items). |
| **Permissions** (TUI-100, TUI-101) | this ledger | New in #1828 ([ADR-0076](../../../adr/0076-assistants-are-kept-in-personal-ledger-conf-by-name-and-each-ledger-keeps-its-assistant-permissions.md)), as DESKTOP-227, `:settings permissions`. The list (32 cols) on the left: every assistant on this device and every Assistant Permission whose name this device doesn't know (dim, `not on this device`), A–Z, each over a dim summary and last used on this Ledger. On the right, `<name> on this ledger`: one row per domain, **off · read · read & write**, read & write dim where the domain declares no write tool (choosing it raises an Info Toast), then **approve changes** (ask each time · don't ask, dim while no domain is on read & write), then `[ x remove from this ledger… ]`, only when the assistant has a Permission. An assistant with no Permission shows every domain off until a level is set. `x` opens the confirm (TUI-101): "Remove <name> from <ledger>? It loses every domain on this Ledger at once", the device keeping the assistant and its token; each change is one History entry, so `u` undoes it. With no Ledger open the page is dim and refused. |
| **Sync Server** (TUI-035) | this ledger · synced | Server URL, status, last sync, `s` sync now. `e` opens the Edit dialog (Desktop 16r/16s). Save stays disabled until a test passes, and a failed test names the cause in plain words. |
| **Backups** (TUI-036) | this ledger · local files | LOCAL and GIT BACKUP blocks. Git Backup commits a text dump of the Ledger plus its Documents through LFS, only to a private repository ([ADR-0033](../../../adr/0033-git-backup-pushes-a-text-dump-and-documents-to-a-private-repository.md)), so the block adds a **contents** row. `e` opens Set up Git backup (Desktop 16t) as an overlay like TUI-035. Its Test also checks visibility and LFS support. The commit-message prefix is a fixed dim chip. |
| **History** (TUI-037) | all devices | Same undo stack as Desktop 16u. Undone rows are dim and struck through above a reversed `▸ CURRENT STATE` marker band. The selected applied row reads `enter restore to here`. The area filter is a segmented row cycled with `f`. |

## TUI-021 — Base unit guard

Desktop's Ledger page changes base unit with a plain select. The TUI keeps the earlier draft's guard, because every reported total is converted again when it changes. The commit is cheap (one Preference write, synced as one Change Set, undoable with `u`), but the result can surprise you. The guard follows the Desktop's typed-delete convention (16d):

- Header: `base unit  aud → btc`, with `enter` on the right.
- Prose: transactions keep their own units, and reported totals are converted again.
- Facts, each a query: transactions (unchanged), accounts (how many are already in the new unit), how many months are converted again, and **missing prices** as a count *and* a range, in the accent. Then `syncs as one Change Set · u undoes it`.
- The fix is offered as a choice, not an error: `p` opens Settings › Price sources.
- **Type the unit code to confirm.** `enter` is dim until the text matches exactly.

## State

```
settings_view
  showing: Index | Page                                     // g s and :settings show Index
  selected: General | Display | AiAssistants | PriceSources | Logs | About                      // this device
      | Ledger | Units | Institutions | Accounts | Categories | Tags | Payees
      | Documents | Inventory | Permissions | SyncServer | Backups | History                     // this ledger
      // the index selection and the open page are one value: esc from a page lands on it,
      // and [ / ] and the picker move it. Remembered per session.
  page_state: per page — selected field/row, focused block, expanded tree nodes
  editor: None | Field { field, candidate, was }            // INSERT
  picker: None | Picker { selected }
  folder_picker: None | FolderPicker { path, cursor, return_to }   // TUI-064
  overlay: None | BaseUnitGuard { to, typed } | EditSyncServer | SetupGitBackup
         | AddProvider | EditProvider(id) | AddAssistant | the domain forms (unit, account, …)
```

The page order is one list, with each page's group, shared by the index page, the picker, the docked index and `[` / `]`, so they never drift. The group also decides which pages are refused with no Ledger open. Each page's description and label are Messages beside it.

The data is Desktop's (`preferences` / ledger data / `configuration`, see its State block). Don't cache counts: derive them on each draw from the same queries the domain views use.

## Style

Use theme roles, not the wireframe hex values:

| Role | Used here for |
| --- | --- |
| accent | the open field's border, missing prices, failed tests, link text |
| dim | labels, scope notes, the index descriptions, group headings and scope lines, the docked index's `▸` on the index page, this ledger rows with no Ledger open, `Settings ›` in the breadcrumb, the page under the picker, undone History rows, disabled hints |
| selection (reversed) | the selected index or picker row, the selected field or row on a page, the chosen segment, the History marker |
| header bar | the status line |

Never rely on colour alone. Scope is the group a page sits under, failures use `■` plus words, and disabled keys are named as disabled in the dialog's own note.

## Known gaps

1. **The Desktop mockup itself predates ADR-0021** on Display (it still shows date format and separators). The TUI follows the ADR. Raise the same correction on the Desktop package.
2. **AI Assistants and Git Backup** are decided in [ADR-0034](../../../adr/0034-ai-connections-are-per-client-and-assistant-access-starts-read-only.md) and [ADR-0033](../../../adr/0033-git-backup-pushes-a-text-dump-and-documents-to-a-private-repository.md). The Desktop mockup still shows Read & write as selectable and says Git backup "commits the store"; build to the ADRs.
3. **`bin-tui` still draws the retired two-pane groups layout** (`src/view/settings.rs`). Stage 1 of `CLAUDE_CODE.md` replaces it with the index page and page host.
4. **Window Sizes are decided in [ADR-0050](../../../adr/0050-the-tui-takes-the-desktops-window-sizes-in-columns.md)**, which also sets the 96 × 24 floor below which the Shell draws "terminal too small".
5. **Only TUI-049–057, TUI-060 and TUI-088 are drawn per size.** The other list pages follow TUI-056's pattern with the groups in the Desktop's DESKTOP-141–148 rows; the other form pages follow TUI-052.
6. **Only Ledger is drawn per size among the renamed pages.** TUI-049, TUI-050 and TUI-052 draw Ledger (was General); the new General page is drawn only at the floor (TUI-058, TUI-061–066) and follows TUI-052 at larger sizes, its hint bar's right side the full configuration file once the hints leave room.
7. **The index page's scope lines are drawn on TUI-047, TUI-059, TUI-051 and TUI-060.** Every other card that draws the docked index shows only its group headings, as the docked index always does.
8. **Open: a unit whose price source isn't on this device.** Price sources are this device's, but a unit's link to its source travels with the Ledger, so a Custom source added on one device is missing on the next. What Units and the fetch do then is not yet decided; see the Desktop README's Known inconsistencies 7.

## Files

- `Ledger TUI Settings.dc.html` — turn 4: TUI-047 and TUI-048, then General (TUI-058), General after Test (TUI-061), its Locale and Data folder states (TUI-062–065) and Settings with no Ledger open (TUI-059) and the other pages in index order (this device, then this ledger), at the 96-column floor. Price sources (TUI-087) follows AI Assistants. Turn 5: the Window Size cards TUI-049–057, TUI-060 and TUI-088 (Price sources at X-Large, drawn after Units' X-Large card since it replaces Units' old price source pane). Open through `mise run mockups`.
- `support.js` — runtime for the HTML file, not part of the deliverable.
- `CLAUDE_CODE.md` — the staged work plan for building this design in `bin-tui`.
