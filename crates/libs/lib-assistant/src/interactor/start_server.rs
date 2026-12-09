use super::hand_over_loaded;
use crate::protocols::{AssistantServer, AssistantsFile};
use crate::server::ServerStatus;
use crate::{DeviceAssistants, Result};

/// What a start found: a configuration file refused, which kept it from starting, or the files as
/// read and the server's status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    Refused(DeviceAssistants),
    Ran {
        loaded: Result<DeviceAssistants>,
        status: ServerStatus,
    },
}

/// Start the server on `port` unless a configuration file failed its ownership check or its read
/// (ADR-0076), then hand it the Assistants kept. A refused file starts nothing; a port that can't
/// be bound comes back as `NotRunning`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartServer {
    pub port: u16,
}

impl StartServer {
    pub fn run(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Started {
        let loaded = file.read();
        if let Ok(device) = &loaded
            && !device.refused.is_empty()
        {
            tracing::warn!(
                refused = device.refused.len(),
                "Didn't start the Assistant server: a configuration file was refused"
            );
            return Started::Refused(device.clone());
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
    use crate::entity::{Refusal, RefusedFile};
    use crate::interactor::test_support::{fakes, kept};

    fn loose() -> RefusedFile {
        RefusedFile {
            path: "/home/me/.config/personal-ledger/personal-ledger.conf".into(),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: false,
            },
        }
    }

    #[test]
    fn a_start_hands_the_server_the_assistants() {
        let fakes = fakes(vec![kept("a")]);

        let started = StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert!(matches!(
            started,
            Started::Ran {
                status: ServerStatus::On { port: 8123 },
                ..
            }
        ));
        assert_eq!(fakes.server.handed()[0][0].name, "a");
    }

    #[test]
    fn a_start_reads_the_file_once() {
        let fakes = fakes(vec![kept("a")]);

        StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert_eq!(fakes.file.reads(), 1);
    }

    #[test]
    fn a_loose_file_starts_nothing() {
        let fakes = fakes(vec![kept("a")]);
        fakes.file.refuse_files(vec![loose()]);

        let started = StartServer { port: 8123 }.run(&*fakes.ports.file, &*fakes.ports.server);

        assert_eq!(
            started,
            Started::Refused(DeviceAssistants {
                assistants: vec![kept("a")],
                refused: vec![loose()],
            })
        );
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
