## The Payees module's Messages, read by its Presenters. Each Client composes this layer into its
## Locale; no Client catalogue keeps a copy. Column labels other screens share (Name, Actions) and
## the Payee Toasts come from the shared layer.

## The Settings page. `$count` is the active Payees, `$glyph` the Add button's leading plus sign and
## `$key` the key that opens Add.

payees-count = { $count ->
    [one] { $count } payee
   *[other] { $count } payees
}
payees-without-default = <strong>{ $count }</strong> without a default category
payees-status-without-default = { $count } without default category
payees-kicker = a–z
payees-add-button = { $glyph } Add payee
payees-empty = No payees yet. Press { $key } to add one.
payees-column-default-category = Default category
payees-column-match-rules = Match rules
payees-no-default-category = no default category
payees-inactive = inactive
payees-rule-count = { $count ->
    [one] { $count } rule
   *[other] { $count } rules
}
payees-row-edit = edit
payees-row-delete = delete
payees-footnote = Payees without a default category need one picked each time. Match rules drive renaming on import.

## The page's legend.

payees-hint-row = row
payees-hint-open-transactions = transactions
payees-hint-edit = edit
payees-hint-delete = delete
payees-hint-new = new

## The Add and Edit payee Dialogs (6b, 6c). `$glyph` is the add button's leading plus sign.

payees-add-title = Add payee
payees-add-submit = Add payee
payees-name-placeholder = e.g. Aussie Candle Co
payees-field-default-category = Default category (optional)
payees-category-none = — none, ask every time —
payees-field-match-rules = Match rules
payees-no-rules = no rules yet
payees-rule-placeholder = e.g. AUSSIE CANDLE
payees-rule-add = { $glyph } add
payees-rules-callout = Rules match case-insensitively against the raw statement description. Add one per format, e.g. WOOLWORTHS, WW SUPERMARKET.
payees-error-name-taken = { $name } already exists
payees-error-alias-taken = { $alias } is already a match rule on { $owner }
payees-refusal-gone = This payee has since been deleted.

## The Edit payee Dialog. `$name` is the Payee's stored name; `$count` the Splits carrying it.

payees-edit-title = Edit payee — { $name }
payees-edit-submit = Save
payees-edit-rule-placeholder = add another format…
payees-edit-usage-callout = { $count ->
    [one] Used by { $count } transaction.
   *[other] Used by { $count } transactions.
} Changing the default category only affects new transactions — existing ones keep whatever category they were assigned at the time.

## The Delete payee Dialog (6d). A Payee nothing names is deleted; one in use can only be
## deactivated, and an inactive one in use is offered reactivation. `$name` is the Payee's name,
## `$splits` the Splits carrying it, `$bill_plans` the Bill Plans naming it, `$rules` its match rules.

payees-delete-title = Delete payee — { $name }
payees-delete-submit = Delete payee
payees-delete-warning = This payee isn't used by <strong>any transaction.</strong>
payees-delete-callout = { $rules ->
    [0] It has no match rules.
    [one] Deleting also removes its { $rules } match rule.
   *[other] Deleting also removes its { $rules } match rules.
}
payees-deactivate-title = Deactivate payee — { $name }
payees-deactivate-submit = Deactivate payee
payees-deactivate-warning = This payee is used by <strong>{ $splits ->
    [0] { $bill_plans ->
        [one] { $bill_plans } bill plan
       *[other] { $bill_plans } bill plans
    }
   *[other] { $bill_plans ->
        [0] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        }
        [one] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        } and { $bill_plans } bill plan
       *[other] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        } and { $bill_plans } bill plans
    }
}</strong>, so it can't be deleted — only deactivated.
payees-deactivate-callout = It stays on the list and in the Transactions filter, dimmed, and its transactions keep it. Its match rules stop matching on import. You can reactivate it later.
payees-reactivate-title = Reactivate payee — { $name }
payees-reactivate-submit = Reactivate payee
payees-reactivate-warning = This payee is inactive and used by <strong>{ $splits ->
    [0] { $bill_plans ->
        [one] { $bill_plans } bill plan
       *[other] { $bill_plans } bill plans
    }
   *[other] { $bill_plans ->
        [0] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        }
        [one] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        } and { $bill_plans } bill plan
       *[other] { $splits ->
            [one] { $splits } transaction
           *[other] { $splits } transactions
        } and { $bill_plans } bill plans
    }
}</strong>.
payees-reactivate-callout = Reactivating counts it again and its match rules match on import again.
payees-delete-confirm-label = Type { $name } to confirm

## The command palette's descriptions of the Commands the keymap lists, as `docs/commands.md` gives
## them. They never name the Arguments, which the palette draws after the name.

payees-command-new = add a Payee
payees-command-edit = edit a Payee: its name, default Category and match rules
payees-command-delete = delete a Payee, or deactivate one that's in use
payees-command-reactivate = bring back a deactivated Payee

## The palette status line's example of each Argument before one is typed: a new Payee's name and a
## Payee named by its name.

payees-argument-name-preview = Corner Cafe
payees-argument-payee-preview = Corner Cafe

## What History calls each Payees change, for Undo, Redo and the header's list (#1249).
payees-changed-added = Add payee { $payee }
payees-changed-edited = Edit payee { $payee }
payees-changed-deleted = Delete payee { $payee }
payees-changed-deactivated = Deactivate payee { $payee }
payees-changed-reactivated = Reactivate payee { $payee }

## An Assistant's change to a Payee (ADR-0073, ADR-0075): the Info Toast it raises and the label of
## its History entry, naming the Assistant as it is called now. `$assistant` is the Assistant's
## name, `$payee` the Payee's name as written, `$from` its name before a rename.
payees-assistant-added = { $assistant } added Payee { $payee }
payees-assistant-renamed = { $assistant } renamed Payee { $from } to { $payee }
payees-assistant-edited = { $assistant } edited Payee { $payee }

## The question an Assistant's host asks the person before the change is made (ADR-0073), one per
## change above, as a request naming the open Ledger. `$ledger` is the Ledger's file name.
payees-assistant-add-question = Add Payee { $payee } in { $ledger }?
payees-assistant-rename-question = Rename Payee { $from } to { $payee } in { $ledger }?
payees-assistant-edit-question = Edit Payee { $payee } in { $ledger }?

## A refusal an Assistant's model reads as its write tool's error, where the form has no words of
## its own: the form never confirms a blank name, and its Payee and default Category are ones the
## person picked.
payees-assistant-refusal-name-required = A payee needs a name.
payees-assistant-refusal-not-found = No payee has this id. Call list_payees for the payees' ids.
payees-assistant-refusal-not-a-leaf = No leaf category has this id. Call list_categories and use a category with no subcategories.
