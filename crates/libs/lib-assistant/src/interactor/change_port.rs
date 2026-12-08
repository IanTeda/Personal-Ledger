use std::cell::Cell;

use crate::protocols::{AssistantServer, ServerSwitch};
use crate::server::ServerStatus;
use crate::{Error, Result};

/// The ports Change port takes: below 1024 a port needs the administrator on most systems.
const PORTS: std::ops::RangeInclusive<u16> = 1024..=65535;

/// Change the port the Assistant server binds (ADR-0068). With the server on, the new port is
/// bound before the old one is released, so a port in use changes nothing; then the port is
/// written. With it off, the port is only written. A port a flag or the environment sets is never
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangePort {
    pub port: u16,
}

impl ChangePort {
    /// Whether the server moved: `false` when it wasn't on, so only the file changed.
    ///
    /// # Errors
    /// [`Error::PortOverridden`], [`Error::PortOutOfRange`] and [`Error::SamePort`] before
    /// anything is tried; [`Error::PortTaken`] when the server can't bind the port, and
    /// [`Error::WriteFailed`] when it can't be written, each leaving the server where it was.
    pub fn run(
        self,
        switch: &dyn ServerSwitch,
        server: &dyn AssistantServer,
        port: &Cell<u16>,
    ) -> Result<bool> {
        let current = port.get();
        if switch.port_override().is_some() {
            return Err(Error::PortOverridden);
        }
        if !PORTS.contains(&self.port) {
            return Err(Error::PortOutOfRange);
        }
        if self.port == current {
            return Err(Error::SamePort(current));
        }
        let moved = matches!(server.status(), ServerStatus::On { .. });
        if moved && let Err(error) = server.move_to(self.port) {
            tracing::warn!(%error, port = self.port, "The Assistant server stayed on its port");
            return Err(error);
        }
        if let Err(error) = switch.write_port(self.port) {
            if moved && let Err(back) = server.move_to(current) {
                tracing::error!(error = %back, port = current, "The Assistant server couldn't move back to its port");
            }
            return Err(error);
        }
        port.set(self.port);
        tracing::info!(
            port = self.port,
            moved,
            "Changed the Assistant server's port"
        );
        Ok(moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reason;
    use crate::interactor::test_support::fakes;

    #[test]
    fn a_port_outside_1024_to_65535_or_the_current_one_is_refused_writing_nothing() {
        let fakes = fakes(Vec::new());

        for port in [0, 80, 1023] {
            assert_eq!(
                ChangePort { port }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
                Err(Error::PortOutOfRange),
                "{port}"
            );
        }
        assert_eq!(
            ChangePort { port: 7421 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Err(Error::SamePort(7421))
        );
        assert!(fakes.switch.ports().is_empty());
        assert_eq!(fakes.ports.port.get(), 7421);
    }

    #[test]
    fn an_overridden_port_is_refused_writing_nothing() {
        let fakes = fakes(Vec::new());
        fakes
            .switch
            .override_port("PERSONAL_LEDGER_AI_ASSISTANTS__PORT");

        assert_eq!(
            ChangePort { port: 7430 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Err(Error::PortOverridden)
        );
        assert!(fakes.switch.ports().is_empty());
    }

    #[test]
    fn with_the_server_off_the_port_is_only_written() {
        let fakes = fakes(Vec::new());

        assert_eq!(
            ChangePort { port: 7430 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Ok(false)
        );

        assert_eq!(fakes.switch.ports(), [7430]);
        assert_eq!(fakes.ports.port.get(), 7430);
        assert_eq!(fakes.server.status(), ServerStatus::Off);
    }

    #[test]
    fn with_the_server_on_and_the_port_free_it_moves_then_writes() {
        let fakes = fakes(Vec::new());
        fakes.server.start(7421);

        assert_eq!(
            ChangePort { port: 7430 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Ok(true)
        );

        assert_eq!(fakes.server.status(), ServerStatus::On { port: 7430 });
        assert_eq!(fakes.switch.ports(), [7430]);
        assert_eq!(fakes.ports.port.get(), 7430);
    }

    #[test]
    fn with_the_port_taken_nothing_is_written_and_the_old_port_still_serves() {
        let fakes = fakes(Vec::new());
        fakes.server.start(7421);
        fakes.server.answer(Some(Reason::AddrInUse));

        assert_eq!(
            ChangePort { port: 7422 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Err(Error::PortTaken {
                port: 7422,
                reason: Reason::AddrInUse
            })
        );

        assert_eq!(fakes.server.status(), ServerStatus::On { port: 7421 });
        assert!(fakes.switch.ports().is_empty());
        assert_eq!(fakes.ports.port.get(), 7421);
    }

    #[test]
    fn a_port_that_wont_write_moves_the_server_back() {
        let fakes = fakes(Vec::new());
        fakes.server.start(7421);
        fakes.switch.fail();

        assert_eq!(
            ChangePort { port: 7430 }.run(&*fakes.switch, &*fakes.server, &fakes.ports.port),
            Err(Error::WriteFailed)
        );

        assert_eq!(fakes.server.status(), ServerStatus::On { port: 7421 });
        assert_eq!(fakes.ports.port.get(), 7421);
    }
}
