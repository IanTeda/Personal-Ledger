## The Tags module's Messages, read by its Presenters. Each Client composes this layer into its
## Locale; no Client catalogue keeps a copy. Column labels other screens share (Name, Actions) and
## the Tag Toasts come from the shared layer.

## The active tag count, used by the page summary and the status line.

tags-count = { $count ->
    [one] { $count } tag
   *[other] { $count } tags
}

## The page summary's duplicates clause, the count in bold; and the status line's plain version.

tags-likely-duplicates = { $count ->
    [one] <strong>{ $count }</strong> likely duplicate
   *[other] <strong>{ $count }</strong> likely duplicates
}
tags-status-duplicates = { $count ->
    [one] { $count } likely duplicate
   *[other] { $count } likely duplicates
}

## The Settings page (2j): its kicker over the A–Z list, the Add button, the empty list, each
## row's tags and actions, and the footnote. `$glyph` is the Add button's leading plus sign, `$key`
## the key token that opens Add, `$name` the suggested merge target's name.

tags-kicker = a–z
tags-add-button = { $glyph } Add tag
tags-empty = No tags yet. Press { $key } to add one.
tags-column-tag = Tag
tags-inactive = inactive
tags-duplicate-of = looks like a duplicate of "{ $name }"
tags-row-merge = merge
tags-row-edit = edit
tags-row-remove = remove
tags-footnote = Tags are free-form and can be applied to any number of transactions. Removing a tag untags its transactions — it never deletes them. Flagged tags differ from another tag only in case, spacing or punctuation; merge them to fold them together.

## The status-line legend while the page has focus.

tags-hint-row = row
tags-hint-open-transactions = transactions
tags-hint-edit = edit
tags-hint-remove = remove
tags-hint-merge = merge
tags-hint-new = new

## The Add and Edit tag dialogs' own keys in the status-line legend, after the shared cancel,
## confirm and next field.

tags-hint-colour = colour
tags-hint-toggle-active = toggle active

## The Add tag dialog (7b), and the name, colour and hex fields the Edit dialog shares. `$name` is
## the Tag already holding the name once case, spaces and punctuation are ignored.

tags-add-title = Add tag
tags-add-submit = Add tag
tags-name-placeholder = e.g. work-trip
tags-field-colour = Colour
tags-colour-none = none
tags-hex-placeholder = #RRGGBB
tags-add-callout = Tag names are matched ignoring case, spaces and punctuation — "Work Trip" can't be added while "work-trip" exists.
tags-error-name-taken = { $name } already exists
tags-error-no-letter-or-digit = A tag name needs a letter or a digit
tags-error-hex = A colour is # and six hex digits, e.g. #4A7C9E

## The Edit tag dialog (7c). `$name` is the Tag's name before this edit, `$count` how many
## Transactions carry it.

tags-edit-title = Edit tag — { $name }
tags-edit-submit = Save
tags-field-active = Active
tags-active-hint = inactive tags aren't offered when tagging a split
tags-edit-callout = { $count ->
    [one] Used by { $count } transaction.
   *[other] Used by { $count } transactions.
} Renaming or recolouring updates all of them immediately — nothing needs re-tagging.

## A confirm the Edit tag Dialog's Tag no longer allows.

tags-refusal-gone = This tag has since been removed.

## The command palette's descriptions of the Commands the keymap lists, as `docs/commands.md` gives
## them. They never name the Arguments, which the palette draws after the name.

tags-command-new = add a Tag
tags-command-edit = edit a Tag's name and colour
tags-command-remove = remove a Tag, untagging its Transactions
tags-command-merge = fold a Tag into another, retagging its Transactions
tags-command-deactivate = hide a Tag from new Transactions, keeping its history
tags-command-reactivate = bring back a deactivated Tag

## The palette status line's example of each Argument before one is typed: a new Tag's name, a Tag
## named by its name and the Tag it is merged into.

tags-argument-name-preview = Holiday
tags-argument-tag-preview = Holiday
tags-argument-into-preview = Travel

## What History calls each Tags change, for Undo, Redo and the header's list (#1249).
tags-changed-added = Add tag { $tag }
tags-changed-edited = Edit tag { $tag }

## An Assistant's change to a Tag (ADR-0073, ADR-0075): the Info Toast it raises and the label of
## its History entry, naming the Assistant as it is called now. `$assistant` is the Assistant's
## name, `$tag` the Tag's name as written, `$from` its name before a rename.
tags-assistant-added = { $assistant } added Tag { $tag }
tags-assistant-renamed = { $assistant } renamed Tag { $from } to { $tag }
tags-assistant-recoloured = { $assistant } recoloured Tag { $tag }

## The question an Assistant's host asks the person before the change is made (ADR-0073), one per
## change above, as a request naming the open Ledger. `$ledger` is the Ledger's file name.
tags-assistant-add-question = Add Tag { $tag } in { $ledger }?
tags-assistant-rename-question = Rename Tag { $from } to { $tag } in { $ledger }?
tags-assistant-recolour-question = Recolour Tag { $tag } in { $ledger }?

## A refusal an Assistant's model reads as its write tool's error, where the form has no words of
## its own: the form never confirms a blank name, and its Tag is one the person picked.
tags-assistant-refusal-name-required = A tag needs a name.
tags-assistant-refusal-not-found = No tag has this id. Call list_tags for the tags' ids.
