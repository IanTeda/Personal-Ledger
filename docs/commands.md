# Commands

> **Draft under review.** This page lists every Command as the desktop app and the terminal app have it today, side by side, so the two can be brought onto one Command set. The flagged rows are what still differs. Until the review finishes, a name here may not be the name it ends up with.

Press `:` in either app to open the command palette, type a Command and press `Enter` (see [Getting around](getting-around.md)). Each table below is one group of the palette's list.

## How to read the tables

- **Command**: the Command as both apps will type it, named by the naming rule below, with its Argument placeholder where it takes one. Where an app types it differently today, **Flags** says how ("TUI today: …"). `—` means a key with no Command: you press it, and it isn't in the palette.
- **Shortcut key**: the key that does the same thing without the palette, on the screen the Command belongs to, the same in both apps. `—` means no key. Where the apps use different keys today, this column shows the desktop's (the TUI's for a Command only the TUI has) and **Flags** gives the other app's ("TUI key today: …"). Which key both settle on is the review's call.
- **Description**: the text the palette shows beside the Command. Where the two apps differ, both are given.
- **Ledger**: whether the Command needs an Open Ledger.
- **Runs today in**: which app does something real when you run it. A Command that runs in neither is listed but not yet built.
- **Flags**: how the two apps differ for this Command, separated by semicolons. `—` means they match.

Commands are named by the rule the review follows: every Command starts with its group's full plural noun (`accounts new`, `transactions`, `balance-checks`), never an abbreviation or a singular, verbs stay singular, and the Ledger-level and Shell Commands (`open`, `new`, `close`, `exit`, `help`) stay bare verbs. Below a table, **Naming rule** notes what the rule leaves open for that group.

## Ledger

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:open [path]` | — | open a Ledger file | no | Both | **Agreed.** A path opens that Ledger; no path opens the file explorer, and `Tab` completes the path (not yet built in either app). Desktop today: `:open`, no Argument, "open a ledger file" |
| `:new [path]` | — | create a Ledger file and open it | no | Both | **Agreed.** A path creates that Ledger; no path opens the file explorer, and `Tab` completes the path (not yet built in either app). Desktop today: `:new`, no Argument, "start a new ledger"; TUI today: `:new <path>`, the path required |
| `:close` | — | close the Open Ledger | yes | Both | **Agreed.** Desktop today: "close the open ledger" |
| `:exit` | `ctrl+w` | quit the app | no | Both | **Agreed.** In the Ledger group in both apps (the TUI's own Quit group goes); `ctrl+w` is the one quit key in both apps; TUI keys today: `Q` and `ctrl+c`, which both stop quitting |

**Naming rule:** no change.

`:data` (change data folder), which both apps list today, is dropped from the palette: the Data folder is set with the `--data` flag, in the configuration file, or on Settings › General's **Data folder** row.

## Navigation and Help

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:help` | `?` | show every key and Command on this View | no | Both | **Agreed.** In the Navigation and Help group in both apps; Desktop today: "show every key on this View"; TUI today: "browse every command", in its own Help group |
| `:sidebar toggle` | `b` | show or hide the sidebar | no | Desktop | **Agreed.** Desktop only (the TUI has no sidebar to hide); Desktop today: `:toggle-rail`, "show or hide the rail"; its `[Keybindings]` key `toggle_rail` becomes `sidebar_toggle`, with no fallback |
| — | `:` | open the command palette | no | Both | — |
| — | `esc` | back out of a Dialog, a mode or a field | no | Both | — |
| — | `enter` | open or choose the selected row | no | Both | — |
| — | `a` | start typing in the focused field (Insert mode) | no | Desktop | desktop only (the TUI's `a` is each screen's own key) |
| — | `tab` | move focus to the next pane | no | Desktop | the TUI's `tab` is each screen's own key; Desktop today: `:focus-next` |
| — | `shift+tab` | move focus to the previous pane | no | Desktop | the TUI's `shift+tab` is each screen's own key; Desktop today: `:focus-previous` |
| — | `u` | undo | yes | Desktop | desktop only; Desktop today: `:undo` |
| — | `ctrl+r` | redo | yes | Desktop | desktop only (the TUI's `ctrl+r` recalls the palette's history); Desktop today: `:redo` |
| — | `j` or `down` | move down a row | no | Both | — |
| — | `k` or `up` | move up a row | no | Both | — |
| — | `g g` or `home` | move to the first row | no | Both | — |
| — | `G` or `end` | move to the last row | no | Both | — |
| — | `ctrl+d` or `pagedown` | move down half a page | no | Both | the TUI only on its Units screen |
| — | `ctrl+u` or `pageup` | move up half a page | no | Both | the TUI only on its Units screen |

**Naming rule:** `sidebar toggle` is noun then verb, like `toasts toggle`. `sidebar` stays singular because there is only one sidebar.

`:search` and its `/` key, which the desktop has across every View today, are dropped: search may come back on a View that needs it, as that View's own key, not as a Command for every View.

`:focus-next`, `:focus-previous`, `:undo` and `:redo`, which the desktop lists today, are dropped from the palette: their keys stay, as the rows with no Command above.

