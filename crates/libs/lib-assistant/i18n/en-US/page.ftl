## Settings › AI assistants and its Add, Edit and Revoke assistant, Rotate token and Change port Dialogs (#1741, #1794, ADR-0070).

## The page's Commands and their Arguments' previews.

assistant-command-new = add an Assistant and show its token once
assistant-command-edit = edit an Assistant's name and access, the selected one by default
assistant-command-revoke = revoke an Assistant, the selected one by default
assistant-command-rotate = rotate an Assistant's token and show the new one once, the selected one by default
assistant-command-server = switch the Assistant server on or off
assistant-command-port = change the port the Assistant server listens on
assistant-argument-assistant-preview = an Assistant's name, such as Claude Code

## The Server block. `$port` is the port the server listens on.

assistant-server-heading = ASSISTANT ACCESS · MCP SERVER
assistant-server-label = Server
assistant-server-off = Off
assistant-server-on = On
assistant-server-not-running = Not running
assistant-server-port-in-use = Port { $port } is in use, probably by another Personal Ledger Client. Switch off and on to retry.
assistant-server-bind-failed = Couldn't listen on 127.0.0.1:{ $port }. Switch off and on to retry.
assistant-server-not-restricted = { $path } is open to other users, so no Assistant is served or added. Run chmod { $mode } { $path }, then switch off and on.
assistant-server-no-ledger = No Ledger open: Assistants get an error until you open one.
# Where an Assistant can connect from: the server always binds this device (ADR-0034).
assistant-reachable-label = Reachable from
assistant-reachable-value = This device only
assistant-reachable-note = Assistants on this computer can connect; nothing on your network can.
assistant-port-label = Port
assistant-toast-server-on = Assistant server on at 127.0.0.1:{ $port }
assistant-toast-server-off = Assistant server off
assistant-server-overridden = { $source } sets whether the server is on until it is unset. Unset it to use the switch here.
assistant-toast-server-overridden = { $source } sets whether the server is on, so the switch changes nothing. Unset it to change it here.
assistant-toast-server-failed = The Assistant server isn't running: { $reason }
assistant-toast-setting-failed = Couldn't save the server switch to the configuration file

## The ASSISTANTS table.

assistant-table-heading = ASSISTANTS
assistant-column-name = Name
assistant-column-access = Access
assistant-column-added = Added
assistant-column-last-used = Last used
assistant-never-used = —
assistant-count = { $count ->
    [one] { $count } assistant
   *[other] { $count } assistants
}
assistant-empty = No Assistants yet. Press { $key } (or +) to add one.
assistant-unreadable = The assistants file can't be read, so no Assistant is shown or served.
assistant-no-file = There is no folder to keep Assistants in on this device.
assistant-footnote = The server listens on this device only and serves whichever Ledger is open. Off hides a domain's tools, though its ids can appear in another domain's results. Revoking ends access at once.
assistant-hint-row = assistant
assistant-hint-add = add
assistant-hint-edit = edit
assistant-hint-revoke = revoke
assistant-hint-rotate-token = rotate token
assistant-hint-server = server
assistant-no-such-assistant = No Assistant is named { $name }

## An Assistant's levels, summarised. `$count` domains of `$total` at a level.

assistant-access-none = none
assistant-access-read-all = read · all
assistant-access-read-some = read · { $count } of { $total }
assistant-access-write-all = read & write · all
assistant-access-write-some = read & write · { $count } of { $total }
assistant-access-mixed = read & write { $write } · read { $read } of { $total }
## An Assistant on Don't ask (ADR-0073): `$summary` is one of the summaries above.
assistant-access-no-ask = { $summary } · no ask

## The domains with Assistant Tools, by their key.

assistant-domain-accounts = Accounts
assistant-domain-categories = Categories
assistant-domain-payees = Payees
assistant-domain-tags = Tags
assistant-domain-transactions = Transactions
assistant-domain-budgets = Budgets
assistant-domain-bills = Bills

## A domain's level.

assistant-level-off = Off
assistant-level-read = Read
assistant-level-read-write = Read & write
assistant-no-write = Assistants can't change { $domain } yet

## Approve changes (ADR-0073): whether the Assistant asks before each change, dim while no domain
## is on Read & write. `$name` is the Assistant's name as typed.

assistant-field-approve = Approve changes
assistant-approve-ask = Ask each time
assistant-approve-auto = Don't ask
assistant-approve-hint = With Ask each time, the assistant asks you before each change it makes; an assistant that can't ask is refused.
assistant-approve-warning = { $name } will change the domains on Read & write without asking. Each change can still be undone.
assistant-approve-warning-unnamed = This assistant will change the domains on Read & write without asking. Each change can still be undone.

