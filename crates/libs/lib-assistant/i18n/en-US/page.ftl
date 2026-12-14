## Settings › AI assistants and its Add and Revoke assistant, Rotate token and Change port Dialogs (#1741, #1794, #1828, ADR-0076).

## The page's Commands and their Arguments' previews.

assistant-command-new = add an Assistant and show its token once
assistant-command-revoke = revoke an Assistant, the selected one by default
assistant-command-rotate = rotate an Assistant's token and show the new one once, the selected one by default
assistant-command-server = switch the Assistant server on or off
assistant-command-port = change the port the Assistant server listens on
assistant-command-log = turn an Assistant's Log Access on or off, the selected one by default
assistant-argument-assistant-preview = an Assistant's name, such as Claude Code

## The Server block. `$port` is the port the server listens on.

assistant-server-heading = ASSISTANT ACCESS · MCP SERVER
assistant-server-label = Server
assistant-server-off = Off
assistant-server-on = On
assistant-server-not-running = Not running
assistant-server-port-in-use = Port { $port } is in use, probably by another Personal Ledger Client. Switch off and on to retry.
assistant-server-bind-failed = Couldn't listen on 127.0.0.1:{ $port }. Switch off and on to retry.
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

## The line under the heading pointing to This Ledger › Permissions (#1828).

assistant-permissions-link-lead = What each Assistant may do is set per Ledger:
assistant-permissions-link = This Ledger › Permissions →
assistant-permissions-link-command = (or :settings permissions)

## The ASSISTANTS table. An Assistant from a configuration file other than the user's is an
## Override (ADR-0076): `$file` is that file's path.

assistant-table-heading = ASSISTANTS
assistant-column-name = Name
assistant-column-added = Added
assistant-override-tag = set by { $file }
assistant-override-refused = Rotate token and Revoke refused: set by an Override
assistant-count = { $count ->
    [one] { $count } assistant
   *[other] { $count } assistants
}
assistant-empty = No Assistants yet. Press { $key } (or +) to add one.
assistant-no-file = There is no configuration file to keep Assistants in on this device.
assistant-footnote = The server listens on this device only and serves whichever Ledger is open. What each Assistant may read or change is set per Ledger on Permissions, and on a Ledger with no Permission for it every domain is Off. Revoking ends its access at once, and each Ledger keeps its Permission.
assistant-hint-row = assistant
assistant-hint-add = add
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
## An Assistant with Log Access on this device (ADR-0079): `$summary` is one of the summaries above.
assistant-access-log = { $summary } · log

## The domains with Assistant Tools, by their key.

assistant-domain-accounts = Accounts
assistant-domain-categories = Categories
assistant-domain-payees = Payees
assistant-domain-tags = Tags
assistant-domain-transactions = Transactions
assistant-domain-budgets = Budgets
assistant-domain-bills = Bills

## A configuration file whose Assistants weren't read (ADR-0076, DESKTOP-230): `$path` is the
## file, `$fixes` the `chmod` commands that restrict it and its folder, `$line` the line it can't
## read. It is never repaired.

assistant-file-not-restricted = { $path } is open to other users, so its Assistants aren't read. Run { $fixes }.
assistant-file-garbled = { $path } line { $line } isn't an Assistant entry Personal Ledger can read, so its Assistants aren't read.
assistant-file-unreadable = { $path } can't be read, so its Assistants aren't read.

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

## The Add assistant Dialog (16y·new, 16y). `$ledger` is the Open Ledger's file name.

assistant-add-title = Add assistant
assistant-add-submit = Create
assistant-add-callout = What it may do is set per Ledger, on Settings › Permissions, once it's added. Until then it reaches nothing.
assistant-field-name = Name
assistant-name-placeholder = Claude Code
assistant-name-help = Shown in the Assistants list and on each Ledger's Permissions. No other assistant on this device may have it, and it can't be changed later.
assistant-name-taken = An Assistant named { $name } is already on this device
assistant-created-title = { $name } added
assistant-field-address = Address
assistant-field-token = Token
assistant-copy = Copy
assistant-copy-token = Copy token
assistant-done = Done
assistant-shown-once = Shown once. Copy the token now.
assistant-created-callout = The assistant now appears under Assistants.
assistant-created-permissions = Set what { $name } may do on { $ledger } in Settings › Permissions.
assistant-created-permissions-no-ledger = No Ledger gives { $name } access yet. Open one and set it in Settings › Permissions.
assistant-token-copied = Token copied
assistant-hint-level = level
assistant-hint-domain = domain
assistant-hint-copy-token = copy token
assistant-hint-close = close

## The Revoke assistant Dialog.

assistant-revoke-title = Revoke assistant
assistant-revoke-warning = Revoke { $name }? It stops reaching your Ledgers on this device at once. Each Ledger keeps its Permission for { $name }, so adding it again under the same name gets them back. To reconnect it, add it again and paste the new token into its settings.
assistant-revoke-submit = Revoke

## The Rotate token Dialog (#1794): its confirmation, then the new token shown once.

assistant-rotate-title = Rotate token
assistant-rotate-warning = Rotate token for { $name }? The current token stops working at once.
assistant-rotate-submit = Rotate
assistant-rotated-callout = Paste the new token into { $name }'s settings. Rotating keeps its name and every Ledger's Permission for it.
assistant-hint-rotate = rotate

## What Add, Revoke and Rotate token did, and why one was refused. `$file` is the configuration
## file an Override comes from.

assistant-toast-added = Added { $name }
assistant-toast-revoked = Revoked { $name }
assistant-toast-rotated = Rotated the token for { $name }
assistant-refusal-gone = That Assistant is no longer on this device
assistant-refusal-overridden = { $name } is set by { $file }, so it can't be changed here. Change it in that file.
assistant-refusal-no-file = There is no configuration file to keep Assistants in on this device
assistant-refusal-write-failed = The configuration file couldn't be written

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

assistant-menu-rotate = Rotate token…
assistant-menu-revoke = Revoke assistant…

## The detail pane docked at X-Large (DESKTOP-148): the selected Assistant's ASSISTANT and ACTIVITY
## groups, or with no Assistants the SERVER group. Its buttons are verbs alone, since the group
## label names the thing. `$from` is where the Assistant comes from, `$date` the day it was added
## and `$ledger` the Open Ledger's file name.

assistant-pane-assistant = Assistant
assistant-pane-from = From
assistant-pane-your-file = your configuration file
assistant-pane-meta = { $from } · added { $date }
assistant-pane-permissions = What { $name } may do is set per Ledger. On { $ledger }: This Ledger › Permissions (:settings permissions).
assistant-pane-permissions-no-ledger = What { $name } may do is set per Ledger, on This Ledger › Permissions once one is open.
assistant-pane-server = Server
assistant-pane-activity = Activity
assistant-pane-activity-note = This session's AI assistants outcomes, newest first. Errors still toast.
assistant-pane-state = State
assistant-pane-state-on = On
assistant-pane-rotate = Rotate token
assistant-pane-revoke = Revoke
assistant-pane-add = Add

## An Assistant's Log Access (ADR-0079): whether it may read this device's log, kept on this device
## and off until turned on. `$name` is the Assistant's name.

assistant-log-label = Log access
assistant-log-on = On
assistant-log-off = Off
assistant-log-hint = Lets { $name } read this device's log, with or without a Ledger open. The log can hold other libraries' output and file paths, such as your Ledger's; Personal Ledger's own lines never hold amounts or names.
assistant-log-overridden = Set by an Override: change it in that file.
assistant-toast-log-on = { $name } can now read this device's log
assistant-toast-log-off = { $name } can no longer read this device's log
