use super::hand_over_loaded;
use crate::protocols::{AssistantServer, AssistantsFile};
use crate::server::ServerStatus;
use crate::{Assistant, Error, Result};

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
    pub fn run(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Started {
        let loaded = file.read();
        if let Err(error @ Error::NotRestricted { .. }) = &loaded {
            tracing::warn!(%error, "Didn't start the Assistant server: its file isn't restricted");
            return Started::Refused(error.clone());
        }
        let status = server.start(self.port);
        hand_over_loaded(server, &loaded);
        // A port that won't bind the adapter has already logged.
        if let ServerStatus::On { port } = status {
            tracing::info!(port, "Started the Assistant server");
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

    fn loose() -> Error {
        Error::NotRestricted {
            path: "assistants.conf".into(),
            fix: Chmod::File,
        }
    }

    #[test]
    fn a_start_hands_the_server_the_assistants() {
        let fakes = fakes(vec![kept(1, "a")]);

        let started = StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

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

        StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert_eq!(fakes.file.reads(), 1);
    }

    #[test]
    fn a_loose_file_starts_nothing() {
        let fakes = fakes(Vec::new());
        fakes.file.refuse(Some(loose()));

        let started = StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert_eq!(started, Started::Refused(loose()));
        assert_eq!(fakes.server.status(), ServerStatus::Off);
        assert!(fakes.server.handed().is_empty());
    }

    #[test]
    fn a_port_in_use_comes_back_as_not_running() {
        let fakes = fakes(Vec::new());
        fakes.server.answer(Some(Reason::AddrInUse));

        let started = StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert!(matches!(
            started,
            Started::Ran {
                status: ServerStatus::NotRunning(Reason::AddrInUse),
                ..
            }
        ));
    }
}
