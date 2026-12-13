## The Units module's Messages, read by its Presenters. Each Client composes this layer into its
## Locale; no Client catalogue keeps a copy.

## The Units Settings page: both tables, the row menu, the legend and ACTIVITY.

units-scope = { $count ->
    [one] { $count } unit
   *[other] { $count } units
} · synced
units-price-sources-heading = Price sources
units-column-flags = Flags
units-column-price-source = Price source
units-column-source = Source
units-column-last-updated = Last updated
units-column-last = Last
units-not-fetched-yet = Not fetched yet
units-none = —
units-flag-base = base
units-legend-base = base unit
units-inactive = inactive
# Two parts of one line, as a Unit row's kind and flags: `Currency · base`.
units-joined = { $head } · { $tail }
units-menu-prices = Prices
units-menu-edit-unit = Edit unit…
units-menu-delete-unit = Delete unit…
units-menu-reactivate-unit = Reactivate unit
units-menu-set-price = Set price…
units-menu-fetch = Fetch price now
units-menu-test-source = Test price source
units-menu-edit-source = Edit price source…
units-menu-delete-source = Delete price source…
units-hint-unit = unit
units-hint-edit = edit
units-hint-delete = delete
units-hint-new = new
units-hint-test-source = test source
units-hint-set-price = set price
units-hint-add-source = add price source
units-hint-fetch = fetch price
units-hint-prices = prices
units-hint-price-sources = price sources
units-activity-saved = Saved unit { $code }
units-activity-deleted = Deleted unit { $code }
units-activity-deactivated = Deactivated unit { $code }
units-activity-reactivated = Reactivated unit { $code }
units-activity-base-set = Made { $code } the base unit
units-activity-price-set = Set the price of { $code } for the week of { $week }

## What History calls each change, for Undo, Redo and the header's list (#1247).
units-changed-added = Add unit { $code }
units-changed-edited = Edit unit { $code }
units-changed-deleted = Delete unit { $code }
units-changed-deactivated = Deactivate unit { $code }
units-changed-reactivated = Reactivate unit { $code }
units-changed-base-set = Make { $code } the base unit
units-changed-price-set = Set the price of { $code } for the week of { $week }

## The detail pane docked at X-Large.

units-pane-unit = Unit
units-pane-used-by = Used by
units-pane-used-by-value = { $accounts ->
    [one] { $accounts } account
   *[other] { $accounts } accounts
} · { $transactions ->
    [one] { $transactions } transaction
   *[other] { $transactions } transactions
}
units-pane-price = Price
units-pane-price-none = No weekly prices yet.
units-pane-accounts = Accounts
units-pane-accounts-total = Total
units-pane-accounts-none = No accounts use this unit.
units-pane-title = { $code } · { $name }
units-pane-meta = { $kind } · valued in { $base }
units-pane-prices = Prices
units-pane-edit-unit = Edit unit
units-pane-delete-unit = Delete unit
units-pane-reactivate-unit = Reactivate unit
units-pane-set-price = Set price
units-pane-fetch = Fetch now
units-pane-test = Test
units-pane-edit-source = Edit source
units-pane-delete-source = Delete source
units-pane-add-source = Add price source
units-pane-add-linked-source = Add price source…
units-pane-open-source = Open source
units-pane-not-on-device-note = This device doesn't have this unit's price source, so it isn't fetched. Add the source to fetch it again; the unit keeps its link either way.
units-pane-url = URL
units-pane-note = Note
units-pane-last-price = Last price
units-pane-activity = Activity
units-pane-activity-note = This session's Units outcomes, newest first. Errors still toast.

## The Toasts an outcome raises while the detail pane isn't docked.

units-toast-deleted = Deleted unit { $code }
units-toast-deactivated = Deactivated unit { $code }
units-toast-reactivated = Reactivated unit { $code }
units-toast-price-set = Set the price of { $code } for the week of { $week }

## The Add and Edit unit Dialogs.

units-add =
    .title = Add unit
    .submit = Add
units-edit =
    .title = Edit unit — { $code }
    .submit = Save
units-code-placeholder = e.g. usd
units-name-placeholder = e.g. US Dollar
units-field-precision = Precision
units-precision-placeholder = 0 to { $max }
units-precision-help = Decimal places its amounts, and prices quoted in it, show at.
units-group-source = Price source
units-field-source = Source
# The Source select's first option, a Unit with no Price Source.
units-source-none = None (priced by hand)
units-source-help = From Settings › Price Sources.
units-field-symbol = Symbol
units-symbol-placeholder = e.g. bitcoin
units-symbol-help = { $source }'s id for this unit.
units-field-quote = Quoted in
units-quote-base = { $code } (base unit)
units-test-price = Test price

