## Settings › Logs: the level radios, the log box's empty states, Clear logs and its Dialog.
## The log line format itself is diagnostic output, not a Message (docs/localisation-design.md).

settings-logs-level-error = error
settings-logs-level-warn = warn
settings-logs-level-info = info
settings-logs-level-debug = debug
settings-logs-clear = Clear logs
settings-logs-empty = No log entries yet.
settings-logs-all-hidden = No entries at { $level } or above. Choose a lower level to see { $hidden ->
    [one] { $hidden } hidden entry
   *[other] { $hidden } hidden entries
}.
settings-logs-clear-title = Clear logs
settings-logs-clear-warning = Remove every captured log entry from this page? New entries keep arriving, and the console and log file keep their own copies.
settings-logs-toast-cleared = Logs cleared

## The page's status-line hints.

settings-logs-hint-level = level
settings-logs-hint-scroll = scroll
settings-logs-hint-clear-logs = clear logs
