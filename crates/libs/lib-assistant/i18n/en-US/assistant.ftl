## Assistant Access's Messages. Each Client composes this layer into its Locale.

## A tool call that didn't answer, as the text of the MCP tool error an Assistant's model reads
## (ADR-0071). `$detail` is the decoder's own account of what didn't match.

assistant-tool-no-ledger = No Ledger is open in Personal Ledger. Ask the person to open one there, then call the tool again.
assistant-tool-bad-arguments = The arguments don't match this tool's input schema: { $detail }
assistant-tool-failed = Personal Ledger couldn't read the Ledger for this tool. Its log says why.
assistant-tool-busy = Personal Ledger is busy with other tool calls. Wait a moment, then call the tool again.