## The Delete unit Dialog, and the Deactivate it turns into for a unit in use.

units-delete =
    .title = Delete unit — { $code }
    .submit = Delete unit
units-delete-confirm-label = Type { $code } to confirm
units-delete-new-base-label = New base unit
units-delete-new-base-help = { $code } is the base unit. Choose the unit that takes over before it is deleted.
units-deactivate =
    .title = Deactivate unit — { $code }
    .submit = Deactivate unit
units-in-use = { $code } is used by { $uses }, so it can't be deleted.
units-in-use-accounts = { $count ->
    [one] { $count } account
   *[other] { $count } accounts
}
units-in-use-bill-plans = { $count ->
    [one] { $count } bill plan
   *[other] { $count } bill plans
}
units-in-use-budgets = { $count ->
    [one] { $count } budget
   *[other] { $count } budgets
}
units-in-use-locations = { $count ->
    [one] { $count } location
   *[other] { $count } locations
}
units-in-use-institutions = { $count ->
    [one] { $count } institution as its usual unit
   *[other] { $count } institutions as their usual unit
}
units-in-use-help = Deactivating it keeps it on those and hides it from the unit pickers. You can reactivate it later.
units-in-use-base = It is also the base unit, so it stays active until another unit takes over as base.
units-edit-usage = Used by { $uses }.
units-edit-usage-none = Nothing uses this unit yet.
units-base-unit-option = { $code } — { $name }

## The Set base unit Dialog.

units-set-base =
    .title = Set base unit
    .submit = Set base unit
units-set-base-label = Base unit

## The Set price Dialog, for a unit priced by hand. `$date` is the week's Monday.

units-set-price =
    .title = Set price — { $code }
    .submit = Set price
units-set-price-field-week = Week
units-set-price-week-of = Week of { $date }
units-set-price-field-close = Close
units-set-price-close-help = In { $code }, to { $places ->
    [one] { $places } place
   *[other] { $places } places
}.

## The Unit prices view: one Unit's weekly close chart over its weekly prices table, in a
## 12-month window. `$from` and `$to` are the window's first and last weeks' Mondays.

units-prices-title = { $code } · { $name } · prices
units-prices-last-price = Last price
units-prices-last-price-value = { $price } · { $age }
units-prices-week-change = Week change
units-prices-week-change-value = { $amount } ({ $percent }%)
units-prices-range = 52w range
units-prices-range-value = { $low } – { $high } { $code }
units-prices-symbol = Symbol · priced in
units-prices-symbol-value = { $symbol } · { $code }
units-prices-chart-heading = Weekly close
units-prices-table-heading = Weekly prices
units-prices-window = { $from } – { $to }
units-prices-column-week = Week
units-prices-column-open = Open
units-prices-column-high = High
units-prices-column-low = Low
units-prices-column-close = Close
units-prices-column-change = Change
units-prices-change = { $percent }%
units-prices-empty = { $code } has no weekly prices yet.
units-prices-window-empty = No weekly prices in this window.
units-prices-hint-week = week
units-prices-hint-earlier = earlier
units-prices-hint-later = later
units-prices-hint-back = back
units-prices-hint-grain = grain
units-prices-chart-heading-day = Daily close
units-prices-chart-heading-hour = Hourly close
units-prices-table-heading-day = Daily prices
units-prices-table-heading-hour = Hourly prices
units-prices-column-day = Day
units-prices-column-hour = Hour
units-prices-grain-week = Week
units-prices-grain-day = Day
units-prices-grain-hour = Hour
units-prices-hour-label = { $day } { $time }
units-prices-fetching-day = Fetching daily prices from { $source }…
units-prices-fetching-hour = Fetching hourly prices from { $source }…
units-prices-failed = Couldn't fetch: { $detail }. Press { $key } to go back to weekly.
units-prices-no-older-day = No older daily prices from { $source }.
units-prices-no-older-hour = No older hourly prices from { $source }.
units-prices-window-empty-day = No daily prices in this window.
units-prices-window-empty-hour = No hourly prices in this window.

## PRICE HISTORY: the selected Unit's newest weekly prices on the Units page, under PRICE SOURCES
## or in the docked pane. `$chord` is the key that opens the prices view; `$shown` and `$weeks`
## count weeks.