## The Add and Edit assistant Dialogs.

assistant-add-title = Add assistant
assistant-add-submit = Create
assistant-add-callout = A new Assistant reads every domain. Its token is shown once, after Create.
assistant-edit-title = Edit { $name }
assistant-edit-submit = Save
assistant-edit-callout = Changes apply on its next request. The token stays the same.
# The Edit assistant footer's destructive button, at its left: closes Edit and opens Revoke assistant.
assistant-edit-revoke = Revoke assistant…
assistant-field-name = Name
assistant-name-placeholder = Claude Code
assistant-field-access = Access
assistant-name-taken = An Assistant named { $name } is already on this device
assistant-created-title = { $name } added
assistant-field-address = Address
assistant-field-token = Token
assistant-copy = Copy
assistant-copy-token = Copy token
assistant-done = Done
assistant-shown-once = Shown once. Copy the token now.
assistant-created-callout = The assistant now appears under Assistants. Change its access later in Edit assistant.
assistant-token-copied = Token copied
assistant-hint-level = level
assistant-hint-domain = domain
assistant-hint-copy-token = copy token
assistant-hint-close = close

## The Revoke assistant Dialog.

assistant-revoke-title = Revoke assistant
assistant-revoke-warning = Revoke { $name }? It stops reading your Ledgers on this device at once. To reconnect it, add it again and paste the new token into its settings.
assistant-revoke-submit = Revoke

## The Rotate token Dialog (#1794): its confirmation, then the new token shown once.

assistant-rotate-title = Rotate token
assistant-rotate-warning = Rotate token for { $name }? The current token stops working at once.
assistant-rotate-submit = Rotate
assistant-rotated-callout = Paste the new token into { $name }'s settings. Rotating keeps its access, approval and Last used.
assistant-hint-rotate = rotate

## What Add, Edit, Revoke and Rotate token did, and why one was refused.

assistant-toast-added = Added { $name }
assistant-toast-edited = Saved { $name }
assistant-toast-revoked = Revoked { $name }
assistant-toast-rotated = Rotated the token for { $name }
assistant-refusal-gone = That Assistant is no longer on this device
assistant-refusal-not-restricted = { $path } is open to other users. Run chmod { $mode } { $path } first.
assistant-refusal-unreadable = The assistants file can't be read
assistant-refusal-no-file = There is no folder to keep Assistants in on this device
assistant-refusal-write-failed = The assistants file couldn't be written

## The Change port Dialog (16y·port, ADR-0068). `$port` is a port, `$current` the one the server
## has now, `$address` the full URL an Assistant pastes and `$source` the flag or environment
## variable that sets the port.

assistant-port-title = Change port
assistant-port-submit = Save
assistant-port-submit-hint = save
assistant-port-help = A whole number from 1024 to 65535. Now { $current }.
assistant-port-warning = Every Assistant's saved address changes to { $address }. Update each one's settings after you save.
assistant-port-warning-unnamed = Every Assistant's saved address changes. Update each one's settings after you save.
assistant-port-footer = With the server on, Save moves it to the new port.
assistant-port-out-of-range = Enter a whole number from 1024 to 65535.
assistant-port-same = The server already uses port { $port }.
assistant-port-in-use = Port { $port } is in use by another program. The server stays on { $current }; choose another port.
assistant-port-bind-failed = Couldn't listen on port { $port }. The server stays on { $current }; choose another port.
assistant-port-write-failed = Couldn't save the port to the configuration file
assistant-port-overridden = { $source } sets { $port } until it is unset, so the server listens there. Unset it to change the port here.
assistant-port-overridden-footer = Nothing to save while the port is overridden.
assistant-toast-port-moved = Moved the server to port { $port }. Update each Assistant's address to { $address }.
assistant-toast-port-saved = Saved port { $port }. Update each Assistant's address to { $address }.

## The row's right-click menu.

assistant-menu-edit = Edit assistant…
assistant-menu-revoke = Revoke assistant…

## The detail pane docked at X-Large (DESKTOP-148): the selected Assistant's ASSISTANT, ACCESS and
## ACTIVITY groups, or with no Assistants the SERVER group. Its buttons are verbs alone, since the
## group label names the thing. `$port` is the port the server listens on.

assistant-pane-assistant = Assistant
assistant-pane-access = Access
assistant-pane-server = Server
assistant-pane-activity = Activity
assistant-pane-activity-note = This session's AI assistants outcomes, newest first. Errors still toast.
assistant-pane-state = State
assistant-pane-state-on = On
assistant-pane-edit = Edit
assistant-pane-revoke = Revoke
assistant-pane-add = Add