## Toasts

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:toasts` | — | show this session's Toasts | no | Both | **Agreed.** |
| `:toasts toggle` | — | show Toasts, or send them to the status line (Errors still show) | no | Neither | **Agreed.** Replaces `:toasts on` and `:toasts off`, which both apps have today |
| `:toasts test` | — | raise one Toast of each kind, a second apart | no | Both | **Agreed.** TUI today: "… of each Kind …" |

**Naming rule:** no change. `:messages`, which both apps list today as a second name for `:toasts`, is dropped: a Command has one name.

`:dismiss` and `:dismiss all`, which both apps list today, are dropped from the palette, and so is `ctrl+l`, the key that dismisses every Toast: on the desktop each Toast's ✕ still dismisses it.

## Dashboard and the screens not yet built

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:dashboard` | `g d` | net worth and budget health | yes | Both | **Agreed.** Desktop today: needs no Ledger; TUI today: "financial position — the default view" |
| `:cash` | — | cash and bank balances | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; Desktop today: `g c`, an empty screen |
| `:credit-cards` | — | card balances | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; Desktop today: `g k`, an empty screen |
| `:investments` | — | holdings and returns | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; Desktop today: `g i`, an empty screen |
| `:loans` | — | what you owe on loans | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; Desktop today: `g n`, an empty screen |
| `:notifications` | — | durable notifications | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; Desktop today: `g a`, an empty screen |

**Naming rule:** no change. A screen not yet built gets no `g` jump until it is built, so `g c`, `g k` and `g a` stay the TUI's Categories, Balance checks and Accounts.

