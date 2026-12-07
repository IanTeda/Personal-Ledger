//! One Interactor per Assistant intent, each a request value whose `run` takes the ports it needs.
//! Each reads the file, checks its rule, and writes the whole file back only when the rule holds,
//! so a refusal leaves the file as it was. Each logs its outcome at `info` by the Assistant's id,
//! never its name or token (ADR-0047), but Record uses, a read record, which logs at `debug`
//! (#1743).

mod add_assistant;
mod edit_assistant;
mod record_uses;
mod revoke_assistant;
mod start_server;
mod switch_server;

pub use add_assistant::{AddAssistant, Added};
pub use edit_assistant::EditAssistant;
pub use record_uses::RecordUses;
pub use revoke_assistant::RevokeAssistant;
pub(crate) use start_server::hand_over;
pub use start_server::{StartServer, Started};
pub use switch_server::{SwitchServer, Switched};

#[cfg(test)]
pub(crate) mod test_support {
    use lib_core::Date;

    use crate::entity::{Access, Approval, Assistant, AssistantDraft, AssistantId, TokenHash};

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
}
