## The Categories module's Messages, read by its Presenters. Each Client composes this layer into
## its Locale; no Client catalogue keeps a copy. Column labels other screens share (Name, Type,
## Actions) and the Category Toasts come from the shared layer.

## The Settings page (2i): its kickers over the Expense and Income tables, the heading's meta, a
## parent row's note and its row actions. `$count` and `$levels` are plural-selector numbers.

categories-summary = { $count ->
    [one] { $count } category
   *[other] { $count } categories
} · { $levels ->
    [one] { $levels } level
   *[other] { $levels } levels
} deep
categories-kicker-expense = expense · { $count }
categories-kicker-income = income · { $count }
categories-add-button = + Add category
categories-subcount = { $count ->
    [one] { $count } subcategory
   *[other] { $count } subcategories
}
categories-row-sub = + sub
categories-row-edit = edit
categories-row-delete = delete
categories-note = Categories nest to any depth; only leaf categories can be picked on a transaction. Budget and spending figures live in Budgets and Reports; this is just the list you manage.

## The status line: a Delete asked of a parent.

categories-status-delete-children-first = delete or move its children first
categories-status-uncategorised-no-children = Uncategorised is fixed, so it takes no subcategories

## The page's legend.

categories-hint-row = row
categories-hint-expand = expand
categories-hint-edit = edit
categories-hint-delete = delete
categories-hint-new = new
categories-hint-sub = sub

## The Add and Edit category Dialogs (5b, 5c). Uncategorised's Edit opens with Name, Parent and
## Type read-only. `$parent` is the parent's name and `$kind` its type,
## one of the two type Messages below.

categories-add-title = Add category
categories-add-submit = Add category
categories-edit-title = Edit category
categories-edit-submit = Save
categories-name-placeholder = e.g. Subscriptions
categories-name-taken = Another category under that parent already has this name.
categories-type-expense = expense
categories-type-income = income
categories-field-parent = Parent category
categories-field-optional = (optional)
categories-parent-none = — none, top level —
categories-field-monthly-budget = Monthly budget
categories-budget-placeholder = leave blank to track only
categories-notice-default = Picking a parent will lock the type control to the parent's type.
categories-notice-nested = Nesting under { $parent } inherits its type ({ $kind }) — the type control locks once a parent is picked.
categories-notice-parent-stop = { $category }' budget stops from { $month } in { $budgets ->
    [one] { $budgets } budget
   *[other] { $budgets } budgets
} — a parent shows the sum of its children's budgets.
categories-notice-handover = { $category }' { $rows } move to { $child }.
categories-handover-this-category = this category
categories-handover-splits = { $count ->
    [one] { $count } Split
   *[other] { $count } Splits
}
categories-handover-bill-plans = { $count ->
    [one] { $count } Bill Plan
   *[other] { $count } Bill Plans
}
categories-handover-payee-defaults = { $count ->
    [one] { $count } Payee default
   *[other] { $count } Payee defaults
}
categories-type-in-use = { $category } can't become { $kind }: { $uses } use its Categories.
# When `$uses` names a single Budget or Bill Plan, so the verb agrees with it.
categories-type-in-use-single = { $category } can't become { $kind }: { $uses } uses its Categories.
categories-type-in-use-budgets = { $count ->
    [one] { $count } Budget
   *[other] { $count } Budgets
}
categories-type-in-use-bill-plans = { $count ->
    [one] { $count } Bill Plan
   *[other] { $count } Bill Plans
}
categories-handover-two = { $first } and { $second }
categories-handover-three = { $first }, { $second } and { $third }
categories-edit-uncategorised-notice = Uncategorised is fixed — only its monthly budget can change.
categories-edit-notice = Changes apply when you save.
categories-edit-parent-notice = This is a parent category — its budget shows the sum of its children's budgets.
categories-edit-usage-notice = This category has { $count ->
    [one] { $count } transaction
   *[other] { $count } transactions
}. Changing its type will affect these transactions.

## The Monthly budget field while it is read-only. `$amount` is the amount shown, `$empty` the
## placeholder for none and `$budget` the archived Budget's name.

categories-parent-budget-rollup = Shows rollup of children's budgets
categories-parent-budget-rollup-sum = { $amount } · rollup of children's budgets
categories-budget-archived = { $amount } · { $budget } is archived, so its amounts are read-only
categories-budget-none = —

## Why a confirm was refused, shown in the Dialog.

categories-refusal-gone = This category has since been deleted.
categories-refusal-parent-gone = The parent category has since been deleted.
categories-refusal-type-mismatch = A category must be the same type as its parent.
categories-refusal-too-deep = Categories nest at most three levels deep.
categories-refusal-cycle = A category can't go under itself or one of its own subcategories.
categories-refusal-uncategorised-fixed = Uncategorised is fixed: it can't be renamed, moved, retyped or given subcategories.
categories-refusal-leaf-holds-rows = { $leaf } has { $rows }; add a Category under it first.
categories-holds-splits = Splits
categories-holds-bill-plans = Bill Plans
categories-holds-payee-defaults = Payee defaults
categories-refusal-budget-not-a-leaf = Only an expense category with no subcategories can have a monthly budget.
categories-refusal-budget-read-only = The budget is read-only, so its monthly amount can't change.
categories-refusal-budget-unavailable = The monthly budget couldn't be saved.

## The command palette's descriptions of the Commands the keymap lists, as `docs/commands.md` gives
## them. They never name the Arguments, which the palette draws after the name.

categories-command-new = add a top-level Category
categories-command-edit = edit a Category: its name, parent, type and monthly budget
categories-command-delete = delete a Category, moving its Splits to Uncategorised
categories-command-new-child = add a Category under the selected one
categories-command-merge = fold a Category into another, moving its Transactions
categories-command-deactivate = hide a Category from new Transactions, keeping its history
categories-command-reactivate = bring back a deactivated Category

## The palette status line's example of each Argument before one is typed: a new Category's name,
## a Category named by its name and the Category it is merged into.

categories-argument-name-preview = Groceries
categories-argument-category-preview = Groceries
categories-argument-into-preview = Food

## What History calls each Categories change, for Undo, Redo and the header's list (#1249).
categories-changed-added = Add category { $category }
categories-changed-edited = Edit category { $category }

## An Assistant's change to a Category (ADR-0073, ADR-0075): the Info Toast it raises and the label
## of its History entry, naming the Assistant as it is called now. `$assistant` is the Assistant's
## name, `$category` the Category's name as written, `$from` its name before a rename.
categories-assistant-added = { $assistant } added Category { $category }
categories-assistant-renamed = { $assistant } renamed Category { $from } to { $category }

## The question an Assistant's host asks the person before the change is made (ADR-0073), one per
## change above, as a request naming the open Ledger. `$ledger` is the Ledger's file name.
categories-assistant-add-question = Add Category { $category } in { $ledger }?
categories-assistant-rename-question = Rename Category { $from } to { $category } in { $ledger }?

## A refusal an Assistant's model reads as its write tool's error, where the form has no words of
## its own: the form never confirms a blank name or a missing type, and its Category is one the
## person picked.
categories-assistant-refusal-name-required = A category needs a name.
categories-assistant-refusal-type-required = A top-level category needs a category_type, expense or income.
categories-assistant-refusal-not-found = No category has this id. Call list_categories for the categories' ids.
