use crate::protocols::AssistantPorts;
use crate::server::{ServedAssistant, ServerStatus};
use crate::{Assistant, Error, Result};

/// Each Assistant as the server checks a request against it.
fn served(assistants: &[Assistant]) -> Vec<ServedAssistant> {
    assistants
        .iter()
        .map(|assistant| ServedAssistant {
            id: assistant.id,
            name: assistant.name.clone(),
            token_hash: assistant.token_sha256.clone(),
            access: assistant.access.clone(),
            approve: assistant.approve,
        })
        .collect()
}

/// Hands the server the Assistants kept now. A file that won't read hands it none, so an
/// Assistant just revoked can't stay served.
pub(crate) fn hand_over(ports: &AssistantPorts) {
    let assistants = ports.file.read().unwrap_or_else(|error| {
        tracing::warn!(%error, "Handed the Assistant server no Assistants: the file didn't read");
        Vec::new()
    });
    ports.server.set_assistants(served(&assistants));
}

/// What a start found: the file as read, and the server's status, `None` when a loose file
/// kept it from starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub loaded: Result<Vec<Assistant>>,
    pub status: Option<ServerStatus>,
}

/// Start the server on `port` unless `assistants.conf` is open to other users, then hand it the
/// Assistants kept. A loose file starts nothing; a port that can't be bound comes back as
/// `NotRunning`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartServer {
    pub port: u16,
}

impl StartServer {
    pub fn run(self, ports: &AssistantPorts) -> Started {
        let loaded = ports.file.read();
        if let Err(error @ Error::NotRestricted { .. }) = &loaded {
            tracing::warn!(%error, "Didn't start the Assistant server: its file isn't restricted");
            return Started {
                loaded,
                status: None,
            };
        }
        let status = ports.server.start(self.port);
        hand_over(ports);
        match status {
            ServerStatus::On { port } => tracing::info!(port, "Started the Assistant server"),
            ServerStatus::NotRunning(reason) => {
                tracing::warn!(
                    ?reason,
                    port = self.port,
                    "The Assistant server didn't start"
                );
            }
            ServerStatus::Off => {}
        }
        Started {
            loaded,
            status: Some(status),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reason;
    use crate::entity::{AssistantId, Chmod};
    use crate::interactor::test_support::kept;
    use crate::presenter::test_support::fakes;
    use crate::protocols::AssistantServer;

    fn loose() -> Error {
        Error::NotRestricted {
            path: "assistants.conf".into(),
            fix: Chmod::File,
        }
    }

    #[test]
    fn a_start_hands_the_server_the_assistants() {
        let fakes = fakes(vec![kept(1, "a")]);

        let started = StartServer { port: 8123 }.run(&fakes.ports);

        assert_eq!(started.status, Some(ServerStatus::On { port: 8123 }));
        assert_eq!(fakes.server.handed()[0][0].id, AssistantId(1));
    }

    #[test]
    fn a_loose_file_starts_nothing() {
        let fakes = fakes(Vec::new());
        fakes.file.refuse(Some(loose()));

        let started = StartServer { port: 8123 }.run(&fakes.ports);

        assert_eq!(started.status, None);
        assert_eq!(started.loaded, Err(loose()));
        assert_eq!(fakes.server.status(), ServerStatus::Off);
        assert!(fakes.server.handed().is_empty());
    }

    #[test]
    fn a_port_in_use_comes_back_as_not_running() {
        let fakes = fakes(Vec::new());
        fakes.server.answer(Some(Reason::AddrInUse));

        let started = StartServer { port: 8123 }.run(&fakes.ports);

        assert_eq!(
            started.status,
            Some(ServerStatus::NotRunning(Reason::AddrInUse))
        );
    }
}
