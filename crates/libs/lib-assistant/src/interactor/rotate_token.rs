use super::hand_over;
use crate::entity::{Assistant, AssistantId, Token};
use crate::protocols::{AssistantServer, AssistantsFile, TokenMint};
use crate::{Error, Result};

/// Rotate an Assistant's token: a newly minted one replaces it, so the current token stops passing
/// the bearer check at once, with no grace period (ADR-0067). Only the kept hash changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotateToken(pub AssistantId);

/// A rotated Assistant and its new token: the one time the token is known, to be shown once and
/// dropped.
#[derive(Debug, Clone)]
pub struct Rotated {
    pub assistant: Assistant,
    pub token: Token,
}

impl RotateToken {
    /// Writes the new token's hash over the old one, keeping the name, Added, access, Approve
    /// changes and Last used, hands the server every Assistant kept, so the old token stops
    /// passing at once, and returns the Assistant with its token. Refuses an Assistant no longer
    /// kept, or a file that won't read or write.
    pub fn run(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Rotated> {
        let outcome = self.apply(file, mint, server);
        match &outcome {
            Ok(_) => tracing::info!(assistant_id = %self.0, "Rotated an Assistant's token"),
            Err(refusal) => {
                tracing::info!(assistant_id = %self.0, %refusal, "Refused to rotate an Assistant's token");
            }
        }
        outcome
    }

    fn apply(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Rotated> {
        let mut assistants = file.read()?;
        let kept = assistants
            .iter_mut()
            .find(|kept| kept.id == self.0)
            .ok_or(Error::NotFound(self.0))?;
        let token = mint.mint();
        kept.token_sha256 = token.hash();
        let assistant = kept.clone();
        file.write(&assistants)?;
        hand_over(server, &assistants);
        Ok(Rotated { assistant, token })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Access, Approval, TokenHash};
    use crate::fake::{FakeServer, FixedMint, InMemoryAssistantsFile};
    use crate::interactor::test_support::{day, kept};

    #[test]
    fn rotating_hands_the_server_the_new_hash_in_place_of_the_old() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);
        let server = FakeServer::default();

        let rotated = RotateToken(AssistantId(1))
            .run(&file, &FixedMint([5; 32]), &server)
            .expect("the Assistant is kept");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| (served.id, served.token_hash.clone()))
                .collect::<Vec<_>>(),
            [
                (AssistantId(1), rotated.token.hash()),
                (AssistantId(2), TokenHash::of("b"))
            ]
        );
    }

    #[test]
    fn rotating_replaces_only_the_hash_and_returns_the_new_token_once() {
        let used = Assistant {
            access: [("tags", Access::ReadWrite), ("bills", Access::Read)]
                .into_iter()
                .collect(),
            last_used: Some(day("2026-12-05")),
            approve: Approval::Auto,
            ..kept(1, "Claude Code")
        };
        let file = InMemoryAssistantsFile::holding(vec![used.clone(), kept(2, "Desk")]);
        let mint = FixedMint([9; 32]);

        let rotated = RotateToken(AssistantId(1))
            .run(&file, &mint, &FakeServer::default())
            .expect("the Assistant is kept");

        assert!(rotated.token.expose_secret().starts_with("plk_"));
        assert_eq!(rotated.token.expose_secret(), mint.mint().expose_secret());
        let expected = Assistant {
            token_sha256: TokenHash::of(rotated.token.expose_secret()),
            ..used.clone()
        };
        assert_ne!(expected.token_sha256, used.token_sha256);
        assert_eq!(file.read(), Ok(vec![expected.clone(), kept(2, "Desk")]));
        assert_eq!(rotated.assistant, expected);
    }

    #[test]
    fn an_assistant_no_longer_kept_is_refused_and_nothing_is_written() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);

        let server = FakeServer::default();

        let refused = RotateToken(AssistantId(3)).run(&file, &FixedMint([1; 32]), &server);

        assert!(matches!(refused, Err(Error::NotFound(AssistantId(3)))));
        assert!(server.handed().is_empty());
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }

    #[test]
    fn a_file_that_wont_write_is_refused() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);
        file.refuse(Some(Error::WriteFailed));

        let server = FakeServer::default();

        let refused = RotateToken(AssistantId(1)).run(&file, &FixedMint([1; 32]), &server);

        assert!(refused.is_err());
        assert!(server.handed().is_empty());
    }
}
