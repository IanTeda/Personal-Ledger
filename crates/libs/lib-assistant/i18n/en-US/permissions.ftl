## Settings › Permissions and its Remove from this Ledger Dialog (#1831, ADR-0076, DESKTOP-226–229).
## `$name` is an Assistant's name as typed, `$ledger` the Open Ledger's file name.

## The page's Commands and their Arguments' previews.

assistant-permissions-command-approve = switch the selected Assistant between Ask each time and Don't ask on this Ledger
assistant-permissions-command-remove = remove an Assistant's Permission from this Ledger, the selected one by default

## The ASSISTANTS list. `$access` Assistants of `$total` have a domain on Read or Read & write.

assistant-permissions-heading = ASSISTANTS
assistant-permissions-count = { $total ->
    [one] { $access } of { $total } assistant has access
   *[other] { $access } of { $total } assistants have access
}
assistant-permissions-no-access = no access
assistant-permissions-never-used = never used here
assistant-permissions-last-used = last used { $date }
assistant-permissions-not-on-device = not on this device
assistant-permissions-empty = No Assistants on this device or this Ledger yet. Add one in Settings › AI assistants.
assistant-permissions-note = An Assistant with no Permission is Off on every domain here until a level is set. Each change is one History entry and applies on its next request.

## The selected Assistant's levels on this Ledger.

assistant-permissions-detail-heading = { $name } ON THIS LEDGER
assistant-permissions-not-on-device-note = { $name } isn't on this device. Its levels still apply wherever a device has an Assistant of that name.
assistant-permissions-remove-button = Remove from this Ledger…
assistant-permissions-approve-dim = Approve changes matters only once a domain is on Read & write
assistant-permissions-this-ledger = this Ledger

## The legend.

assistant-permissions-hint-domains = domains
assistant-permissions-hint-assistants = assistants
assistant-permissions-hint-approve = approve
assistant-permissions-hint-remove = remove

## What History calls each change.

assistant-permissions-changed-level = { $name } set to { $level } on { $domain }
assistant-permissions-changed-approve = { $name } set to { $approve }
assistant-permissions-changed-removed = Removed { $name } from { $ledger }

## The Remove from this Ledger Dialog (DESKTOP-229).

assistant-permissions-remove-title = Remove from this Ledger
assistant-permissions-remove-warning = Remove { $name } from { $ledger }? It loses every domain on this Ledger at once, and its levels and Approve changes here are forgotten.
assistant-permissions-remove-keeps = This device keeps { $name } and its token, and your other Ledgers keep their Permissions. Set a level here again to give it access.
assistant-permissions-remove-submit = Remove
assistant-permissions-toast-removed = Removed { $name } from { $ledger }
