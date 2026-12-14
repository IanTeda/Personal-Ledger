//! How a use reaches its Client (#1757, #1787): the server sends the name of each Assistant a
//! request passed the bearer check as over a channel the bin builds beside it, to the Client's main
//! thread, which awaits it as it awaits writes and dates the Last used of that name's Assistant
//! Permission in the Open Ledger, at most once a day (ADR-0076). The server never writes (ADR-0071).
//! An Assistant already waiting on the channel isn't sent again until the Client has received it,
//! so a busy Assistant queues one use, not one per request. A call of a device tool reads no Ledger,
//! so it is no use (ADR-0079): the handler marks it on the request's [`LedgerUse`].

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::mpsc;

/// The names sent and not yet received, shared by both ends of the channel.
type Waiting = Arc<Mutex<HashSet<String>>>;

/// The server's end of the channel, handed to [`crate::McpServer::new`].
#[derive(Debug, Clone)]
pub struct UseSender {
    sender: mpsc::UnboundedSender<String>,
    waiting: Waiting,
}

/// The Client's end of the channel, which its main thread awaits.
#[derive(Debug)]
pub struct Uses {
    receiver: mpsc::UnboundedReceiver<String>,
    waiting: Waiting,
}

/// The channel a bin builds beside the server: the server's sender and the main thread's receiver.
/// Unbounded, since at most one use per Assistant waits on it.
pub fn use_channel() -> (UseSender, Uses) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let waiting = Waiting::default();
    (
        UseSender {
            sender,
            waiting: waiting.clone(),
        },
        Uses { receiver, waiting },
    )
}

/// Whether one request is a use of the Open Ledger: put in the request's extensions by the bearer
/// check, which sends the use once the request is answered, and cleared by the handler for a call
/// of a device tool (ADR-0079).
#[derive(Debug, Clone)]
pub(crate) struct LedgerUse(Arc<AtomicBool>);

impl Default for LedgerUse {
    /// Every request is a use until the handler says otherwise.
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}

impl LedgerUse {
    /// The request only called a device tool, so it reads no Ledger.
    pub(crate) fn device_only(&self) {
        self.0.store(false, Ordering::Relaxed);
    }

    /// Whether the request is still a use.
    pub(crate) fn counts(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl UseSender {
    /// A request passed the bearer check as the Assistant named `name`: sent, unless a use of
    /// `name` still waits.
    pub fn used(&self, name: &str) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.insert(name.to_owned()) && self.sender.send(name.to_owned()).is_err() {
            // The Client has gone, so no one dates the use; nothing waits for it either.
            waiting.remove(name);
        }
    }
}

impl Uses {
    /// The name of the next Assistant used; `None` once the server, and every sender with it, has
    /// gone.
    pub async fn recv(&mut self) -> Option<String> {
        let name = self.receiver.recv().await?;
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&name);
        Some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn each_assistant_waits_once_until_received_then_is_sent_again() {
        let (sender, mut uses) = use_channel();

        sender.used("Claude Code");
        sender.used("Desk");
        sender.used("Claude Code");

        assert_eq!(uses.recv().await.as_deref(), Some("Claude Code"));
        assert_eq!(uses.recv().await.as_deref(), Some("Desk"));
        sender.used("Claude Code");
        assert_eq!(
            uses.recv().await.as_deref(),
            Some("Claude Code"),
            "a use received is sent again"
        );
        drop(sender);
        assert_eq!(uses.recv().await, None, "nothing queued twice");
    }
}
