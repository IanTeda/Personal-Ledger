## Settings › Logs: the level radios, the log box's empty states, Clear logs and its Dialog.
## The log line format itself is diagnostic output, not a Message (docs/localisation-design.md).

logs-level-error = error
logs-level-warn = warn
logs-level-info = info
logs-level-debug = debug
logs-clear = Clear logs
logs-empty = No log entries yet.
logs-all-hidden = No entries at { $level } or above. Choose a lower level to see { $hidden ->
    [one] { $hidden } hidden entry
   *[other] { $hidden } hidden entries
}.
logs-clear-title = Clear logs
logs-clear-warning = Remove every captured log entry from this page? New entries keep arriving, and the console and log file keep their own copies.
logs-toast-cleared = Logs cleared

## The page's status-line hints.

logs-hint-level = level
logs-hint-scroll = scroll
logs-hint-clear-logs = clear logs
logs-hint-index = index

## The Settings index's detail pane, quoting the page.

logs-summary-level = Log level
logs-summary-entries = Entries kept

## The Command palette.

logs-command-clear = clear the log list
