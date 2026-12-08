//! How an approved write reaches its Client (ADR-0074): the server sends each write tool's call
//! over a channel the bin builds beside it, to the Client's main thread, which runs the tool there
//! on `LedgerPorts` as one input and answers on the call's own reply. The server waits
//! [`WRITE_WAIT`] for the answer; the main thread drops a call the server has given up on, and
//! refuses one whose Ledger isn't the one open, so a timeout never hides a change that was made.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lib_viper::assistant::{AssistantToolbox, ToolFailure, WriteAnswer};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

/// How long the server waits for the Client's main thread to answer a write (ADR-0074).
pub const WRITE_WAIT: Duration = Duration::from_secs(30);

/// How many writes may wait for the main thread at once; one more waits for room, within
/// [`WRITE_WAIT`].
const QUEUED_WRITES: usize = 16;

/// The server's end of the channel, handed to [`crate::McpServer::new`].
pub type WriteSender = mpsc::Sender<WriteCall>;

/// The Client's end of the channel, which its main thread awaits.
pub type WriteCalls = mpsc::Receiver<WriteCall>;

/// The channel a bin builds beside the server: the server's sender and the main thread's receiver.
pub fn write_channel() -> (WriteSender, WriteCalls) {
    mpsc::channel(QUEUED_WRITES)
}

/// The Client's end of the write channel with the tools that run each call on its Open Ledger
/// (ADR-0074): one thing, so a Client never holds the concrete tools beside its hosting (#1788).
pub struct AssistantWrites {
    calls: WriteCalls,
    toolbox: Arc<dyn AssistantToolbox>,
}

impl AssistantWrites {
    pub(crate) fn new(calls: WriteCalls, toolbox: Arc<dyn AssistantToolbox>) -> Self {
        Self { calls, toolbox }
    }

    /// The next call the server sends; `None` once it can send no more.
    pub async fn next(&mut self) -> Option<WriteCall> {
        self.calls.recv().await
    }

    /// The tools that run each call: their `write`, called inside one input from
    /// [`WriteCall::answer`]'s `run`, makes the change on the Client's Open Ledger.
    pub fn tools(&self) -> &dyn AssistantToolbox {
        &*self.toolbox
    }
}

impl fmt::Debug for AssistantWrites {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssistantWrites").finish_non_exhaustive()
    }
}

/// One write tool's call on its way to the Client's main thread: the tool, the arguments the
/// Assistant sent, the Ledger file the call is for, the name of the Assistant making it, and the
/// reply the server awaits.
#[derive(Debug)]
pub struct WriteCall {
    pub tool: String,
    pub arguments: Value,
    pub ledger: PathBuf,
    /// The Assistant's name as the server was last handed it, which labels the change's Toast and
    /// History entry (ADR-0075).
    pub assistant: String,
    reply: oneshot::Sender<WriteAnswer>,
}

impl WriteCall {
    /// A call, with the reply its sender awaits.
    pub fn new(
        tool: impl Into<String>,
        arguments: Value,
        ledger: PathBuf,
        assistant: impl Into<String>,
    ) -> (Self, oneshot::Receiver<WriteAnswer>) {
        let (reply, answer) = oneshot::channel();
        (
            Self {
                tool: tool.into(),
                arguments,
                ledger,
                assistant: assistant.into(),
                reply,
            },
            answer,
        )
    }

    /// Whether the server still awaits the answer: once it has given up, the change must not run.
    pub fn is_awaited(&self) -> bool {
        !self.reply.is_closed()
    }

    /// Answers the call on the Client's main thread, with `open` the Ledger file open there now
    /// and the Client's handle on it. A call the server has given up on is dropped unrun; one for
    /// a Ledger that isn't `open` is refused with nothing written; otherwise `run` makes the
    /// change on the handle, given the tool, the arguments and the Assistant's name, and its
    /// answer is sent.
    pub fn answer<L>(
        self,
        open: Option<(&Path, L)>,
        run: impl FnOnce(L, &str, Value, &str) -> WriteAnswer,
    ) {
        if !self.is_awaited() {
            tracing::debug!(tool = %self.tool, "Dropped an Assistant write the server gave up on");
            return;
        }
        let answer = match open {
            Some((path, ledger)) if path == self.ledger => {
                run(ledger, &self.tool, self.arguments, &self.assistant)
            }
            _ => {
                tracing::info!(tool = %self.tool, "Refused an Assistant write for a Ledger not open");
                WriteAnswer::Failed(ToolFailure::LedgerChanged)
            }
        };
        // The server may give up while the change runs: the change stands, as a later one would.
        if self.reply.send(answer).is_err() {
            tracing::warn!(tool = %self.tool, "An Assistant write ran after the server stopped waiting");
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call() -> (WriteCall, oneshot::Receiver<WriteAnswer>) {
        WriteCall::new(
            "add_tag",
            json!({ "name": "holiday" }),
            PathBuf::from("/ledgers/home.pldb"),
            "Claude Code",
        )
    }

    #[test]
    fn a_call_for_the_open_ledger_runs_and_answers_with_what_it_made() {
        let (call, mut answer) = call();
        let mut ran = None;

        call.answer(
            Some((Path::new("/ledgers/home.pldb"), ())),
            |(), tool, arguments, assistant| {
                ran = Some((tool.to_string(), arguments, assistant.to_string()));
                WriteAnswer::Wrote(json!({ "changed": true }))
            },
        );

        assert_eq!(
            ran,
            Some((
                "add_tag".to_string(),
                json!({ "name": "holiday" }),
                "Claude Code".to_string()
            ))
        );
        assert_eq!(
            answer.try_recv().ok(),
            Some(WriteAnswer::Wrote(json!({ "changed": true })))
        );
    }

    #[test]
    fn a_call_for_another_ledger_or_none_is_refused_unrun() {
        for open in [Some((Path::new("/ledgers/other.pldb"), ())), None] {
            let (call, mut answer) = call();

            call.answer(open, |(), _, _, _| {
                panic!("a call for a Ledger not open never runs")
            });

            assert_eq!(
                answer.try_recv().ok(),
                Some(WriteAnswer::Failed(ToolFailure::LedgerChanged))
            );
        }
    }

    #[test]
    fn a_call_the_server_gave_up_on_is_dropped_unrun() {
        let (call, answer) = call();
        drop(answer);

        assert!(!call.is_awaited());
        call.answer(
            Some((Path::new("/ledgers/home.pldb"), ())),
            |(), _, _, _| panic!("a call no one awaits never runs"),
        );
    }
}
