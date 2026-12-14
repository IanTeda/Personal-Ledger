# Commands

Press `:` in either app to open the command palette, type a Command and press `Enter` (see [Getting around](getting-around.md)). Both apps list the same Commands, with the same names, Arguments and keys. Each table below is one group of the palette's list.

## How to read the tables

- **Command**: the Command as you type it, with its Argument placeholder where it takes one: `<required>` or `[optional]`. `Tab` completes an Argument that names a record, and `Enter` needs the record's whole name, in any case: a name that matches none is refused on the palette's status line and nothing runs. A name with spaces is quoted when another Argument follows it (`tags merge "Work trip" Travel`). An optional Argument left out acts on the selected row or is asked for in a form. `—` means a key with no Command: you press it, and it isn't in the palette.
- **Shortcut key**: the key that does the same thing without the palette, on the screen the Command belongs to. `—` means no key.
- **Description**: the text the palette shows beside the Command, and in full on its description bar, above the keys, while the Command is selected.
- **Ledger**: whether the Command needs an Open Ledger.

A Command that can't run right now is still listed, drawn muted, and is **Unavailable**: selecting it shows `unavailable — <reason>` on the status line, and `Enter` does nothing. The reason is "No Ledger open" for a Command that needs one, or "not yet built" for one that app hasn't built yet.

Commands are named by one rule: every Command starts with its group's full plural noun (`accounts new`, `transactions`, `balance-checks`), never an abbreviation or a singular, verbs stay singular, and the Ledger-level and Shell Commands (`open`, `new`, `close`, `exit`, `help`) stay bare verbs. Below a table, **Naming rule** notes how the rule applies to that group.

## Ledger

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:open` | — | open a Ledger file | no |
| `:new` | — | create a Ledger file and open it | no |
| `:close` | — | close the Open Ledger | yes |
| `:exit` | `ctrl+w` | quit the app | no |

**Naming rule:** no change.

`:data` (change data folder), which both apps list today, is dropped from the palette: the Data folder is set with the `--data` flag, in the configuration file, or on Settings › General's **Data folder** row.

## Navigation and Help

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:help` | `?` | show every key and Command on this View | no |
| `:sidebar toggle` | `b` | show or hide the sidebar | no |
| — | `:` | open the command palette | no |
| — | `esc` | back out of a Dialog, a mode or a field | no |
| — | `enter` | open or choose the selected row | no |
| — | `a` | start typing in the focused field (Insert mode) | no |
| — | `tab` | move focus to the next pane | no |
| — | `shift+tab` | move focus to the previous pane | no |
| — | `u` | undo | yes |
| — | `ctrl+r` | redo | yes |
| — | `j` or `down` | move down a row | no |
| — | `k` or `up` | move up a row | no |
| — | `g g` or `home` | move to the first row | no |
| — | `G` or `end` | move to the last row | no |
| — | `ctrl+d` or `pagedown` | move down half a page | no |
| — | `ctrl+u` or `pageup` | move up half a page | no |

**Naming rule:** `sidebar toggle` is noun then verb, like `toasts toggle`. `sidebar` stays singular because there is only one sidebar.

`:search` and its `/` key, which the desktop has across every View today, are dropped: search may come back on a View that needs it, as that View's own key, not as a Command for every View.

`:focus-next`, `:focus-previous`, `:undo` and `:redo`, which the desktop lists today, are dropped from the palette: their keys stay, as the rows with no Command above.

## Toasts

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:toasts` | — | show this session's Toasts | no |
| `:toasts toggle` | — | show Toasts, or send them to the status line (Errors still show) | no |
| `:toasts test` | — | raise one Toast of each kind, a second apart | no |

**Naming rule:** no change. `:messages`, which both apps list today as a second name for `:toasts`, is dropped: a Command has one name.

`:dismiss` and `:dismiss all`, which both apps list today, are dropped from the palette, and so is `ctrl+l`, the key that dismisses every Toast: on the desktop each Toast's ✕ still dismisses it.

## Dashboard and the screens not yet built

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:dashboard` | `g d` | net worth and budget health | no |
| `:cash` | — | cash and bank balances | yes |
| `:credit-cards` | — | card balances | yes |
| `:investments` | — | holdings and returns | yes |
| `:loans` | — | what you owe on loans | yes |
| `:notifications` | — | durable notifications | yes |

