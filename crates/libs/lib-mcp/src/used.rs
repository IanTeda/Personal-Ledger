//! How a use reaches its Client (#1757, #1787): the server sends each Assistant a request passed
//! the bearer check as over a channel the bin builds beside it, to the Client's main thread, which
//! awaits it as it awaits writes and dates the Assistant's Last used, at most once a day. The
//! server never writes `assistants.conf` (ADR-0071). An Assistant already waiting on the channel
//! isn't sent again until the Client has received it, so a busy Assistant queues one use, not one
//! per request.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use lib_assistant::AssistantId;
use tokio::sync::mpsc;

/// The Assistants sent and not yet received, shared by both ends of the channel.
type Waiting = Arc<Mutex<HashSet<AssistantId>>>;

/// The server's end of the channel, handed to [`crate::McpServer::new`].
#[derive(Debug, Clone)]
pub struct UseSender {
    sender: mpsc::UnboundedSender<AssistantId>,
    waiting: Waiting,
}

/// The Client's end of the channel, which its main thread awaits.
#[derive(Debug)]
pub struct Uses {
    receiver: mpsc::UnboundedReceiver<AssistantId>,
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

impl UseSender {
    /// A request passed the bearer check as `id`: sent, unless a use of `id` still waits.
    pub fn used(&self, id: AssistantId) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.insert(id) && self.sender.send(id).is_err() {
            // The Client has gone, so no one dates the use; nothing waits for it either.
            waiting.remove(&id);
        }
    }
}

impl Uses {
    /// The next Assistant used; `None` once the server, and every sender with it, has gone.
    pub async fn recv(&mut self) -> Option<AssistantId> {
        let id = self.receiver.recv().await?;
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn each_assistant_waits_once_until_received_then_is_sent_again() {
        let (sender, mut uses) = use_channel();

        sender.used(AssistantId(1));
        sender.used(AssistantId(2));
        sender.used(AssistantId(1));

        assert_eq!(uses.recv().await, Some(AssistantId(1)));
        assert_eq!(uses.recv().await, Some(AssistantId(2)));
        sender.used(AssistantId(1));
        assert_eq!(
            uses.recv().await,
            Some(AssistantId(1)),
            "a use received is sent again"
        );
        drop(sender);
        assert_eq!(uses.recv().await, None, "nothing queued twice");
    }
}
