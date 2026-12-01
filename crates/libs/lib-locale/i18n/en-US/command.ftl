## The command palette's descriptions of the Commands the Shell's global keymap lists (`lib_shell::keymap`).

command-help = show every key on this View
command-search = search the View on show
command-toggle-rail = show or hide the rail
command-focus-next = move focus to the next zone
command-focus-previous = move focus to the previous zone
command-dismiss-toasts = dismiss every Toast
command-toast-history = show this session's Toasts
command-undo = undo
command-redo = redo
command-change-data-folder = Change data folder
command-jump-dashboard = net worth and budget health
command-jump-transactions = the transaction ledger
command-jump-documents = receipts, statements and what they prove
command-jump-notifications = durable notifications (not built yet)
command-jump-cash = cash and bank balances (not built yet)
command-jump-inventory = what you own (not built yet)
command-jump-loans = what you owe on loans (not built yet)
command-jump-credit-cards = card balances (not built yet)
command-jump-investments = holdings and returns (not built yet)
command-jump-bills = recurring and upcoming bills
command-jump-budgets = category limits and actuals
command-jump-reports = net worth and variance reports
command-jump-settings = ledger preferences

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