## Settings

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:settings` | `g s` | open the Settings index | no | Both | **Agreed.** No Argument: each page is its own Command below; TUI today: `:settings [page]`, "the Settings index, or one page by name"; Desktop today: "ledger preferences" |
| `:settings general` | — | on start, start view, Toasts, language and data folder | no | Both | **Agreed.** Desktop and TUI today: the shared "open a Settings page" |
| `:settings display` | — | date format, row density, glyphs and colours | no | Both | **Agreed.** Desktop and TUI today: the shared description |
| `:settings ai-connections` | — | AI providers and their API keys | no | TUI | **Agreed.** Joins the Desktop as Unavailable, "not yet built" |
| `:settings logs` | — | this run's log, filtered by level | no | Both | **Agreed.** Desktop today: `:settings tracing`, its page titled Tracing, which becomes Logs |
| `:settings about` | — | version, licence and where files are kept | no | Both | **Agreed.** Desktop and TUI today: the shared description |
| `:settings ledger` | — | Ledger name, owner, financial year and base unit | yes | Both | **Agreed.** Desktop and TUI today: the shared description |
| `:settings units` | — | the currencies and commodities the Ledger counts in | yes | Both | **Agreed.** Also `:units settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings institutions` | — | the banks and providers your Accounts are with | yes | Both | **Agreed.** Also `:institutions settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings accounts` | — | every Account, grouped by type | yes | Both | **Agreed.** Also `:accounts settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings categories` | — | the income and spending Category tree | yes | Both | **Agreed.** Also `:categories settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings tags` | — | every Tag and how often it's used | yes | Both | **Agreed.** Also `:tags settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings payees` | — | who you pay and who pays you | yes | Both | **Agreed.** Also `:payees settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings documents` | — | Document Types and how Documents are filed | yes | Both | **Agreed.** Also `:documents settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings inventory` | — | where your Items are kept | yes | Both | **Agreed.** Also `:inventory settings`, a Command alias. Desktop and TUI today: the shared description |
| `:settings sync-server` | — | the Sync Server's address, access token and status | yes | Both | **Agreed.** Desktop and TUI today: the shared description |
| `:settings backups` | — | back up, export and Git backup | yes | Both | **Agreed.** Desktop today: `:settings data-backup`, its page titled Data & backup; TUI today: `:settings backup`, its page titled Backup; both pages become Backups |
| `:settings history` | — | every change to this Ledger, to undo or restore | yes | TUI | **Agreed.** Joins the Desktop as Unavailable, "not yet built" |
| `:sync-server sync` | `s` | sync with the Sync Server now | yes | Neither | **Agreed.** Opens Settings › Sync server first; TUI today: `:sync now`; the Desktop's page has a Sync now button and no key |
| `:sync-server edit` | `e` | edit the Sync Server's address and access token | yes | TUI | **Agreed.** Opens Settings › Sync server first; TUI today: `:sync edit`; joins the Desktop |
| `:backups create` | `b` | back up the Ledger now | yes | Neither | **Agreed.** Opens Settings › Backups first; TUI today: `:backup now` |
| `:backups export` | `X` | export the Ledger as CSV | yes | Neither | **Agreed.** Opens Settings › Backups first; TUI today: `:backup export`; the Desktop's page has an Export ledger button and no key |
| `:backups edit-git` | `e` | set up or edit Git backup | yes | TUI | **Agreed.** Opens Settings › Backups first; TUI today: `:backup git`; joins the Desktop. `e` here and on Sync server don't clash: each is its own page's key |
| `:backups remove-api-keys` | `x` | remove every saved API key, after asking | yes | Desktop | **Agreed.** Desktop today: the `x` key only, no Command; joins the TUI as Unavailable, "not yet built" |
| `:logs clear` | `c` | clear the log list | no | Desktop | **Agreed.** Desktop today: the `c` key only, no Command; joins the TUI as Unavailable, "not yet built" |
| `:document-types new [name]` | `n` | add a Document Type | yes | Desktop | **Agreed.** Opens Settings › Documents first; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument, "add a Document type" |
| `:document-types edit [document-type]` | `e` | edit a Document Type, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Document Type names; opens Settings › Documents first; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument |
| `:document-types remove [document-type]` | `x` | remove a Document Type, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Document Type names; opens Settings › Documents first; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument |
| `:locations new [name]` | `n` | add a Location | yes | Desktop | **Agreed.** Opens Settings › Inventory first; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory new` |
| `:locations edit [location]` | `e` | edit a Location, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Location names; opens Settings › Inventory first; `e` runs this or `:areas edit` by the selected row; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory edit`, "edit the selected row" |
| `:locations remove [location]` | `x` | remove a Location, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Location names; opens Settings › Inventory first; `x` runs this or `:areas remove` by the selected row; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory remove`, "remove the selected row" |
| `:areas new [location]` | `a` | add an Area to a Location, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Location names; opens Settings › Inventory first; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory add-area` |
| `:areas edit` | `e` | edit the selected Area | yes | Desktop | **Agreed.** No Argument: Area names repeat across Locations; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory edit` |
| `:areas remove` | `x` | remove the selected Area | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built"; Desktop today: `:inventory remove` |
| — | `[` | open the previous Settings page | no | Both | — |
| — | `]` | open the next Settings page | no | Both | — |
| — | `p` | pick a Settings page from a list | no | Both | — |
| — | `l` or `right` | open the page under the index's cursor | no | Both | — |
| — | `h` or `left` | go back to the Settings index | no | Both | — |
| — | `t` | raise one Toast of each kind (on General's Toasts row) | no | Both | the same as `:toasts test` |
| — | `space` | flip the switch you're on (on Display) | no | Desktop | — |
| — | `J` | move the selected Document Type down (on Documents) | yes | Desktop | — |
| — | `K` | move the selected Document Type up (on Documents) | yes | Desktop | — |
| — | `J` | move the selected Area down (on Inventory) | yes | Desktop | — |
| — | `K` | move the selected Area up (on Inventory) | yes | Desktop | — |
| — | `right` | expand the selected Location (on Inventory) | yes | Desktop | — |
| — | `left` | collapse the selected Location (on Inventory) | yes | Desktop | — |

**Naming rule:** each This ledger page with a domain behind it is also matched as `:<domain> settings`, a Command alias that runs the same Command and isn't listed as its own row. A page's own Commands start with the plural noun of what they manage (`sync-server`, `backups`, `logs`, `document-types`, `locations`, `areas`) and sit in the Settings group. `sync-server` stays singular because a Ledger syncs with one Sync Server. Every Settings page is its own Command rather than an Argument to `:settings`. With no Ledger open, every This ledger page and action is Unavailable, "No Ledger open".

`:set <field> [value]`, which the TUI lists today, is dropped: Settings fields are edited on their pages, and the Colour Theme and Colour Appearance have their own Commands below.

## Colour

**Agreed:** every row in this table is the one Command set.

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:colour-theme <name>` | — | use a Colour Theme | no | Desktop | **Agreed.** `Tab` completes `modernist`, `high-contrast`, `catppuccin`, `gruvbox` and `nord`; with no Argument it opens Settings › Display; joins the TUI as Unavailable, "not yet built"; Desktop today: five Commands, `:theme modernist` … `:theme nord`, in the Settings group |
| `:colour-appearance <choice>` | — | use the Light, Dark or System appearance | no | Desktop | **Agreed.** `Tab` completes `light`, `dark` and `system`; with no Argument it opens Settings › Display; joins the TUI as Unavailable, "not yet built"; Desktop today: three Commands, `:appearance light`, `:appearance dark` and `:appearance system`, in the Settings group |

**Naming rule:** `colour-theme` and `colour-appearance` are singular, like `sidebar`, because each device has one Colour Theme and one Colour Appearance chosen at a time. The glossary's Colour Theme avoids `theme` on its own, so the Desktop's `:theme …` and `:appearance …` go.

## Accounts

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:accounts` | `g a` | your Accounts grouped by type, with their Balances | yes | TUI | **Agreed.** The Accounts screen, not Settings › Accounts (that is `:settings accounts`); Unavailable on the desktop, "not yet built", with no `g a` until it is; TUI today: `:account`; Desktop today: opens Settings › Accounts |
| `:accounts new [name]` | `n` | add an Account | yes | Both | **Agreed.** A name prefills the Account's name; opens the Accounts screen (TUI) or Settings › Accounts (desktop) first; Desktop today: the placeholder written in the description; TUI today: `:account new <name> <type> <unit>`, the Argument ignored |
| `:accounts edit [account]` | `e` | edit an Account | yes | Both | **Agreed.** `Tab` completes Account names; no Argument edits the selected row; TUI today: `:account edit <acct>`, the Argument ignored |
| `:accounts delete [account]` | `d` | delete an Account and its Transactions | yes | Both | **Agreed.** `Tab` completes Account names; the TUI's delete becomes the desktop's (the Account with its Transactions, once no Bill is paid from it), dropping its same-Unit transfer target; TUI today: `:account delete <acct> [into <acct>]` |
| `:accounts deactivate [account]` | `a` | hide an Account from new Transactions, keeping its history | yes | TUI | **Agreed.** Joins the desktop as Unavailable, "not yet built"; TUI today: `:account off <acct>`, on the selected row |
| `:accounts reactivate [account]` | `r` | bring back a deactivated Account | yes | TUI | **Agreed.** Joins the desktop as Unavailable, "not yet built"; `r` matches `:units reactivate`; TUI today: `:account on <acct>`, on the selected row, with no key |
| — | `enter` | open the selected Account's Transactions | yes | Desktop | — |
| — | `z a` | show or hide deactivated Accounts | yes | TUI | — |
| — | `/` | filter the Accounts list | yes | TUI | the Accounts screen's own key, not a Command for every View |
| — | `b` | record a Balance Check for the selected Account | yes | Neither | TUI key today; not yet built |

**Naming rule:** the TUI's singular `account` becomes `accounts`. `off` and `on` become the glossary's `deactivate` and `reactivate`, the same verbs Units use. An action that works on one record takes one optional Argument naming it; run without one, it acts on the selected row.

`:accounts check <account> <amount> [date]`, which the TUI lists today, is dropped: recording a Balance Check is `:balance-checks new`, settled with the Balance checks group.

## Institutions

**Agreed:** every row in this table is the one Command set.

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:institutions new [name]` | `n` | add an Institution | yes | Desktop | **Agreed.** Opens Settings › Institutions first; joins the TUI as Unavailable, "not yet built" |
| `:institutions edit [institution]` | `e` | edit an Institution | yes | Desktop | **Agreed.** `Tab` completes Institution names; joins the TUI as Unavailable, "not yet built" |
| `:institutions delete [institution]` | `d` | delete an Institution | yes | Desktop | **Agreed.** `Tab` completes Institution names; joins the TUI as Unavailable, "not yet built" |

**Naming rule:** no change. `:institutions`, which the desktop lists today, is dropped: `:settings institutions` is the page's one name.

## Units

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:units new [code]` | `n` | add a Unit | yes | Both | **Agreed.** A code prefills the Unit's code; opens Settings › Units first; TUI today: `:unit new <code> <type>` |
| `:units edit [unit]` | `e` | edit a Unit | yes | Both | **Agreed.** `Tab` completes Unit codes; TUI today: `:unit edit <code>` |
| `:units delete [unit]` | `d` | delete a Unit, or deactivate one that's in use | yes | Both | **Agreed.** `Tab` completes Unit codes; TUI today: `:unit delete <code>` |
| `:units reactivate [unit]` | `r` | bring back a deactivated Unit | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:units set-base [unit]` | `B` | make a Unit the base Unit | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:units set-price [unit]` | `p` | set a Unit's price by hand | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:units fetch [unit]` | `f` | fetch a Unit's price now, or every Unit on the selected Price Source | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:units fetch-all` | — | fetch every Unit's price now | yes | Both | **Agreed.** TUI today: "fetch the latest price of every Unit with a price source" |
| `:units test` | `t` | test the selected Price Source | yes | Desktop | **Agreed.** Desktop today: `:units test-source`; joins the TUI as Unavailable, "not yet built" |
| — | `tab` | move between the Units and the Price Sources | yes | Desktop | Desktop today: `:units next-table` |
| — | `enter` | open the selected Unit's prices | yes | Desktop | — |
| — | `[` | look a month further back (in a Unit's prices) | yes | Desktop | — |
| — | `]` | come a month forward again (in a Unit's prices) | yes | Desktop | — |
| — | `z` | change the prices chart's grain (in a Unit's prices) | yes | Desktop | — |
| — | `esc` | back to the Units table (from a Unit's prices) | yes | Desktop | — |

**Naming rule:** the TUI's singular `unit` becomes `units`; `test-source` becomes `test`, the glossary's verb for a Price Source. `:units`, which both apps list today (the TUI's Units screen, `g u`), is dropped with its `g u`: Units live on Settings › Units, and `:settings units` is their one name. `:units next-table` is dropped to its `tab` key.

## Categories

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:categories` | `g c` | your Categories as a tree, with their spending | yes | TUI | **Agreed.** The Categories screen, not Settings › Categories (that is `:settings categories`, also `:categories settings`); Unavailable on the desktop, "not yet built", with no `g c` until it is; TUI today: `:category`; Desktop today: opens Settings › Categories |
| `:categories new [name]` | `n` | add a top-level Category | yes | Both | **Agreed.** A name prefills the Category's name; opens Settings › Categories first; TUI today: `:category new <name> [parent]`, the Argument ignored, its parent the selection (that is now `new-child`) |
| `:categories new-child [name]` | `N` | add a Category under the selected one | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:categories edit [category]` | `e` | edit a Category: its name, parent, type and monthly budget | yes | Both | **Agreed.** `Tab` completes Categories by path (`Housing › Utilities`), since a name can repeat under different parents; TUI today: `:category edit <cat>`, the Argument ignored |
| `:categories delete [category]` | `d` | delete a Category, moving its Splits to Uncategorised | yes | Desktop | **Agreed.** `Tab` completes by path; joins the TUI as Unavailable, "not yet built" |
| `:categories merge [category] [into]` | `m` | fold a Category into another, moving its Transactions | yes | Neither | **Agreed.** `Tab` completes both by path; either left out is asked for in the merge Dialog, the source starting on the selected row; only two leaves of the same Category Type, Uncategorised never the source (a Refusal otherwise); its workflow and Dialogs are not yet designed; Unavailable in both apps, "not yet built"; TUI today: `:category merge <from> <into>` |
| `:categories deactivate [category]` | `a` | hide a Category from new Transactions, keeping its history | yes | TUI | **Agreed.** Joins the desktop as Unavailable, "not yet built"; TUI today: `:category archive <cat>`, on the selected row |
| `:categories reactivate [category]` | `r` | bring back a deactivated Category | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built" |
| — | `right` | expand the selected Category | yes | Desktop | — |
| — | `left` | collapse the selected Category | yes | Desktop | — |

**Naming rule:** the TUI's singular `category` becomes `categories`; `archive` becomes the glossary's `deactivate`, with `reactivate` beside it, the verbs Accounts and Units use. `:categories merge` is the one Command with two Arguments: the Category merged away, then the one kept.

`:categories move <category> <parent>` and `:categories rename <category> <name>`, which the TUI lists today, are dropped: a Category's parent and name are set in its edit form. `:categories tree [root]` is dropped: it printed a subtree for scripts, which the palette has no use for.

## Tags

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:tags` | — | every Tag with its totals | yes | Neither | **Agreed.** The Tags screen, not Settings › Tags (that is `:settings tags`, also `:tags settings`); Unavailable in both apps, "not yet built", with no `g` jump until it is; the TUI's Tags screen becomes a not yet built screen, built out with the desktop's; TUI today: `:tag`; Desktop today: opens Settings › Tags |
| `:tags new [name]` | `n` | add a Tag | yes | Both | **Agreed.** A name prefills the Tag's name; opens Settings › Tags first; TUI today: `:tag new <name>`, the Argument ignored |
| `:tags edit [tag]` | `e` | edit a Tag's name and colour | yes | Both | **Agreed.** `Tab` completes Tag names; TUI today: `:tag edit <tag>`, the Argument ignored |
| `:tags remove [tag]` | `x` | remove a Tag, untagging its Transactions | yes | Both | **Agreed.** `Tab` completes Tag names; TUI today: `:tag delete <tag>`, on `d` |
| `:tags merge [tag] [into]` | `m` | fold a Tag into another, retagging its Transactions | yes | Desktop | **Agreed.** `Tab` completes both; either left out is asked for in the Merge tags Dialog, the source starting on the selected row; joins the TUI as Unavailable, "not yet built" |
| `:tags deactivate [tag]` | `a` | hide a Tag from new Transactions, keeping its history | yes | TUI | **Agreed.** Joins the desktop as Unavailable, "not yet built"; TUI today: `:tag off <tag>`, on the selected row |
| `:tags reactivate [tag]` | `r` | bring back a deactivated Tag | yes | TUI | **Agreed.** Joins the desktop as Unavailable, "not yet built"; TUI today: `:tag on <tag>`, on the selected row |
| — | `enter` | open the selected Tag's Transactions | yes | Desktop | — |

**Naming rule:** the TUI's singular `tag` becomes `tags`; `delete` becomes the glossary's `remove`; `off` and `on` become `deactivate` and `reactivate`.

## Payees

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:payees` | — | who you pay and who pays you, with their totals | yes | Neither | **Agreed.** The Payees screen, not Settings › Payees (that is `:settings payees`, also `:payees settings`); Unavailable in both apps, "not yet built", with no `g p` until it is; the TUI's Payees screen becomes a not yet built screen, built out with the desktop's; TUI today: `:payee`, on `g p`; Desktop today: opens Settings › Payees |
| `:payees new [name]` | `n` | add a Payee | yes | Both | **Agreed.** A name prefills the Payee's name; opens Settings › Payees first; TUI today: `:payee new <name>`, the Argument ignored |
| `:payees edit [payee]` | `e` | edit a Payee: its name, default Category and match rules | yes | Both | **Agreed.** `Tab` completes Payee names; renaming keeps the old name as a match rule; TUI today: `:payee edit <payee>`, the Argument ignored |
| `:payees delete [payee]` | `d` | delete a Payee, or deactivate one that's in use | yes | Both | **Agreed.** `Tab` completes Payee names; the TUI's delete becomes the desktop's, which deactivates a Payee in use; TUI today: `:payee delete <payee>`, and `:payee off <payee>` on `a`, which goes |
| `:payees reactivate [payee]` | `r` | bring back a deactivated Payee | yes | Neither | **Agreed.** Opens the Reactivate payee Dialog directly; the desktop reaches it today only through `d` on an inactive Payee; Unavailable in both apps, "not yet built"; TUI today: `:payee on <payee>` |
| — | `enter` | open the selected Payee's Transactions | yes | Desktop | — |

**Naming rule:** the TUI's singular `payee` becomes `payees`; `off` and `on` become `deactivate` (inside `delete`) and `reactivate`, as Units have them.

`:payees rename <payee> <new>`, `:payees match <payee>` (and its `m`), `:payees match add <payee> <text>` and `:payees default <payee> <category>`, which the TUI lists today, are dropped: a Payee's name, match rules and default Category are all set in its edit form.

## Transactions and Import

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:transactions` | `g t` | your Transactions across every Account, newest first | yes | Desktop | **Agreed.** Unavailable in the TUI, "not yet built": its Transactions screen becomes a not yet built screen, with no `g t` until it is built; Desktop key today: `g l`, which goes (its rail hint and tests with it); TUI today: `:txn recent`, "last 50 transactions, all accounts" |
| `:transactions new [account]` | `n` | add a Transaction | yes | Desktop | **Agreed.** `Tab` completes Account names; an Account prefills the form's Account; joins the TUI as Unavailable, "not yet built"; TUI today: `:txn new [account]`, on `a` |
| `:transactions edit` | `e` | edit the selected Transaction | yes | Desktop | **Agreed.** No Argument: a Transaction has no name to complete; joins the TUI as Unavailable, "not yet built"; TUI today: `:txn edit` |
| `:transactions delete` | `d` | delete the selected Transaction, confirming by Payee and amount | yes | Neither | **Agreed.** No Argument; Unavailable in both apps, "not yet built"; TUI today: `:txn delete` |
| `:transactions filter` | `f` | filter the Transactions by Account, Status, date and text | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built" |
| `:transactions import [path]` | `i` | bring a bank statement's lines in as Transactions | yes | Desktop | **Agreed.** `Tab` completes file paths, as `:open` does; without a path it opens the file explorer; until statement files are read it loads the sample statement and ignores the path; joins the TUI as Unavailable, "not yet built"; Desktop today: `:import`, with no key |
| — | `enter` | open the selected Transaction | yes | Desktop | — |
| — | `/` | search the Transactions list | yes | Desktop | the Transactions screen's own key, not a Command for every View |
| — | `ctrl+r` | reset the Transactions filters | yes | Desktop | — |
| — | `p` | Import: choose the selected row's Payee | yes | Desktop | — |
| — | `c` | Import: choose the selected row's Category | yes | Desktop | — |
| — | `n` | Import: make a new Payee from the selected row | yes | Desktop | — |
| — | `r` | Import: remember the selected row's match rule | yes | Desktop | — |
| — | `enter` | Import: continue to the next step, or commit | yes | Desktop | — |
| — | `esc` | Import: cancel and write nothing | yes | Desktop | — |

**Naming rule:** the TUI's `txn` becomes `transactions` and its `recent` is dropped (the group's noun opens the screen); the desktop's bare `import` becomes `transactions import`. `edit` and `delete` take no Argument and act on the selected row. The Import keys are the Import step's, shown in place of the Transactions list; the filter's own field keys (`tab`, `ctrl+enter`, `left` and `right`) are not listed, as a Dialog's are not.

