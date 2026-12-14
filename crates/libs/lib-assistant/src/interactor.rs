//! One Interactor per Assistant intent, each a request value whose `run` takes the ports it needs.
//! Each reads the device's Assistants, checks its rule, and writes its one section only when the
//! rule holds, so a refusal leaves the file as it was. Each logs its outcome at `info`, never the
//! Assistant's name or token (ADR-0047). Record uses is the one that writes the Open Ledger's
//! Assistant Permission rather than the file, and, a read record, logs at `debug` (ADR-0076).

mod add_assistant;
mod change_port;
mod record_uses;
mod remove_permission;
mod revoke_assistant;
mod rotate_token;
mod set_approve;
mod set_level;
mod set_log_access;
mod start_server;
mod switch_server;

pub use add_assistant::{AddAssistant, Added};
pub use change_port::ChangePort;
pub use record_uses::RecordUses;
pub use remove_permission::RemovePermission;
pub use revoke_assistant::RevokeAssistant;
pub use rotate_token::{RotateToken, Rotated};
pub use set_approve::SetApprove;
pub use set_level::SetLevel;
pub use set_log_access::SetLogAccess;
pub use start_server::{StartServer, Started};
pub use switch_server::{SwitchServer, Switched};

use crate::protocols::{AssistantServer, AssistantsFile};
use crate::server::{DeviceAccess, ServedAssistant};
use crate::{Assistant, DeviceAssistants, Error, Result};

/// Hands the server `assistants`. The MCP server never reads the configuration files, so each
/// Interactor that changes them hands the server the new list itself, and a token revoked or
/// rotated stops passing the bearer check at once, whoever ran it.
fn hand_over(server: &dyn AssistantServer, assistants: &[Assistant]) {
    server.set_assistants(
        assistants
            .iter()
            .map(|assistant| ServedAssistant {
                name: assistant.name.clone(),
                token_hash: assistant.token_sha256.clone(),
                device: DeviceAccess {
                    log_access: assistant.log_access,
                },
            })
            .collect(),
    );
}

/// [`hand_over`] over a read of the files. Files that won't read hand the server none, so an
/// Assistant just revoked can't stay served.
fn hand_over_loaded(server: &dyn AssistantServer, loaded: &Result<DeviceAssistants>) {
    let assistants = match loaded {
        Ok(device) => device.assistants.as_slice(),
        Err(_) => &[],
    };
    hand_over(server, assistants);
}

/// Reads the files again after a write and hands the server what they now hold.
fn hand_over_afresh(
    file: &dyn AssistantsFile,
    server: &dyn AssistantServer,
) -> Result<DeviceAssistants> {
    let loaded = file.read();
    hand_over_loaded(server, &loaded);
    loaded
}

/// The user's own Assistant named `name`, which Rotate token and Revoke may write: refused when
/// none has the name, or when another file sets it (ADR-0076).
fn users_own(device: &DeviceAssistants, name: &str) -> Result<Assistant> {
    let assistant = device.named(name).ok_or(Error::NotFound)?;
    match &assistant.source {
        crate::AssistantSource::User => Ok(assistant.clone()),
        crate::AssistantSource::Override(file) => Err(Error::Overridden { file: file.clone() }),
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::Cell;
    use std::rc::Rc;

    use lib_core::{Clock, Date};

    use crate::entity::{Assistant, AssistantSource, TokenHash};
    use crate::fake::{
        FakeServer, FixedMint, InMemoryAssistantsFile, RecordingClipboard, RecordingSwitch,
        sample_domains,
    };
    use crate::protocols::AssistantPorts;

    pub fn day(text: &str) -> Date {
        text.parse().expect("an ISO date in a test")
    }

    /// The user's own Assistant `name`, its token hash the hash of its name.
    pub fn kept(name: &str) -> Assistant {
        Assistant {
            name: name.into(),
            token_sha256: TokenHash::of(name),
            created: day("2026-11-01"),
            source: AssistantSource::User,
            log_access: false,
        }
    }

    /// An Assistant `name` set by the system file, an Override.
    pub fn overriding(name: &str) -> Assistant {
        Assistant {
            source: AssistantSource::Override(overriding_file()),
            ..kept(name)
        }
    }

    pub fn overriding_file() -> std::path::PathBuf {
        "/etc/personal-ledger/personal-ledger.conf".into()
    }

    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[crate::msg::LAYER]);
    }

    /// The fakes behind the ports, for a test to read back.
    pub struct Fakes {
        pub file: Rc<InMemoryAssistantsFile>,
        pub server: Rc<FakeServer>,
        pub switch: Rc<RecordingSwitch>,
        pub clipboard: Rc<RecordingClipboard>,
        pub ports: AssistantPorts,
    }

    /// The ports over a file holding `assistants`, the seven sample domains with Transactions the
    /// one that writes, a server that binds, and today 7 December 2026.
    pub fn fakes(assistants: Vec<Assistant>) -> Fakes {
        locale();
        let file = Rc::new(InMemoryAssistantsFile::holding(assistants));
        let server = Rc::new(FakeServer::default());
        let switch = Rc::new(RecordingSwitch::default());
        let clipboard = Rc::new(RecordingClipboard::default());
        let ports = AssistantPorts {
            file: file.clone(),
            mint: Rc::new(FixedMint([7; 32])),
            server: server.clone(),
            domains: sample_domains(),
            device: crate::DeviceOffering::serving([lib_viper::assistant::LOG_DOMAIN.to_owned()]),
            switch: switch.clone(),
            clipboard: clipboard.clone(),
            clock: Clock::fixed(day("2026-12-07")),
            port: Rc::new(Cell::new(7421)),
        };
        Fakes {
            file,
            server,
            switch,
            clipboard,
            ports,
        }
    }
}
