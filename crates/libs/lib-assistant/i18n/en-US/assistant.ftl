## Assistant Access's Messages. Each Client composes this layer into its Locale.

## A tool call that didn't answer, as the text of the MCP tool error an Assistant's model reads
## (ADR-0071). `$detail` is the decoder's own account of what didn't match.

assistant-tool-no-ledger = No Ledger is open in Personal Ledger. Ask the person to open one there, then call the tool again.
assistant-tool-bad-arguments = The arguments don't match this tool's input schema: { $detail }
assistant-tool-failed = Personal Ledger couldn't read the Ledger for this tool. Its log says why.
assistant-tool-busy = Personal Ledger is busy with other tool calls. Wait a moment, then call the tool again.

## An Assistant the Open Ledger has no Assistant Permission for (ADR-0076): the MCP `initialize`
## instructions it is given, and the tool error any call it makes answers. `$name` is the
## Assistant's name as the device keeps it.

assistant-no-permission = This Ledger hasn't given { $name } access. Set it in Personal Ledger's Settings › Permissions.

## A write tool's call that made no change (ADR-0074): Personal Ledger didn't answer in time, or
## the Ledger the call was for is no longer the one open.

assistant-tool-not-answered = Personal Ledger didn't answer, so the change wasn't made. Check that Personal Ledger is still running, then call the tool again.
assistant-tool-ledger-changed = The Ledger this change was for isn't open in Personal Ledger now, so nothing was changed. Read the open Ledger again before making the change.

## Approving an Assistant's change (ADR-0073): the tool errors for a change not approved. The person
## declined, the approval expired, was used or wasn't this call's, or the host can't show an
## approval at all. The question the host asks is the write tool's own, in its domain's Catalogue.

assistant-tool-declined = The person declined this change, so nothing was changed. Don't make it again unless they ask you to.
assistant-tool-approval-expired = This change's approval has expired or was already used, so nothing was changed. Call the tool again to ask for a new approval.
assistant-tool-cant-approve = This Assistant asks the person before each change, but its host can't show an approval (MCP form elicitation), so nothing was changed. Ask the person to set Approve changes to Don't ask for this Assistant in Personal Ledger's Settings › AI assistants, or to use a host that can show approvals.
