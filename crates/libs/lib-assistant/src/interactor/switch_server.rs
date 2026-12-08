use super::start_server::{StartServer, Started};
use crate::Result;
use crate::protocols::{AssistantServer, AssistantsFile, ServerSwitch};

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
    pub fn run(
        self,
        switch: &dyn ServerSwitch,
        file: &dyn AssistantsFile,
        server: &dyn AssistantServer,
    ) -> Result<Switched> {
        switch.write_enabled(self.enabled)?;
        if self.enabled {
            return Ok(Switched::Started(
                StartServer { port: self.port }.run(file, server),
            ));
        }
        server.stop();
        tracing::info!("Stopped the Assistant server");
        Ok(Switched::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::interactor::test_support::fakes;
    use crate::server::ServerStatus;

    #[test]
    fn a_switch_write_that_fails_stops_nothing() {
        let fakes = fakes(Vec::new());
        fakes.server.start(8123);
        fakes.switch.fail();

        let result = SwitchServer {
            enabled: false,
            port: 8123,
        }
        .run(&*fakes.switch, &*fakes.file, &*fakes.server);

        assert_eq!(result, Err(Error::WriteFailed));
        assert_eq!(fakes.server.status(), ServerStatus::On { port: 8123 });
    }

    #[test]
    fn a_switch_write_that_fails_starts_nothing() {
        let fakes = fakes(Vec::new());
        fakes.switch.fail();

        let result = SwitchServer {
            enabled: true,
            port: 8123,
        }
        .run(&*fakes.switch, &*fakes.file, &*fakes.server);

        assert!(result.is_err());
        assert_eq!(fakes.server.status(), ServerStatus::Off);
        assert!(fakes.server.handed().is_empty());
    }

    #[test]
    fn switching_on_writes_then_starts_and_off_stops() {
        let fakes = fakes(Vec::new());

        let on = SwitchServer {
            enabled: true,
            port: 8123,
        }
        .run(&*fakes.switch, &*fakes.file, &*fakes.server);
        assert_eq!(
            on.map(|switched| matches!(
                switched,
                Switched::Started(Started::Ran {
                    status: ServerStatus::On { port: 8123 },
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
            .run(&*fakes.switch, &*fakes.file, &*fakes.server),
            Ok(Switched::Stopped)
        );
        assert_eq!(fakes.switch.written(), vec![true, false]);
        assert_eq!(fakes.server.status(), ServerStatus::Off);
    }
}
