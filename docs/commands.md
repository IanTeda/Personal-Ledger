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
| `:sidebar toggle` | `b` | show or hide the sidebar | no | Desktop | **Agreed.** Desktop only (the TUI has no sidebar to hide); Desktop today: `:toggle-rail`, "show or hide the rail"; its `[Keybindings]` key `toggle_rail` becomes `toggle_sidebar`, with no fallback |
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

The desktop has one Command per Settings page. The TUI has one `:settings [page]` Command, completing the page with `Tab`; its pages are listed here as the Argument you type.

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:settings` | `g s` | Desktop: ledger preferences · TUI: the Settings index, or one page by name | no | Both | Argument differs; description differs; TUI today: `:settings [page]` |
| `:settings general` | — | Desktop: open a Settings page · TUI: as `:settings` | no | Both | shared description |
| `:settings ledger` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings display` | — | Desktop: open a Settings page · TUI: as `:settings` | no | Both | shared description |
| `:settings units` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings institutions` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings accounts` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings categories` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings tags` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings payees` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings documents` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings inventory` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings ai-connections` | — | as `:settings` | no | TUI | TUI only |
| `:settings sync-server` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | shared description |
| `:settings data-backup` | — | Desktop: open a Settings page · TUI: as `:settings` | yes | Both | name differs; shared description; TUI today: `:settings backup` |
| `:settings history` | — | as `:settings` | yes | TUI | TUI only |
| `:settings tracing` | — | Desktop: open a Settings page · TUI: as `:settings` | no | Both | name differs; shared description; TUI today: `:settings logs` |
| `:settings about` | — | Desktop: open a Settings page · TUI: as `:settings` | no | Both | shared description |
| `:set <field> [value]` | `enter` | edit a Settings field in place, or save a value to it | no for a This device field, yes otherwise | TUI | TUI only |
| `:sync now` | `s` | sync with the Sync Server now | yes | TUI | TUI only |
| `:sync edit` | `e` | edit the Sync Server's address and access token | yes | TUI | TUI only |
| `:backup now` | `b` | back up the Ledger now | yes | TUI | TUI only |
| `:backup export` | `X` | export the Ledger as CSV | yes | TUI | TUI only |
| `:backup git` | `e` | set up Git backup | yes | TUI | TUI only; key clash (`e` is also `:sync edit`, on another page) |
| `:theme modernist` | — | use the Modernist colour theme | no | Desktop | desktop only |
| `:theme high-contrast` | — | use the High Contrast colour theme | no | Desktop | desktop only |
| `:theme catppuccin` | — | use the Catppuccin colour theme | no | Desktop | desktop only |
| `:theme gruvbox` | — | use the Gruvbox colour theme | no | Desktop | desktop only |
| `:theme nord` | — | use the Nord colour theme | no | Desktop | desktop only |
| `:appearance light` | — | use the Light appearance | no | Desktop | desktop only |
| `:appearance dark` | — | use the Dark appearance | no | Desktop | desktop only |
| `:appearance system` | — | use the System appearance | no | Desktop | desktop only |

**Naming rule:** `set`, `sync now`, `sync edit`, `backup now`, `backup export`, `backup git`, the five `theme …` and the three `appearance …` Commands sit in the Settings group without starting with `settings`. The page names differ between the apps (`data-backup` or `backup`, `tracing` or `logs`), and only the TUI has `ai-connections` and `history`.

The TUI's `:set` completes its `<field>` with `Tab` on `on-start`, `start-view`, `ledger-name`, `owner`, `fy-start`, `base`, `appearance`, `colour-theme`, `date-style`, `locale`, `terminal-colours`, `glyphs`, `toasts` and `hint-bar` (`data` is dropped with `:data`).

