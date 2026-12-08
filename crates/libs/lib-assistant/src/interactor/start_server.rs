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
/// Assistant just revoked can't stay served. The adapter has logged every failure but a loose
/// file, which only this logs.
pub(crate) fn hand_over(ports: &AssistantPorts) {
    hand_over_loaded(ports, &ports.file.read());
}

/// [`hand_over`] over a read the caller already made.
fn hand_over_loaded(ports: &AssistantPorts, loaded: &Result<Vec<Assistant>>) {
    let assistants = match loaded {
        Ok(assistants) => assistants.as_slice(),
        Err(error) => {
            if matches!(error, Error::NotRestricted { .. }) {
                tracing::warn!(%error, "Handed the Assistant server no Assistants: the file isn't restricted");
            }
            &[]
        }
    };
    ports.server.set_assistants(served(assistants));
}

/// What a start found: a loose file that kept it from starting, or the file as read and the
/// server's status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    Refused(Error),
    Ran {
        loaded: Result<Vec<Assistant>>,
        status: ServerStatus,
    },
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
            return Started::Refused(error.clone());
        }
        let status = ports.server.start(self.port);
        hand_over_loaded(ports, &loaded);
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
        Started::Ran { loaded, status }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reason;
    use crate::entity::{AssistantId, Chmod};
    use crate::interactor::test_support::fakes;
    use crate::interactor::test_support::kept;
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

        assert!(matches!(
            started,
            Started::Ran {
                status: ServerStatus::On { port: 8123 },
                ..
            }
        ));
        assert_eq!(fakes.server.handed()[0][0].id, AssistantId(1));
    }

    #[test]
    fn a_start_reads_the_file_once() {
        let fakes = fakes(vec![kept(1, "a")]);

        StartServer { port: 8123 }.run(&fakes.ports);

        assert_eq!(fakes.file.reads(), 1);
    }

    #[test]
    fn a_loose_file_starts_nothing() {
        let fakes = fakes(Vec::new());
        fakes.file.refuse(Some(loose()));

        let started = StartServer { port: 8123 }.run(&fakes.ports);

        assert_eq!(started, Started::Refused(loose()));
        assert_eq!(fakes.server.status(), ServerStatus::Off);
        assert!(fakes.server.handed().is_empty());
    }

    #[test]
    fn a_port_in_use_comes_back_as_not_running() {
        let fakes = fakes(Vec::new());
        fakes.server.answer(Some(Reason::AddrInUse));

        let started = StartServer { port: 8123 }.run(&fakes.ports);

        assert!(matches!(
            started,
            Started::Ran {
                status: ServerStatus::NotRunning(Reason::AddrInUse),
                ..
            }
        ));
    }
}
