use super::{hand_over_afresh, users_own};
use crate::Result;
use crate::protocols::{AssistantServer, AssistantsFile};

/// Revoke the Assistant named `.0`: its section, token hash included, is removed from the user's
/// file, so its token no longer passes the bearer check (ADR-0067). Each Ledger keeps its Assistant
/// Permission (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeAssistant(pub String);

impl RevokeAssistant {
    /// Hands the server the Assistants left, so the token stops passing at once. Refuses an
    /// Assistant no longer on the device, one another file sets, or a file that won't write.
    pub fn run(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Result<()> {
        let outcome = self.apply(file, server);
        match &outcome {
            Ok(()) => tracing::info!("Revoked an Assistant"),
            Err(refusal) => tracing::info!(%refusal, "Refused to revoke an Assistant"),
        }
        outcome
    }

    fn apply(self, file: &dyn AssistantsFile, server: &dyn AssistantServer) -> Result<()> {
        let assistant = users_own(&file.read()?, &self.0)?;
        file.remove(&assistant.name)?;
        hand_over_afresh(file, server)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::entity::TokenHash;
    use crate::fake::{FakeServer, InMemoryAssistantsFile};
    use crate::interactor::test_support::{kept, overriding, overriding_file};

    #[test]
    fn revoking_hands_the_server_the_assistants_left() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a"), kept("b")]);
        let server = FakeServer::default();

        RevokeAssistant(" A ".into())
            .run(&file, &server)
            .expect("a kept Assistant is revoked");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| served.name.as_str())
                .collect::<Vec<_>>(),
            ["b"]
        );
        assert!(
            handed[0]
                .iter()
                .all(|served| served.token_hash != TokenHash::of("a")),
            "the revoked token is no longer served"
        );
        assert_eq!(
            file.read().map(|device| device.assistants),
            Ok(vec![kept("b")])
        );
    }

    #[test]
    fn an_assistant_not_kept_or_set_by_another_file_is_refused_and_nothing_handed() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a"), overriding("Team bot")]);
        let server = FakeServer::default();

        assert_eq!(
            RevokeAssistant("c".into()).run(&file, &server),
            Err(Error::NotFound)
        );
        assert_eq!(
            RevokeAssistant("team bot".into()).run(&file, &server),
            Err(Error::Overridden {
                file: overriding_file()
            })
        );
        assert!(server.handed().is_empty());
        assert_eq!(file.writes(), 0);
    }
}
