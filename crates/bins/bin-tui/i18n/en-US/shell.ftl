## The shell chrome: the status line, the mode name, and the footer hint bar. Key tokens come from
## the configured keybindings and command names are stable English ids, so both are passed in as
## arguments and are never translated.

## View titles the shared navigation layer has no Message for. Every other title the status line
## shows reuses a `nav-*` Message.

tui-view-balance-checks-title = Balance checks
tui-view-units-title = Units & prices

## The status line: the product name alone, or with the mode when it is not the resting NORMAL
## state. `$name` is the product name; `$mode` arrives already upper-cased.

tui-status-line-with-mode = { $name } · { $mode }

## The status line's right side once a Ledger is open. There is no sync yet, so it always reads
## Never synced; the time of the last sync lands with the sync ticket.

tui-status-never-synced = Never synced

## The mode names, written in sentence case; the renderer upper-cases them.

tui-mode-normal = Normal
tui-mode-command = Command
tui-mode-insert = Insert
tui-mode-edit = Edit
tui-mode-confirm = Confirm

## The footer hint bar at rest. Each label sits beside its key, which the caller styles.

tui-hint-command = command
tui-hint-search = search
tui-hint-help = help

## The screen the Shell draws in place of everything else while the terminal is under the floor
## (ADR-0050): a title, then the current and the minimum size in cells. Each `$…` is a whole
## number of columns or rows.

tui-too-small-title = Terminal too small
tui-too-small-size = { $width } × { $height } · needs { $min-width } × { $min-height }

## The footer's right-hand label while no Ledger is open. Once one is, the label is its Ledger
## file's name.

tui-footer-no-ledger = No Ledger open

## The footer's right-hand label on a this device Settings page with no configuration file.

tui-footer-no-configuration-file = no configuration file

## The Dashboard's place while no Ledger is open: two lines, centred. `$new` and `$open` are the
## `:new` and `:open` command names, never translated; the renderer bolds the tagged spans.

tui-empty-state-title = No Ledger open.
tui-empty-state-hint = Use <new>{ $new }</new> to create a Ledger or <open>{ $open }</open> to open one.

## Status-line messages from the Ledger file commands. `$open` and `$new` are the `:open` and `:new`
## command names, never translated, and `$path` the path as typed.

tui-status-no-ledger-open = No Ledger open: { $open } or { $new } first
tui-status-no-ledger-file = No Ledger file configured: { $open } needs a path
tui-status-new-needs-path = { $new } needs a path for the new Ledger file
tui-status-ledger-file-exists = { $path } already exists: { $open } it instead

## The reason `toast-ledger-open-failed` gives when `:open` names a path with no file there.

tui-ledger-file-missing = there's no file there

## The reason `toast-ledger-open-failed` gives when a file is there but won't open as a Ledger file.

tui-ledger-file-unreadable = it isn't a Ledger file, or can't be read
tui-ledger-file-out-of-date = it was made by an earlier version and can't be upgraded; start a new Ledger file
tui-ledger-file-incomplete = it isn't a complete Ledger; create it again with :new

## The footer while an overlay is open: the same hints, plus one close hint for the overlay. `$key`
## is the configured back key and `$noun` the form's own noun.

tui-footer-close-command-window = { $key } close command window
tui-footer-close-form = { $key } close { $noun } form
tui-footer-close-dialog = { $key } close dialog
# The Data folder picker's keys (TUI-064); `$folder` is the folder `u` uses.
tui-footer-folder-picker = j/k move · l into · h up · u use { $folder } · { $key } close

## The nouns the close-form hint takes.

tui-form-noun-unit = unit
tui-form-noun-category = category
tui-form-noun-account = account
tui-form-noun-tag = tag
tui-form-noun-payee = payee

## Flashes on the footer when a jump chord lands on a command with nothing behind it yet.
## `$command` is the command as typed, including its leading colon.

tui-footer-not-yet-built = { $command } — not yet built

## Toasts. The line above the stack counting Toasts held back out of view.

tui-toast-more = +{ $count } more

## A failed save of the Units, after which they are read back as stored.

tui-toast-write-failed-units = Couldn't save the change to units, so they are back as last saved
tui-toast-write-failed-units-unsaved = Couldn't save the change to units or reload them, so what you see isn't saved

## A failed save in the last batch before the Ledger closed, on `:close` or `:open`. `$name` is
## the closed Ledger file's name.

tui-toast-write-failed-on-close = Last change to { $name } wasn't saved

## Settings › About's links and Settings › Logs' lines, sent outside the terminal.

tui-toast-copied = Copied to the clipboard
tui-toast-not-copied = Couldn't copy to the clipboard
tui-toast-link-not-opened = Couldn't open { $url } in the browser

## The command palette (`:`), drawn from `lib-shell`'s palette Presenter. The prompt row's match
## count, for example `3 of 128`.

tui-palette-match-count = { $matches } of { $total }

## The palette's status line keys. Each label sits beside its key, which the caller styles bold, so
## the key itself is never part of the Message.

tui-palette-hint-select = select
tui-palette-hint-complete = complete
tui-palette-hint-run = run
tui-palette-hint-history = history
tui-palette-hint-close = close
