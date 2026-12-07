## Assistant Access's Messages. Each Client composes this layer into its Locale.

## A tool call that didn't answer, as the text of the MCP tool error an Assistant's model reads
## (ADR-0071). `$detail` is the decoder's own account of what didn't match.

assistant-tool-no-ledger = No Ledger is open in Personal Ledger. Ask the person to open one there, then call the tool again.
assistant-tool-bad-arguments = The arguments don't match this tool's input schema: { $detail }
assistant-tool-failed = Personal Ledger couldn't read the Ledger for this tool. Its log says why.
assistant-tool-busy = Personal Ledger is busy with other tool calls. Wait a moment, then call the tool again.

## A write tool's call that made no change (ADR-0074): Personal Ledger didn't answer in time, or
## the Ledger the call was for is no longer the one open.

assistant-tool-not-answered = Personal Ledger didn't answer, so the change wasn't made. Check that Personal Ledger is still running, then call the tool again.
assistant-tool-ledger-changed = The Ledger this change was for isn't open in Personal Ledger now, so nothing was changed. Read the open Ledger again before making the change.
