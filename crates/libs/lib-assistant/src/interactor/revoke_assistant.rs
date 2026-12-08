use super::hand_over;
use crate::entity::AssistantId;
use crate::protocols::{AssistantServer, AssistantsFile};
use crate::{Error, Result};

/// Revoke an Assistant: its entry, token hash included, is removed, so its token no longer passes
/// the bearer check (ADR-0067).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevokeAssistant(pub AssistantId);

impl RevokeAssistant {
    /// Hands the server the Assistants left, so the token stops passing at once. Refuses an
    /// Assistant no longer kept, or a file that won't read or write.
    pub fn run(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Result<()> {
        let outcome = self.apply(file, server);
        match &outcome {
            Ok(()) => tracing::info!(assistant_id = %self.0, "Revoked an Assistant"),
            Err(refusal) => {
                tracing::info!(assistant_id = %self.0, %refusal, "Refused to revoke an Assistant");
            }
        }
        outcome
    }

    fn apply(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Result<()> {
        let mut assistants = file.read()?;
        let before = assistants.len();
        assistants.retain(|kept| kept.id != self.0);
        if assistants.len() == before {
            return Err(Error::NotFound(self.0));
        }
        file.write(&assistants)?;
        hand_over(server, &assistants);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::TokenHash;
    use crate::fake::{FakeServer, InMemoryAssistantsFile};
    use crate::interactor::test_support::kept;

    #[test]
    fn revoking_hands_the_server_the_assistants_left() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);
        let server = FakeServer::default();

        RevokeAssistant(AssistantId(1))
            .run(&file, &server)
            .expect("a kept Assistant is revoked");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0].iter().map(|served| served.id).collect::<Vec<_>>(),
            [AssistantId(2)]
        );
        assert!(
            handed[0]
                .iter()
                .all(|served| served.token_hash != TokenHash::of("a")),
            "the revoked token is no longer served"
        );
    }

    #[test]
    fn a_refused_revoke_hands_the_server_nothing() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);
        let server = FakeServer::default();

        assert!(RevokeAssistant(AssistantId(3)).run(&file, &server).is_err());
        assert!(server.handed().is_empty());
    }

    #[test]
    fn revoking_removes_only_that_entry() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);

        assert_eq!(
            RevokeAssistant(AssistantId(1)).run(&file, &FakeServer::default()),
            Ok(())
        );
        assert_eq!(file.read(), Ok(vec![kept(2, "b")]));
    }

    #[test]
    fn an_assistant_no_longer_kept_is_refused() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);

        assert_eq!(
            RevokeAssistant(AssistantId(3)).run(&file, &FakeServer::default()),
            Err(Error::NotFound(AssistantId(3)))
        );
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }
}