## Accounts

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:accounts` | — | Desktop: open Settings, Accounts · TUI: accounts grouped by type, per-unit subtotals, ledger | yes | Both | description differs; TUI today: `:account`; TUI key today: `g a` |
| `:accounts new <account name>` | `n` | Desktop: add an account: `accounts new <account name>` · TUI: add an account — opens the new popup, blank | yes | Both (the TUI only on its Accounts screen, ignoring the Argument) | Argument differs; description differs (the desktop writes its placeholder in the description); TUI today: `:account new <name> <type> <unit>` |
| `:accounts edit [account name]` | `e` | Desktop: edit an account by name, or the selected row · TUI: edit the highlighted account | yes | Both (the TUI only on the selected row) | Argument differs (optional in the desktop, which draws no placeholder); description differs; TUI today: `:account edit <acct>` |
| `:accounts delete [account name]` | `d` | Desktop: delete an account by name, or the selected row · TUI: delete — a non-empty account needs a same-unit transfer target | yes | Both (the TUI only on the selected row) | Argument differs (optional in the desktop, which draws no placeholder); description differs; TUI today: `:account delete <acct> [into <acct>]` |
| `:accounts off <account>` | `a` | is_active = 0 — hides it from the list unless za | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:account off <acct>` |
| `:accounts on <account>` | — | is_active = 1 — reverses account off | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:account on <acct>` |
| `:accounts check <account> <amount> [date]` | `b` | records a Balance Check, prints the variance | yes | Neither | TUI only; overlaps `:balance-checks new`; TUI today: `:account check <acct> <amount> [date]` |


## Institutions

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:institutions` | — | open Settings, Institutions | yes | Desktop | desktop only (the TUI reaches the page as `:settings institutions`) |
| `:institutions new` | `n` | add an Institution | yes | Desktop | desktop only |
| `:institutions edit` | `e` | edit the selected Institution | yes | Desktop | desktop only |
| `:institutions delete` | `d` | delete the selected Institution | yes | Desktop | desktop only |


## Units

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:units` | — | Desktop: open Settings, Units · TUI: Units screen with details, summary and prices | yes | Both | description differs; group differs (the TUI's header is Units & prices); TUI today: `:unit`; TUI key today: `g u` |
| `:units new` | `n` | Desktop: add a Unit · TUI: add a unit — code is permanent | yes | Both | Argument differs; description differs; TUI today: `:unit new <code> <type>` |
| `:units edit` | `e` | Desktop: edit the selected Unit · TUI: edit the highlighted unit | yes | Both | Argument differs; description differs; TUI today: `:unit edit <code>` |
| `:units delete` | `d` | Desktop: delete the selected Unit · TUI: delete — units in use can't be removed | yes | Both | Argument differs; description differs; TUI today: `:unit delete <code>` |
| `:units reactivate` | `r` | reactivate the selected Unit | yes | Desktop | desktop only |
| `:units set-base` | `B` | choose the base Unit | yes | Desktop | desktop only |
| `:units set-price` | `p` | set a price for the selected Unit | yes | Desktop | desktop only |
| `:units fetch` | `f` | fetch the selected Unit's or Price Source's prices now | yes | Desktop | desktop only |
| `:units fetch-all` | — | Desktop: fetch every Unit's price now · TUI: fetch the latest price of every Unit with a price source | yes | Both | description differs |
| `:units test-source` | `t` | test the selected price source | yes | Desktop | desktop only |
| `:units next-table` | `tab` | move between the Units and the price sources | yes | Desktop | desktop only |


## Categories

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:categories` | — | Desktop: open Settings, Categories · TUI: categories tree — direct vs rollup, spend and transactions | yes | Both | description differs; TUI today: `:category`; TUI key today: `g c` |
| `:categories new` | `n` | Desktop: add a Category · TUI: add a category — parent defaults to the tree selection | yes | Both (the TUI only on its Categories screen, ignoring the Argument) | Argument differs; description differs; TUI today: `:category new <name> [parent]` |
| `:categories new-child` | `N` | add a Category under the selected one | yes | Desktop | desktop only |
| `:categories edit` | `e` | Desktop: edit the selected Category · TUI: edit the highlighted category | yes | Both (the TUI only on the selected row) | Argument differs; description differs; TUI today: `:category edit <cat>` |
| `:categories delete` | `d` | delete the selected Category | yes | Desktop | desktop only (the TUI archives instead) |
| `:categories move <category> <parent>` | `m` | move — refuses cycles and a cross-root move with transactions | yes | TUI (selected row) | TUI only; TUI today: `:category move <cat> <parent>` |
| `:categories rename <category> <name>` | — | rename — nothing else references a category by name | yes | Neither | TUI only; TUI today: `:category rename <cat> <name>` |
| `:categories merge <from> <into>` | — | reassigns transactions to `<into>`, deletes `<from>` | yes | Neither | TUI only; TUI today: `:category merge <from> <into>` |
| `:categories archive <category>` | `a` | active = 0 — keeps every transaction and total | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:category archive <cat>` |
| `:categories tree [root]` | — | prints the subtree — scriptable/pipeable | yes | Neither | TUI only; TUI today: `:category tree [root]` |


## Tags

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:tags` | — | Desktop: open Settings, Tags · TUI: flat alphabetical list, summary box, lightweight delete | yes | Both | description differs; TUI today: `:tag`; TUI key today: `g g` (its row shows none) |
| `:tags new` | `n` | Desktop: add a Tag · TUI: add a tag — opens the new popup, blank | yes | Both (the TUI only on its Tags screen, ignoring the Argument) | Argument differs; description differs; TUI today: `:tag new <name>` |
| `:tags edit` | `e` | Desktop: edit the selected Tag · TUI: edit the highlighted tag | yes | Both (the TUI only on the selected row) | Argument differs; description differs; TUI today: `:tag edit <tag>` |
| `:tags remove` | `x` | Desktop: remove the selected Tag · TUI: arms the lightweight delete confirm — y on the list confirms | yes | Both (the TUI only on the selected row) | verb differs (`remove` or `delete`); Argument differs; description differs; TUI today: `:tag delete <tag>`; TUI key today: `d` |
| `:tags merge` | `m` | fold one Tag into another, retagging its Transactions | yes | Desktop | desktop only |
| `:tags off <tag>` | — | is_active = 0 — hides it from the list unless za | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:tag off <tag>` |
| `:tags on <tag>` | — | is_active = 1 — reverses tag off | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:tag on <tag>` |