**Naming rule:** no change. A screen not yet built still has its `g` jump and shows a placeholder (ADR-0065's 2026-12-02 amendment, #1605), so `g a`, `g c` and `g k` open the Accounts, Categories and Balance checks placeholders.

## Settings

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:settings` | `g s` | open the Settings index | no |
| `:settings general` | — | on start, start view, Toasts, language and data folder | no |
| `:settings display` | — | date format, row density, glyphs and colours | no |
| `:settings ai-assistants` | — | Assistants that read your Ledger, and the server they connect to | no |
| `:settings price-sources` | — | where prices come from, and their API keys | no |
| `:settings logs` | — | this run's log, filtered by level | no |
| `:settings about` | — | version, licence and where files are kept | no |
| `:settings ledger` | — | Ledger name, owner, financial year and base unit | yes |
| `:settings units` | — | the currencies and commodities the Ledger counts in | yes |
| `:settings institutions` | — | the banks and providers your Accounts are with | yes |
| `:settings accounts` | — | every Account, grouped by type | yes |
| `:settings categories` | — | the income and spending Category tree | yes |
| `:settings tags` | — | every Tag and how often it's used | yes |
| `:settings payees` | — | who you pay and who pays you | yes |
| `:settings documents` | — | Document Types and how Documents are filed | yes |
| `:settings inventory` | — | where your Items are kept | yes |
| `:settings permissions` | — | what each Assistant may do with this Ledger | yes |
| `:settings sync-server` | — | the Sync Server's address, access token and status | yes |
| `:settings backups` | — | back up, export and Git backup | yes |
| `:settings history` | — | every change to this Ledger, to undo or restore | yes |
| `:sync-server sync` | `s` | sync with the Sync Server now | yes |
| `:sync-server edit` | `e` | edit the Sync Server's address and access token | yes |
| `:backups create` | `B` | back up the Ledger now | yes |
| `:backups export` | `X` | export the Ledger as CSV | yes |
| `:backups edit-git` | `e` | set up or edit Git backup | yes |
| `:logs clear` | `c` | clear the log list | no |
| `:assistants new` | `n` | add an Assistant and show its token once | no |
| `:assistants revoke [assistant]` | `x` | revoke an Assistant, the selected one by default | no |
| `:assistants rotate [assistant]` | `r` | rotate an Assistant's token and show the new one once, the selected one by default | no |
| `:assistants server` | `s` | switch the Assistant server on or off | no |
| `:assistants log [assistant]` | `L` | turn an Assistant's Log Access on or off, the selected one by default | no |
| `:assistants port` | — | change the port the Assistant server listens on | no |
| `:price-sources new` | `n` | add a Price Source | no |
| `:price-sources edit` | `e` | edit the selected Price Source | no |
| `:price-sources delete` | `d` | delete the selected Custom Price Source | no |
| `:price-sources test` | `t` | test the selected Price Source | no |
| `:price-sources fetch` | `f` | fetch the price of every Unit on the selected Price Source now | yes |
| `:permissions approve` | `a` | switch the selected Assistant between Ask each time and Don't ask on this Ledger | yes |
| `:permissions remove [assistant]` | `x` | remove an Assistant's Permission from this Ledger, the selected one by default | yes |
| `:document-types new [name]` | `n` | add a Document Type | yes |
| `:document-types edit [document-type]` | `e` | edit a Document Type, the selected one by default | yes |
| `:document-types remove [document-type]` | `x` | remove a Document Type, the selected one by default | yes |
| `:locations new [name]` | `n` | add a Location | yes |
| `:locations edit [location]` | `e` | edit a Location, the selected one by default | yes |
| `:locations remove [location]` | `x` | remove a Location, the selected one by default | yes |
| `:areas new [location]` | `a` | add an Area to a Location, the selected one by default | yes |
| `:areas edit` | `e` | edit the selected Area | yes |
| `:areas remove` | `x` | remove the selected Area | yes |
| — | `[` | open the previous Settings page | no |
| — | `]` | open the next Settings page | no |
| — | `p` | pick a Settings page from a list | no |
| — | `l` or `right` | open the page under the index's cursor | no |
| — | `h` or `left` | go back to the Settings index | no |
| — | `t` | raise one Toast of each kind (on General's Toasts row) | no |
| — | `space` | flip the switch you're on (on Display) | no |
| — | `J` | move the selected Document Type down (on Documents) | yes |
| — | `K` | move the selected Document Type up (on Documents) | yes |
| — | `J` | move the selected Area down (on Inventory) | yes |
| — | `K` | move the selected Area up (on Inventory) | yes |
| — | `right` | expand the selected Location (on Inventory) | yes |
| — | `left` | collapse the selected Location (on Inventory) | yes |

**Naming rule:** each This ledger page with a domain behind it is also matched as `:<domain> settings`, a Command alias that runs the same Command and isn't listed as its own row. A page's own Commands start with the plural noun of what they manage (`sync-server`, `backups`, `logs`, `assistants`, `price-sources`, `document-types`, `locations`, `areas`) and sit in the Settings group. `sync-server` stays singular because a Ledger syncs with one Sync Server. Every Settings page is its own Command rather than an Argument to `:settings`. With no Ledger open, every This ledger page and action is Unavailable, "No Ledger open". The `:price-sources` Commands are the Desktop's: the TUI keeps its Price Sources on Units until its redesign, so it lists them not yet built. `:price-sources fetch` is the one Price Sources Command that needs an Open Ledger, since it fetches that Ledger's Units. `:assistants log` and its `L` are the Desktop's: the TUI captures no log and serves no device tools, so its AI assistants page shows no Log access row and it lists the Command and key not yet built.

`:set <field> [value]`, which the TUI lists today, is dropped: Settings fields are edited on their pages, and the Colour Theme and Colour Appearance have their own Commands below.

## Colour

**Agreed:** every row in this table is the one Command set.

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:colour-theme <name>` | — | use a Colour Theme | no |
| `:colour-appearance <choice>` | — | use the Light, Dark or System appearance | no |

**Naming rule:** `colour-theme` and `colour-appearance` are singular, like `sidebar`, because each device has one Colour Theme and one Colour Appearance chosen at a time. The glossary's Colour Theme avoids `theme` on its own, so the Desktop's `:theme …` and `:appearance …` go.

## Accounts

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:accounts` | `g a` | your Accounts grouped by type, with their Balances | yes |
| `:accounts new [name]` | `n` | add an Account | yes |
| `:accounts edit [account]` | `e` | edit an Account | yes |
| `:accounts delete [account]` | `d` | delete an Account and its Transactions | yes |
| `:accounts deactivate [account]` | `a` | hide an Account from new Transactions, keeping its history | yes |
| `:accounts reactivate [account]` | `r` | bring back a deactivated Account | yes |
| — | `enter` | open the selected Account's Transactions | yes |
| — | `z a` | show or hide deactivated Accounts | yes |
| — | `/` | filter the Accounts list | yes |
| — | `c` | record a Balance Check for the selected Account | yes |

**Naming rule:** the TUI's singular `account` becomes `accounts`. `off` and `on` become the glossary's `deactivate` and `reactivate`, the same verbs Units use. An action that works on one record takes one optional Argument naming it; run without one, it acts on the selected row.

`:accounts check <account> <amount> [date]`, which the TUI lists today, is dropped: recording a Balance Check is `:balance-checks new`, settled with the Balance checks group.

## Institutions

**Agreed:** every row in this table is the one Command set.

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:institutions new [name]` | `n` | add an Institution | yes |
| `:institutions edit [institution]` | `e` | edit an Institution | yes |
| `:institutions delete [institution]` | `d` | delete an Institution | yes |

**Naming rule:** no change. `:institutions`, which the desktop lists today, is dropped: `:settings institutions` is the page's one name.

## Units

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:units new [code]` | `n` | add a Unit | yes |
| `:units edit [unit]` | `e` | edit a Unit | yes |
| `:units delete [unit]` | `d` | delete a Unit, or deactivate one that's in use | yes |
| `:units reactivate [unit]` | `r` | bring back a deactivated Unit | yes |
| `:units set-base [unit]` | `B` | make a Unit the base Unit | yes |
| `:units set-price [unit]` | `p` | set a Unit's price by hand | yes |
| `:units fetch [unit]` | `f` | fetch a Unit's price now | yes |
| `:units fetch-all` | — | fetch every Unit's price now | yes |
| — | `enter` | open the selected Unit's prices | yes |
| — | `[` | look a month further back (in a Unit's prices) | yes |
| — | `]` | come a month forward again (in a Unit's prices) | yes |
| — | `z` | change the prices chart's grain (in a Unit's prices) | yes |
| — | `esc` | back to the Units table (from a Unit's prices) | yes |

**Naming rule:** the TUI's singular `unit` becomes `units`; `test-source` becomes `test`, the glossary's verb for a Price Source. `:units`, which both apps list today (the TUI's Units screen, `g u`), is dropped with its `g u`: Units live on Settings › Units, and `:settings units` is their one name. The Desktop's Units page has no Price Sources table, so it has no `:units test` and no `tab` between tables: Price Sources are tested and fetched on Settings › Price Sources (`:price-sources test`, `:price-sources fetch`). **TUI:** the TUI keeps its Price Sources table under Units until its redesign ([#805](https://github.com/IanTeda/Personal-Ledger/issues/805)), so there `:units test` (`t`, test the selected Price Source) and `tab` (move between the Units and the Price Sources) still work, and `f` on a Price Source row fetches every Unit on it.

## Categories

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:categories` | `g c` | your Categories as a tree, with their spending | yes |
| `:categories new [name]` | `n` | add a top-level Category | yes |
| `:categories new-child [name]` | `N` | add a Category under the selected one | yes |
| `:categories edit [category]` | `e` | edit a Category: its name, parent, type and monthly budget | yes |
| `:categories delete [category]` | `d` | delete a Category, moving its Splits to Uncategorised | yes |
| `:categories merge [category] [into]` | `m` | fold a Category into another, moving its Transactions | yes |
| `:categories deactivate [category]` | `a` | hide a Category from new Transactions, keeping its history | yes |
| `:categories reactivate [category]` | `r` | bring back a deactivated Category | yes |
| — | `right` | expand the selected Category | yes |
| — | `left` | collapse the selected Category | yes |

**Naming rule:** the TUI's singular `category` becomes `categories`; `archive` becomes the glossary's `deactivate`, with `reactivate` beside it, the verbs Accounts and Units use. `:categories merge` takes two Arguments, the Category merged away then the one kept, as `:tags merge` and Budgets' `budget-category` and `set-amount` take two.

`:categories move <category> <parent>` and `:categories rename <category> <name>`, which the TUI lists today, are dropped: a Category's parent and name are set in its edit form. `:categories tree [root]` is dropped: it printed a subtree for scripts, which the palette has no use for.

## Tags

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:tags` | — | every Tag with its totals | yes |
| `:tags new [name]` | `n` | add a Tag | yes |
| `:tags edit [tag]` | `e` | edit a Tag's name and colour | yes |
| `:tags remove [tag]` | `x` | remove a Tag, untagging its Transactions | yes |
| `:tags merge [tag] [into]` | `m` | fold a Tag into another, retagging its Transactions | yes |
| `:tags deactivate [tag]` | `a` | hide a Tag from new Transactions, keeping its history | yes |
| `:tags reactivate [tag]` | `r` | bring back a deactivated Tag | yes |
| — | `enter` | open the selected Tag's Transactions | yes |

**Naming rule:** the TUI's singular `tag` becomes `tags`; `delete` becomes the glossary's `remove`; `off` and `on` become `deactivate` and `reactivate`.

## Payees

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:payees` | — | who you pay and who pays you, with their totals | yes |
| `:payees new [name]` | `n` | add a Payee | yes |
| `:payees edit [payee]` | `e` | edit a Payee: its name, default Category and match rules | yes |
| `:payees delete [payee]` | `d` | delete a Payee, or deactivate one that's in use | yes |
| `:payees reactivate [payee]` | `r` | bring back a deactivated Payee | yes |
| — | `enter` | open the selected Payee's Transactions | yes |

**Naming rule:** the TUI's singular `payee` becomes `payees`; `off` and `on` become `deactivate` (inside `delete`) and `reactivate`, as Units have them.

`:payees rename <payee> <new>`, `:payees match <payee>` (and its `m`), `:payees match add <payee> <text>` and `:payees default <payee> <category>`, which the TUI lists today, are dropped: a Payee's name, match rules and default Category are all set in its edit form.

## Transactions and Import

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:transactions` | `g t` | your Transactions across every Account, newest first | yes |
| `:transactions new [account]` | `n` | add a Transaction | yes |
| `:transactions edit` | `e` | edit the selected Transaction | yes |
| `:transactions delete` | `d` | delete the selected Transaction, confirming by Payee and amount | yes |
| `:transactions filter` | `f` | filter the Transactions by Account, Status, date and text | yes |
| `:transactions import` | `i` | bring a bank statement's lines in as Transactions | yes |
| — | `enter` | open the selected Transaction | yes |
| — | `/` | search the Transactions list | yes |
| — | `F` | reset the Transactions filters | yes |
| — | `p` | Import: choose the selected row's Payee | yes |
| — | `c` | Import: choose the selected row's Category | yes |
| — | `n` | Import: make a new Payee from the selected row | yes |
| — | `r` | Import: remember the selected row's match rule | yes |
| — | `enter` | Import: continue to the next step, or commit | yes |
| — | `esc` | Import: cancel and write nothing | yes |

**Naming rule:** the TUI's `txn` becomes `transactions` and its `recent` is dropped (the group's noun opens the screen); the desktop's bare `import` becomes `transactions import`. `edit` and `delete` take no Argument and act on the selected row. The Import keys are the Import step's, shown in place of the Transactions list; the filter's own field keys (`tab`, `ctrl+enter`, `left` and `right`) are not listed, as a Dialog's are not.

## Balance checks

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:balance-checks` | `g k` | your Balance Checks by Account, and whether each agrees | yes |
| `:balance-checks new [account] [date] [balance]` | `n` | record what a statement says an Account's Balance is | yes |
| `:balance-checks edit` | `e` | edit the selected Balance Check | yes |
| `:balance-checks delete` | `d` | delete the selected Balance Check | yes |

**Naming rule:** the TUI's `check` becomes `balance-checks` and its `list` is dropped. `new`'s three Arguments are each optional: an Account is a record, a date and a balance are values.

`:balance-checks import <path.csv>` and its `i` key, which the TUI lists today, are dropped: a Balance Check comes in from a statement's Balance column during `:transactions import`, not from a file of its own.

## Bills

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:bills` | `g w` | your upcoming Bills and Bill Plans | yes |
| `:bills new [name]` | `n` | add a Bill Plan | yes |
| `:bills edit [bill-plan]` | `e` | edit a Bill Plan, the selected one by default | yes |
| `:bills pay` | `p` | pay the selected Bill, recording its Transaction | yes |
| `:bills skip` | `s` | skip the selected Bill, leaving no Transaction | yes |
| — | `enter` | open the selected Bill or Bill Plan | yes |
| — | `tab` | switch between the Schedule and the Planner | yes |
| — | `[` | show the month before | yes |
| — | `]` | show the month after | yes |
| — | `0` | show every month, or one again | yes |
| — | `f` | move to the next scope select | yes |
| — | `1` to `5` | show or hide Paid, Skipped, Overdue, Due and Upcoming Bills | yes |

**Naming rule:** a key that only moves around a screen (its tabs, period, scope and status toggles) is a key row, not a Command. A Bill Plan has a name, so `edit` takes one; a Bill Schedule entry has none, so `pay` and `skip` act on the selected row. The placeholder is `[bill-plan]`, since the glossary keeps "Bill" for the feature, not the entity.

## Budgets

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:budgets` | `g b` | your Budgets: each Category's month against its Category Limit | yes |
| `:budgets new [name]` | `n` | create a Budget | yes |
| `:budgets edit` | — | rename this Budget or change its on-budget Accounts | yes |
| `:budgets switch [budget]` | `B` | switch to another Budget | yes |
| `:budgets manage` | — | every Budget, to duplicate, make default or archive | yes |
| `:budgets duplicate` | — | copy this Budget with its amounts | yes |
| `:budgets set-default` | — | make this the Budget the Dashboard reads | yes |
| `:budgets archive` | — | archive this Budget, keeping its history | yes |
| `:budgets restore` | — | restore this archived Budget | yes |
| `:budgets budget-category [category] [amount]` | `c` | start budgeting a Category | yes |
| `:budgets set-amount [category] [amount]` | `e` | set a Category's Budget Amount for the month, the selected one by default | yes |
| `:budgets stop [category]` | `s` | stop budgeting a Category from this month | yes |
| `:budgets fill` | `f` | Fill a month from the one before or the 3-month average | yes |
| `:budgets export` | `x` | export the Budget History as CSV | yes |
| — | `enter` | open the selected Category | yes |
| — | `tab` | show the next tab | yes |
| — | `1`, `2`, `3` | show the Progress, Plan or History tab | yes |
| — | `[` | step the month or range back | yes |
| — | `]` | step the month or range forward | yes |
| — | `h` or `left` | Plan and History: move a month left | yes |
| — | `l` or `right` | Plan and History: move a month right | yes |
| — | `i` | Plan: edit the selected cell | yes |
| — | `r` | Plan: change the selected Category's Rollover | yes |
| — | `x` or `backspace` | Plan: clear the selected cell | yes |
| — | `0` | Plan: set the selected cell to zero | yes |

**Naming rule:** the TUI's singular `budget` becomes `budgets` and its `list` is dropped. `new`, `edit` and the Budget-wide Commands act on the Budget, the container; `budget-category`, `set-amount` and `stop` act on a Category Limit, taking the TUI's `new`, `edit` and `delete`. `stop` is the glossary's Stop, since nothing is deleted. The TUI's Budgets screen is redone with the TUI's redesign.

## Documents

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:documents` | `g f` | receipts, statements and what they prove | yes |
| `:documents inbox` | — | file the Documents waiting in the Inbox | yes |
| `:documents library` | — | browse the filed Documents | yes |
| `:documents add` | `a` | add a Document you already know the meaning of | yes |
| `:documents import` | `I` | import files into the Inbox | yes |
| `:documents edit` | `e` | edit the selected Document | yes |
| `:documents delete` | `d` | delete the selected Document, keeping its file | yes |
| `:documents accept-all` | `Y` | accept every Strong Suggested Link in the Inbox | yes |
| — | `i` | switch between the Inbox and the Library | yes |
| — | `enter` | open the selected Document | yes |
| — | `/` | search the Documents | yes |
| — | `y` | Inbox: accept the selected Document's Suggested Link | yes |
| — | `x` | Inbox: skip the selected Document | yes |
| — | `l` | link the selected Document to a record | yes |
| — | `L` | follow the selected Document's link | yes |
| — | `o` | show the selected Document's file in its folder | yes |
| — | `s` | change the sort | yes |
| — | `h` or `left` | move to the index | yes |
| — | `right` | move to the list | yes |

**Naming rule:** no change for the screen's Commands. The Document Types Commands (`:document-types new`, `edit`, `remove`) act on Settings › Documents, so they sit in the Settings group, named by what they manage, since `documents` is this screen's noun.

## Inventory

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:inventory` | — | what you own, by Location and Area | yes |

**Naming rule:** `:inventory` is the Inventory screen, and its Item Commands take its noun when the screen is built. Settings › Inventory's Commands (`:locations …`, `:areas …`) sit in the Settings group, named by what they manage.

## Reports

| Command | Shortcut key | Description | Ledger |
| --- | --- | --- | --- |
| `:reports` | — | net worth, spending and variance reports | yes |

**Naming rule:** the TUI's singular `report` becomes `reports` and its `list` is dropped. Its `:report account-balance`, `category-total`, `payee-total`, `budget-variance` and `balance-check-variance` are dropped until the Reports screen is designed and settles which reports it has.
