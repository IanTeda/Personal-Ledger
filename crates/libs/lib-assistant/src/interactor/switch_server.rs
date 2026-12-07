use super::start_server::{StartServer, Started};
use crate::Result;
use crate::protocols::AssistantPorts;

/// What a switch did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switched {
    Stopped,
    Started(Started),
}

/// Write the Assistant server's switch to device Configuration, then stop the server or start it
/// on `port` as [`StartServer`] does. A value that won't write starts and stops nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchServer {
    pub enabled: bool,
    pub port: u16,
}

impl SwitchServer {
    pub fn run(self, ports: &AssistantPorts) -> Result<Switched> {
        if let Err(error) = ports.switch.write_enabled(self.enabled) {
            tracing::warn!(%error, enabled = self.enabled, "The Assistant server switch wasn't saved");
            return Err(error);
        }
        if self.enabled {
            return Ok(Switched::Started(
                StartServer { port: self.port }.run(ports),
            ));
        }
        ports.server.stop();
        tracing::info!("Stopped the Assistant server");
        Ok(Switched::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::presenter::test_support::fakes;
    use crate::protocols::AssistantServer;
    use crate::server::ServerStatus;

    #[test]
    fn a_switch_write_that_fails_starts_and_stops_nothing() {
        let fakes = fakes(Vec::new());
        fakes.server.start(8123);
        fakes.switch.fail();

        let result = SwitchServer {
            enabled: false,
            port: 8123,
        }
        .run(&fakes.ports);
        assert_eq!(result, Err(Error::WriteFailed));
        assert_eq!(fakes.server.status(), ServerStatus::On { port: 8123 });

        let fresh = crate::presenter::test_support::fakes(Vec::new());
        fresh.switch.fail();
        assert!(
            SwitchServer {
                enabled: true,
                port: 8123
            }
            .run(&fresh.ports)
            .is_err()
        );
        assert_eq!(fresh.server.status(), ServerStatus::Off);
        assert!(fresh.server.handed().is_empty());
    }

    #[test]
    fn switching_on_writes_then_starts_and_off_stops() {
        let fakes = fakes(Vec::new());

        let on = SwitchServer {
            enabled: true,
            port: 8123,
        }
        .run(&fakes.ports);
        assert_eq!(
            on.map(|switched| matches!(
                switched,
                Switched::Started(Started {
                    status: Some(ServerStatus::On { port: 8123 }),
                    ..
                })
            )),
            Ok(true)
        );
        assert_eq!(
            SwitchServer {
                enabled: false,
                port: 8123
            }
            .run(&fakes.ports),
            Ok(Switched::Stopped)
        );
        assert_eq!(fakes.switch.written(), vec![true, false]);
        assert_eq!(fakes.server.status(), ServerStatus::Off);
    }
}