## Payees

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:payees` | — | Desktop: open Settings, Payees · TUI: payees ranked by spend, curation flags, record, matches | yes | Both | description differs; TUI today: `:payee`; TUI key today: `g p` |
| `:payees new` | `n` | Desktop: add a Payee · TUI: add a payee — opens the new popup, blank | yes | Both (the TUI only on its Payees screen, ignoring the Argument) | Argument differs; description differs; TUI today: `:payee new <name>` |
| `:payees edit` | `e` | Desktop: edit the selected Payee · TUI: edit the highlighted payee | yes | Both (the TUI only on the selected row) | Argument differs; description differs; TUI today: `:payee edit <payee>` |
| `:payees delete` | `d` | Desktop: delete the selected Payee · TUI: opens the delete popup — the database refuses a referenced payee | yes | Both (the TUI only on the selected row) | Argument differs; description differs; TUI today: `:payee delete <payee>` |
| `:payees rename <payee> <new>` | — | rename — keeps the old name as a match | yes | Neither | TUI only; TUI today: `:payee rename <payee> <new>` |
| `:payees match <payee>` | `m` | rename matches — add/edit/remove, live resolution test | yes | TUI (selected row) | TUI only; TUI today: `:payee match <payee>` |
| `:payees match add <payee> <text>` | — | adds an exact-text match — refuses on cross-payee collision | yes | Neither | TUI only; TUI today: `:payee match add <payee> <text>` |
| `:payees default <payee> <category>` | — | sets the default category — pre-fills it on transaction entry | yes | Neither | TUI only; TUI today: `:payee default <payee> <category>` |
| `:payees off <payee>` | `a` | is_active = 0 — hides it from the list unless za | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:payee off <payee>` |
| `:payees on <payee>` | — | is_active = 1 — reverses payee off | yes | TUI (selected row) | TUI only; description shows a database column; TUI today: `:payee on <payee>` |