## Balance checks

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:balance-checks` | `g k` | your Balance Checks by Account, and whether each agrees | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built"; `g k` is held for it, with no jump in either app until it is built; the TUI's Balance checks screen becomes a not yet built screen; TUI today: `:check list` |
| `:balance-checks new [account] [date] [balance]` | `n` | record what a statement says an Account's Balance is | yes | Neither | **Agreed.** `Tab` completes Account names; any Argument left out is asked for in the form, the Account starting on the selected row; the Accounts screen's `b` does the same for the selected Account; Unavailable in both apps, "not yet built"; the mockups' long signature (DESKTOP-209, TUI-086) becomes this one; TUI today: `:check new <account> <date> <balance>` |
| `:balance-checks edit` | `e` | edit the selected Balance Check | yes | Neither | **Agreed.** No Argument; Unavailable in both apps, "not yet built"; TUI today: `:check edit` |
| `:balance-checks delete` | `d` | delete the selected Balance Check | yes | Neither | **Agreed.** No Argument; Unavailable in both apps, "not yet built"; TUI today: `:check delete` |

**Naming rule:** the TUI's `check` becomes `balance-checks` and its `list` is dropped. `new`'s three Arguments are each optional: an Account is a record, a date and a balance are values.

`:balance-checks import <path.csv>` and its `i` key, which the TUI lists today, are dropped: a Balance Check comes in from a statement's Balance column during `:transactions import`, not from a file of its own.

## Bills

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:bills` | `g w` | your upcoming Bills and Bill Plans | yes | Desktop | **Agreed.** Joins the TUI as Unavailable, "not yet built", with no `g w` there until it is built; Desktop today: "recurring and upcoming bills" |
| `:bills new [name]` | `n` | add a Bill Plan | yes | Desktop | **Agreed.** A name prefills the form's name; joins the TUI as Unavailable, "not yet built" |
| `:bills edit [bill-plan]` | `e` | edit a Bill Plan, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Bill Plan names; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument, "edit the selected Bill Plan" |
| `:bills pay` | `p` | pay the selected Bill, recording its Transaction | yes | Desktop | **Agreed.** No Argument: a Bill Schedule entry has no name to complete; joins the TUI as Unavailable, "not yet built"; Desktop today: "pay the selected Bill" |
| `:bills skip` | `s` | skip the selected Bill, leaving no Transaction | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built"; Desktop today: "skip the selected Bill" |
| — | `enter` | open the selected Bill or Bill Plan | yes | Desktop | — |
| — | `tab` | switch between the Schedule and the Planner | yes | Desktop | Desktop today: `:bills next-tab` |
| — | `[` | show the month before | yes | Desktop | Desktop today: `:bills previous-period` |
| — | `]` | show the month after | yes | Desktop | Desktop today: `:bills next-period` |
| — | `0` | show every month, or one again | yes | Desktop | Desktop today: `:bills all` |
| — | `f` | move to the next scope select | yes | Desktop | Desktop today: `:bills filters` |
| — | `1` to `5` | show or hide Paid, Skipped, Overdue, Due and Upcoming Bills | yes | Desktop | Desktop today: `:bills show-paid`, `show-skipped`, `show-overdue`, `show-due` and `show-upcoming` |