units-history-heading = Price history
units-history-subtitle = { $code } · { $source }
units-history-flag-provisional = this week · provisional
units-history-provisional = provisional
units-history-hint-open = { $chord } all prices
units-history-count = Newest week first · { $shown } of { $weeks ->
    [one] { $weeks } week
   *[other] { $weeks } weeks
}
units-history-pane-hint = { $chord } opens all { $weeks ->
    [one] { $weeks } week
   *[other] { $weeks } weeks
}
units-history-base = { $code } is the base unit: everything is valued in it, so it has no price.
units-history-none = { $code } has no prices yet. A fetch or backfill will fill this.

## A backfill in place under PRICE HISTORY's heading. `$reason` is a fetch failure's name and `$retry`
## when it tries again, `tries again in 8 minutes`.

units-history-backfilling = Fetching history…
units-history-backfill-failed = History failed · { $reason } · { $retry }
units-history-no-request = { $source } has no history request, so past weeks fill only by hand

## Refusals: an Interactor said no, shown in the open Dialog.

units-refusal-unit-gone = This unit was removed while the dialog was open.
units-refusal-price-source-gone = That price source was removed while the dialog was open.
units-refusal-quote-gone = The unit it's quoted in was removed while the dialog was open.
units-refusal-only-unit = { $code } is the only unit, so it can't be deleted.
units-refusal-base-unit-needed = { $code } is the base unit, and no active unit can take over as base.
units-refusal-new-base-gone = The unit chosen as the new base unit is gone.
units-refusal-inactive-base = A deactivated unit can't be the base unit.
units-refusal-quoted = { $count ->
    [one] { $code } is the quote unit of { $count } other unit, so it can't be deleted. Change that unit's quote first.
   *[other] { $code } is the quote unit of { $count } other units, so it can't be deleted. Change their quotes first.
}
units-refusal-base-unit-price = { $code } is the base unit: everything is valued in it, so it has no price.
units-refusal-priced-by-source = { $code } is priced by its price source, so it takes no price by hand.
units-refusal-future-week = The week of { $date } hasn't started, so it can't be priced yet.
units-source-not-on-device = { $name } · not on this device

## A Price Source's Updates, as the Add and Edit unit Dialogs and the price source Dialogs offer it.

units-price-source-field-updates = Updates
units-price-source-updates-every-15-minutes = Every 15 min
units-price-source-updates-hourly = Hourly
units-price-source-updates-daily = Daily
units-price-source-updates-manual-only = Manual only

## The command palette's descriptions of the Commands the keymap lists, as `docs/commands.md` gives them.

units-command-new = add a Unit
units-command-edit = edit a Unit
units-command-delete = delete a Unit, or deactivate one that's in use
units-command-reactivate = bring back a deactivated Unit
units-command-test = test the selected Price Source
units-command-set-base = make a Unit the base Unit
units-command-set-price = set a Unit's price by hand
units-command-fetch = fetch a Unit's price now
units-command-fetch-all = fetch every Unit's price now

## The palette status line's example of each Argument before one is typed: a new Unit's code, and a
## Unit named by its code.

units-argument-code-preview = EUR
units-argument-unit-preview = VAS

## Fetch failures (#1387): held by each Client in memory, never in the Ledger; their names and
## details are `lib-prices`'.

units-flag-fetch-failed = fetch failed
# A Unit on a request-less Custom source, whose last price is Out of date: nothing failed, it just
# hasn't been priced. The row's age column says how long.
units-flag-price-due = price due

## The Last fetch fact in a Unit's or a Price Source's PRICE SOURCE group. `$ago` is how long ago,
## `5 minutes ago`; `$reason` a reason's name and detail, rendered by `lib-prices`; `$retry` when it
## tries again.

units-pane-base-not-priced = Not priced while it is the base unit
units-pane-last-fetch = Last fetch
units-last-fetch-fetched = Fetched { $ago }
units-last-fetch-failed = Failed { $ago } · { $reason } · { $retry }
units-retry-next-check = tries again at the next check
units-retry-minutes = { $value ->
    [one] tries again in { $value } minute
   *[other] tries again in { $value } minutes
}
units-retry-hours = { $value ->
    [one] tries again in { $value } hour
   *[other] tries again in { $value } hours
}

## PRICE HISTORY's warning beside its heading: `$text` is what applies, `Out of date · fetch failed`.

units-history-warning = ⚠ { $text }
# The PRICE HISTORY heading's part for a Unit whose price is due, beside `Out of date`.
units-history-price-due = Price due
units-history-out-of-date = Out of date

## Fetch now on a Price Source or every Unit: a Toast as each source's round starts, rows reading
## `Fetching…`, and one outcome Toast per round.

units-fetching = Fetching…
# The Unit prices view's Daily or Hourly request waiting out the source's `Retry-After`, in place,
# counting `$seconds` down.
units-status-fetch-waiting = Waiting for { $source }, { $seconds } s…