## Transactions and Import

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:transactions` | `g l` | Desktop: the transaction ledger · TUI: last 50 transactions, all accounts | yes | Desktop | description differs; TUI today: `:txn recent`; TUI key today: `g t` |
| `:transactions new` | `n` | Desktop: add a Transaction · TUI: add a transaction from anywhere | yes | Desktop | Argument differs; description differs; TUI today: `:txn new [account]`; TUI key today: `a` |
| `:transactions edit` | `e` | Desktop: edit the selected Transaction · TUI: edit the highlighted transaction | yes | Desktop | description differs; TUI today: `:txn edit` |
| `:transactions delete` | `d` | delete — confirms by payee and amount | yes | Neither | TUI only; TUI today: `:txn delete` |
| `:transactions filter` | `f` | filter the Transactions | yes | Desktop | desktop only |
| `:import` | — | import a bank statement (sample statement for now) | yes | Desktop | desktop only; not prefixed with its group's noun |


## Balance checks

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:balance-checks` | `g k` | balance checks and clearing | yes | Neither | TUI only; key clash (`g k` is Credit cards in the desktop); TUI today: `:check list` |
| `:balance-checks new <account> <date> <balance>` | `n` | record a balance check | yes | Neither | TUI only; TUI today: `:check new <account> <date> <balance>` |
| `:balance-checks edit` | `e` | edit the highlighted balance check | yes | Neither | TUI only; TUI today: `:check edit` |
| `:balance-checks delete` | `d` | delete the highlighted balance check | yes | Neither | TUI only; TUI today: `:check delete` |
| `:balance-checks import <path.csv>` | `i` | import balance checks from a CSV file | yes | Neither | TUI only; TUI today: `:check import <path.csv>` |