**Naming rule:** a key that only moves around a screen (its tabs, period, scope and status toggles) is a key row, not a Command. A Bill Plan has a name, so `edit` takes one; a Bill Schedule entry has none, so `pay` and `skip` act on the selected row. The placeholder is `[bill-plan]`, since the glossary keeps "Bill" for the feature, not the entity.

## Budgets

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:budgets` | `g b` | your Budgets: each Category's month against its Category Limit | yes | Desktop | **Agreed.** Unavailable in the TUI, "not yet built": its Budgets screen becomes a not yet built screen, with no `g b` until it is rebuilt; Desktop today: "category limits and actuals"; TUI today: `:budget list [period]`, "budgets vs actual for the period", whose `[period]` goes (the period is stepped with `[` and `]`) |
| `:budgets new [name]` | `n` | create a Budget | yes | Desktop | **Agreed.** A name prefills the form; joins the TUI as Unavailable, "not yet built"; TUI today: `:budget new <category> <limit>`, which made a Category Limit and becomes `:budgets budget-category` |
| `:budgets edit` | — | rename this Budget or change its on-budget Accounts | yes | Desktop | **Agreed.** No Argument: acts on the Budget showing; joins the TUI as Unavailable, "not yet built"; TUI today: `:budget edit <category> [limit]`, which becomes `:budgets set-amount` |
| `:budgets switch [budget]` | `B` | switch to another Budget | yes | Desktop | **Agreed.** `Tab` completes Budget names; without one it opens the Switcher; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument |
| `:budgets manage` | — | every Budget, to duplicate, make default or archive | yes | Desktop | **Agreed.** joins the TUI as Unavailable, "not yet built"; Desktop today: "every budget, with duplicate, default and archive" |
| `:budgets duplicate` | — | copy this Budget with its amounts | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built" |
| `:budgets set-default` | — | make this the Budget the Dashboard reads | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built" |
| `:budgets archive` | — | archive this Budget, keeping its history | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built" |
| `:budgets restore` | — | restore this archived Budget | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built" |
| `:budgets budget-category [category] [amount]` | `c` | start budgeting a Category | yes | Desktop | **Agreed.** `Tab` completes Expense Category names; any Argument left out is asked for in the form; joins the TUI as Unavailable, "not yet built"; Desktop today: no Arguments, "budget a category"; TUI today: `:budget new <category> <limit>` |
| `:budgets set-amount [category] [amount]` | `e` | set a Category's Budget Amount for the month, the selected one by default | yes | Desktop | **Agreed.** `Tab` completes Expense Category names; becomes a listed Command on the desktop (today the hidden `e` key on Progress); joins the TUI as Unavailable, "not yet built"; TUI today: `:budget edit <category> [limit]` |
| `:budgets stop [category]` | `s` | stop budgeting a Category from this month | yes | Desktop | **Agreed.** `Tab` completes budgeted Category names; nothing is deleted (the glossary's Stop); becomes a listed Command on the desktop (today the hidden `s` key on Progress); joins the TUI as Unavailable, "not yet built"; TUI today: `:budget delete <category>`, "stop tracking a category" |
| `:budgets fill` | `f` | Fill a month from the one before or the 3-month average | yes | Desktop | **Agreed.** On the Plan tab; joins the TUI as Unavailable, "not yet built"; Desktop today: "fill a month from the one before or the average" |
| `:budgets export` | `x` | export the Budget History as CSV | yes | Desktop | **Agreed.** On the History tab; no path, as `:backups export` takes none; joins the TUI as Unavailable, "not yet built"; Desktop today: "export the History table as CSV" |
| — | `enter` | open the selected Category | yes | Desktop | — |
| — | `tab` | show the next tab | yes | Desktop | Desktop today: `:budgets next-tab` |
| — | `1`, `2`, `3` | show the Progress, Plan or History tab | yes | Desktop | Desktop today: `:budgets progress`, `plan` and `history` |
| — | `[` | step the month or range back | yes | Desktop | Desktop today: `:budgets previous-period` |
| — | `]` | step the month or range forward | yes | Desktop | Desktop today: `:budgets next-period` |
| — | `h` or `left` | Plan and History: move a month left | yes | Desktop | — |
| — | `l` or `right` | Plan and History: move a month right | yes | Desktop | — |
| — | `i` | Plan: edit the selected cell | yes | Desktop | — |
| — | `r` | Plan: change the selected Category's Rollover | yes | Desktop | — |
| — | `x` or `backspace` | Plan: clear the selected cell | yes | Desktop | `x` is History's export, each its own tab's key |
| — | `0` | Plan: set the selected cell to zero | yes | Desktop | — |

**Naming rule:** the TUI's singular `budget` becomes `budgets` and its `list` is dropped. `new`, `edit` and the Budget-wide Commands act on the Budget, the container; `budget-category`, `set-amount` and `stop` act on a Category Limit, taking the TUI's `new`, `edit` and `delete`. `stop` is the glossary's Stop, since nothing is deleted. The TUI's Budgets screen is redone with the TUI's redesign.

## Documents

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:documents` | `g f` | receipts, statements and what they prove | yes | Desktop | **Agreed.** joins the TUI as Unavailable, "not yet built", with no `g f` there until it is built |
| `:documents inbox` | — | file the Documents waiting in the Inbox | yes | Desktop | **Agreed.** Opens the Documents screen on the Inbox from anywhere; joins the TUI as Unavailable, "not yet built" |
| `:documents library` | — | browse the filed Documents | yes | Desktop | **Agreed.** Opens the Documents screen on the Library from anywhere; joins the TUI as Unavailable, "not yet built" |
| `:documents add [path]` | `a` | add a Document you already know the meaning of | yes | Desktop | **Agreed.** `Tab` completes file paths; without a path it opens the file explorer; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument |
| `:documents import [path]` | `I` | import files into the Inbox | yes | Desktop | **Agreed.** `Tab` completes file paths; without a path it opens the file explorer, as `:transactions import` does; joins the TUI as Unavailable, "not yet built"; Desktop today: no Argument |
| `:documents edit` | `e` | edit the selected Document | yes | Desktop | **Agreed.** No Argument: Titles aren't unique; becomes a listed Command on the desktop (today the hidden `e` key); joins the TUI as Unavailable, "not yet built" |
| `:documents delete` | `d` | delete the selected Document, keeping its file | yes | Desktop | **Agreed.** No Argument; joins the TUI as Unavailable, "not yet built" |
| `:documents accept-all` | `Y` | accept every Strong Suggested Link in the Inbox | yes | Desktop | **Agreed.** joins the TUI as Unavailable, "not yet built"; Desktop today: "accept every strong Inbox match" |
| — | `i` | switch between the Inbox and the Library | yes | Desktop | — |
| — | `enter` | open the selected Document | yes | Desktop | — |
| — | `/` | search the Documents | yes | Desktop | the Documents screen's own key, not a Command for every View |
| — | `y` | Inbox: accept the selected Document's Suggested Link | yes | Desktop | — |
| — | `x` | Inbox: skip the selected Document | yes | Desktop | — |
| — | `l` | link the selected Document to a record | yes | Desktop | — |
| — | `L` | follow the selected Document's link | yes | Desktop | — |
| — | `o` | show the selected Document's file in its folder | yes | Desktop | — |
| — | `s` | change the sort | yes | Desktop | — |
| — | `h` or `left` | move to the index | yes | Desktop | — |
| — | `right` | move to the list | yes | Desktop | — |

