## The command palette's descriptions of the Commands the Shell's global keymap lists (`lib_shell::keymap`).

command-open = open a Ledger file
command-new = create a Ledger file and open it
command-close = close the Open Ledger
command-exit = quit the app
command-help = show every key and Command on this View
command-sidebar-toggle = show or hide the sidebar
command-toast-history = show this session's Toasts
command-toasts-toggle = show Toasts, or send them to the status line (Errors still show)
command-toasts-test = raise one Toast of each kind, a second apart
command-jump-dashboard = net worth and budget health
command-jump-transactions = your Transactions across every Account, newest first
command-jump-documents = receipts, statements and what they prove
command-jump-notifications = durable notifications
command-jump-cash = cash and bank balances
command-jump-inventory = what you own, by Location and Area
command-jump-loans = what you owe on loans
command-jump-credit-cards = card balances
command-jump-investments = holdings and returns
command-jump-bills = your upcoming Bills and Bill Plans
command-jump-budgets = your Budgets: each Category's month against its Category Limit
command-jump-reports = net worth, spending and variance reports
command-jump-settings = ledger preferences
command-jump-accounts = your Accounts grouped by type, with their Balances
command-jump-categories = your Categories as a tree, with their spending
command-jump-tags = every Tag with its totals
command-jump-payees = who you pay and who pays you, with their totals
command-jump-balance-checks = your Balance Checks by Account, and whether each agrees

## The status line's example of `open`'s and `new`'s path Argument before one is typed.

command-argument-path-preview = ~/ledgers/household.pldb

## The command palette's group headers (`lib_shell::palette::CommandGroup`), one per table of
## `docs/commands.md`, in sentence case; a Client may draw them upper case.

palette-group-ledger = Ledger
palette-group-navigation = Navigation and help
palette-group-toasts = Toasts
palette-group-screens = Dashboard
palette-group-settings = Settings
palette-group-colour = Colour
palette-group-accounts = Accounts
palette-group-institutions = Institutions
palette-group-units = Units
palette-group-categories = Categories
palette-group-tags = Tags
palette-group-payees = Payees
palette-group-transactions = Transactions and import
palette-group-balance-checks = Balance checks
palette-group-bills = Bills
palette-group-budgets = Budgets
palette-group-documents = Documents
palette-group-inventory = Inventory
palette-group-reports = Reports

## Why an Unavailable Command can't run (`lib_shell::palette::Unavailable`), and the palette's
## status line while one is selected. `$reason` is one of the two reasons.

palette-unavailable-no-open-ledger = No Ledger open
palette-unavailable-not-yet-built = not yet built
palette-unavailable = unavailable — { $reason }

## Below the palette's rows while more are scrolled out of view. `$count` is how many.

palette-more-below = … { $count } more below

## The palette's status line when an Argument names no record of its kind
## (`lib_viper::keymap::RecordKind`), one per kind. `$name` is the name as typed.

palette-no-account-named = no account named "{ $name }"
palette-no-category-named = no category named "{ $name }"
palette-no-unit-named = no unit named "{ $name }"
palette-no-tag-named = no tag named "{ $name }"
palette-no-payee-named = no payee named "{ $name }"
palette-no-location-named = no location named "{ $name }"
palette-no-institution-named = no institution named "{ $name }"
palette-no-budget-named = no budget named "{ $name }"
palette-no-bill-plan-named = no bill plan named "{ $name }"
palette-no-document-type-named = no document type named "{ $name }"