## Bills

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:bills` | `g w` | recurring and upcoming bills | yes | Desktop | desktop only |
| `:bills new` | `n` | add a Bill Plan | yes | Desktop | desktop only |
| `:bills edit` | `e` | edit the selected Bill Plan | yes | Desktop | desktop only |
| `:bills pay` | `p` | pay the selected Bill | yes | Desktop | desktop only |
| `:bills skip` | `s` | skip the selected Bill | yes | Desktop | desktop only |
| `:bills next-tab` | `tab` | switch between the Schedule and the Planner | yes | Desktop | desktop only |
| `:bills previous-period` | `[` | show the month before | yes | Desktop | desktop only |
| `:bills next-period` | `]` | show the month after | yes | Desktop | desktop only |
| `:bills all` | `0` | show every month, or one again | yes | Desktop | desktop only |
| `:bills filters` | `f` | move to the next scope select | yes | Desktop | desktop only |
| `:bills show-paid` | `1` | show or hide Paid Bills | yes | Desktop | desktop only |
| `:bills show-skipped` | `2` | show or hide Skipped Bills | yes | Desktop | desktop only |
| `:bills show-overdue` | `3` | show or hide Overdue Bills | yes | Desktop | desktop only |
| `:bills show-due` | `4` | show or hide Due Bills | yes | Desktop | desktop only |
| `:bills show-upcoming` | `5` | show or hide Upcoming Bills | yes | Desktop | desktop only |


## Budgets

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:budgets` | `g b` | Desktop: category limits and actuals · TUI: budgets vs actual for the period | yes | Desktop | Argument differs; description differs; TUI today: `:budget list [period]` |
| `:budgets new` | `n` | Desktop: create a budget · TUI: start tracking a category | yes | Desktop | Argument differs; description differs (the desktop creates a Budget, the TUI a Budget Limit); TUI today: `:budget new <category> <limit>` |
| `:budgets edit` | — | Desktop: rename this budget or change its accounts · TUI: change the limit or period | yes | Desktop | Argument differs; description differs (a Budget or a Budget Limit); TUI today: `:budget edit <category> [limit]`; TUI key today: `e` |
| `:budgets delete <category>` | `d` | stop tracking a category | yes | Neither | TUI only; TUI today: `:budget delete <category>` |
| `:budgets budget-category` | `c` | budget a category | yes | Desktop | desktop only (closest to the TUI's `budget new`) |
| `:budgets fill` | `f` | fill a month from the one before or the average | yes | Desktop | desktop only |
| `:budgets switch` | `B` | switch to another budget | yes | Desktop | desktop only |
| `:budgets manage` | — | every budget, with duplicate, default and archive | yes | Desktop | desktop only |
| `:budgets duplicate` | — | copy this budget with its amounts | yes | Desktop | desktop only |
| `:budgets set-default` | — | make this the budget the dashboard reads | yes | Desktop | desktop only |
| `:budgets archive` | — | archive this budget, keeping its history | yes | Desktop | desktop only |
| `:budgets restore` | — | restore this archived budget | yes | Desktop | desktop only |
| `:budgets next-tab` | `tab` | show the next tab | yes | Desktop | desktop only |
| `:budgets progress` | `1` | show the Progress tab | yes | Desktop | desktop only |
| `:budgets plan` | `2` | show the Plan tab | yes | Desktop | desktop only |
| `:budgets history` | `3` | show the History tab | yes | Desktop | desktop only |
| `:budgets previous-period` | `[` | step the month or range back | yes | Desktop | desktop only |
| `:budgets next-period` | `]` | step the month or range forward | yes | Desktop | desktop only |
| `:budgets export` | `x` | export the History table as CSV | yes | Desktop | desktop only |


## Documents

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:documents` | `g f` | receipts, statements and what they prove | yes | Desktop | desktop only |
| `:documents inbox` | — | file the Documents waiting in the Inbox | yes | Desktop | desktop only |
| `:documents library` | — | browse the filed Documents | yes | Desktop | desktop only |
| `:documents add` | `a` | add a Document you already know the meaning of | yes | Desktop | desktop only |
| `:documents import` | `I` | import files into the Inbox | yes | Desktop | desktop only |
| `:documents delete` | `d` | delete the selected Document, keeping its file | yes | Desktop | desktop only |
| `:documents accept-all` | `Y` | accept every strong Inbox match | yes | Desktop | desktop only |
| `:document-types new` | `n` | add a Document type | yes | Desktop | desktop only; not prefixed with its group's noun |
| `:document-types edit` | `e` | edit the selected Document type | yes | Desktop | desktop only; not prefixed with its group's noun |
| `:document-types remove` | `x` | remove the selected Document type | yes | Desktop | desktop only; not prefixed with its group's noun |

**Naming rule:** the three `document-types …` sit in the Documents group without starting with `documents`: either they move to a Document types group or take the `documents` prefix.

## Inventory

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:inventory` | `g o` | what you own (not built yet) | yes | Neither (the desktop opens an empty screen) | desktop only |
| `:inventory new` | `n` | add a Location | yes | Desktop (on Settings › Inventory) | desktop only |
| `:inventory edit` | `e` | edit the selected row | yes | Desktop (on Settings › Inventory) | desktop only |
| `:inventory remove` | `x` | remove the selected row | yes | Desktop (on Settings › Inventory) | desktop only |
| `:inventory add-area` | `a` | add an Area to the selected Location | yes | Desktop (on Settings › Inventory) | desktop only |


## Reports

| Command | Shortcut key | Description | Ledger | Runs today in | Flags |
| --- | --- | --- | --- | --- | --- |
| `:reports` | `g r` | Desktop: net worth and variance reports · TUI: spending report and charts | yes | Neither (the desktop opens an empty screen) | description differs; TUI today: `:report list` |
| `:reports account-balance` | — | every account's current balance | yes | Neither | TUI only; TUI today: `:report account-balance` |
| `:reports category-total` | — | spending by category over a range | yes | Neither | TUI only; TUI today: `:report category-total` |
| `:reports payee-total` | — | spending by payee over a range | yes | Neither | TUI only; TUI today: `:report payee-total` |
| `:reports budget-variance` | — | budgets vs actual for the current period | yes | Neither | TUI only; TUI today: `:report budget-variance` |
| `:reports balance-check-variance` | — | asserted vs computed balance, by check | yes | Neither | TUI only; TUI today: `:report balance-check-variance` |


## Notes on today's lists

- The desktop lists a screen's own Commands (`accounts new`, `bills pay`, …) only while a Ledger is open, since they come from the screens it has built.
- The TUI lists every Command whether it runs or not, and running one that isn't built shows "not yet built" on the status line. Its domain Commands other than Units run only on their own screen, against the selected row, and ignore a typed Argument.
- The TUI's `/` search (on its Accounts, Tags and Payees screens), `esc` back and `ctrl+c` quit are keys with no Command.