**Naming rule:** no change for the screen's Commands. The Document Types Commands (`:document-types new`, `edit`, `remove`) act on Settings › Documents, so they sit in the Settings group, named by what they manage, since `documents` is this screen's noun.

## Inventory

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:inventory` | — | what you own, by Location and Area | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built", with no `g` jump until it is built; Desktop today: `g o`, an empty screen, "what you own (not built yet)" |

**Naming rule:** `:inventory` is the Inventory screen, and its Item Commands take its noun when the screen is built. Settings › Inventory's Commands (`:locations …`, `:areas …`) sit in the Settings group, named by what they manage; today the desktop lists them as `:inventory new`, `edit`, `remove` and `add-area`.

## Reports

**Agreed:** every row in this table is the one Command set (keys with no Command included).

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:reports` | — | net worth, spending and variance reports | yes | Neither | **Agreed.** Unavailable in both apps, "not yet built", with no `g` jump until it is built; the TUI's Reports screen becomes a not yet built screen; Desktop today: `g r`, an empty screen, "net worth and variance reports"; TUI today: `:report list`, "spending report and charts" |

**Naming rule:** the TUI's singular `report` becomes `reports` and its `list` is dropped. Its `:report account-balance`, `category-total`, `payee-total`, `budget-variance` and `balance-check-variance` are dropped until the Reports screen is designed and settles which reports it has.

## Notes on today's lists

- The desktop lists a screen's own Commands (`accounts new`, `bills pay`, …) only while a Ledger is open, since they come from the screens it has built.
- The TUI lists every Command whether it runs or not, and running one that isn't built shows "not yet built" on the status line. Its domain Commands other than Units run only on their own screen, against the selected row, and ignore a typed Argument.
- The TUI's `/` search (on its Accounts, Tags and Payees screens), `esc` back and `ctrl+c` quit are keys with no Command.
