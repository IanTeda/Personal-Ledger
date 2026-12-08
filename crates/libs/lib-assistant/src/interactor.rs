//! One Interactor per Assistant intent, each a request value whose `run` takes the ports it needs.
//! Each reads the file, checks its rule, and writes the whole file back only when the rule holds,
//! so a refusal leaves the file as it was. Each logs its outcome at `info` by the Assistant's id,
//! never its name or token (ADR-0047), but Record uses, a read record, which logs at `debug`
//! (#1743).

mod add_assistant;
mod change_port;
mod edit_assistant;
mod record_uses;
mod revoke_assistant;
mod rotate_token;
mod start_server;
mod switch_server;

pub use add_assistant::{AddAssistant, Added};
pub use change_port::ChangePort;
pub use edit_assistant::EditAssistant;
pub use record_uses::RecordUses;
pub use revoke_assistant::RevokeAssistant;
pub use rotate_token::{RotateToken, Rotated};
pub use start_server::{StartServer, Started};
pub use switch_server::{SwitchServer, Switched};

use crate::protocols::AssistantServer;
use crate::server::ServedAssistant;
use crate::{Assistant, Error, Result};

/// Hands the server `assistants`, the list just written. The MCP server never reads
/// `assistants.conf`, so each Interactor that changes it hands the server the new list itself, and
/// a token revoked or rotated stops passing the bearer check at once, whoever ran it.
fn hand_over(server: &dyn AssistantServer, assistants: &[Assistant]) {
    server.set_assistants(
        assistants
            .iter()
            .map(|assistant| ServedAssistant {
                id: assistant.id,
                name: assistant.name.clone(),
                token_hash: assistant.token_sha256.clone(),
                access: assistant.access.clone(),
                approve: assistant.approve,
            })
            .collect(),
    );
}

/// [`hand_over`] over a read of the file. A file that won't read hands the server none, so an
/// Assistant just revoked can't stay served. The adapter has logged every failure but a loose file,
/// which only this logs.
fn hand_over_loaded(server: &dyn AssistantServer, loaded: &Result<Vec<Assistant>>) {
    let assistants = match loaded {
        Ok(assistants) => assistants.as_slice(),
        Err(error) => {
            if matches!(error, Error::NotRestricted { .. }) {
                tracing::warn!(%error, "Handed the Assistant server no Assistants: the file isn't restricted");
            }
            &[]
        }
    };
    hand_over(server, assistants);
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::Cell;
    use std::rc::Rc;

    use lib_core::{Clock, Date};

    use crate::entity::{Access, Approval, Assistant, AssistantDraft, AssistantId, TokenHash};
    use crate::fake::{
        FakeServer, FixedMint, InMemoryAssistantsFile, RecordingClipboard, RecordingSwitch,
        sample_domains,
    };
    use crate::protocols::AssistantPorts;

    pub fn day(text: &str) -> Date {
        text.parse().expect("an ISO date in a test")
    }

    pub fn draft(name: &str, levels: &[(&str, Access)]) -> AssistantDraft {
        AssistantDraft {
            name: name.into(),
            access: levels.iter().copied().collect(),
            approve: Approval::Ask,
        }
    }

    pub fn kept(id: u32, name: &str) -> Assistant {
        Assistant {
            id: AssistantId(id),
            name: name.into(),
            access: [("tags", Access::Read)].into_iter().collect(),
            token_sha256: TokenHash::of(name),
            created: day("2026-11-01"),
            last_used: None,
            approve: Approval::Ask,
        }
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
