use super::{hand_over_afresh, users_own};
use crate::entity::{Assistant, Token};
use crate::protocols::{AssistantServer, AssistantsFile, TokenMint};
use crate::{Error, Result};

/// Rotate the token of the Assistant named `.0`: a newly minted one replaces it, so the current
/// token stops passing the bearer check at once, with no grace period (ADR-0067). Only the kept
/// hash changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotateToken(pub String);

/// A rotated Assistant and its new token: the one time the token is known, to be shown once and
/// dropped.
#[derive(Debug, Clone)]
pub struct Rotated {
    pub assistant: Assistant,
    pub token: Token,
}

impl RotateToken {
    /// Writes the new token's hash over the old one, hands the server every Assistant kept, so the
    /// old token stops passing at once, and returns the Assistant with its token. Refuses an
    /// Assistant no longer on the device, one another file sets, or a file that won't write.
    pub fn run(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Rotated> {
        let outcome = self.apply(file, mint, server);
        match &outcome {
            Ok(_) => tracing::info!("Rotated an Assistant's token"),
            Err(refusal) => tracing::info!(%refusal, "Refused to rotate an Assistant's token"),
        }
        outcome
    }

    fn apply(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Rotated> {
        let assistant = users_own(&file.read()?, &self.0)?;
        let token = mint.mint();
        file.replace_token(&assistant.name, &token.hash())?;
        let device = hand_over_afresh(file, server)?;
        let assistant = device
            .named(&assistant.name)
            .cloned()
            .ok_or(Error::WriteFailed)?;
        Ok(Rotated { assistant, token })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::TokenHash;
    use crate::fake::{FakeServer, FixedMint, InMemoryAssistantsFile};
    use crate::interactor::test_support::{kept, overriding, overriding_file};

    #[test]
    fn rotating_hands_the_server_the_new_hash_in_place_of_the_old() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a"), kept("b")]);
        let server = FakeServer::default();

        let rotated = RotateToken("A".into())
            .run(&file, &FixedMint([5; 32]), &server)
            .expect("the Assistant is kept");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| (served.name.as_str(), served.token_hash.clone()))
                .collect::<Vec<_>>(),
            [("a", rotated.token.hash()), ("b", TokenHash::of("b"))]
        );
    }

    #[test]
    fn rotating_replaces_only_the_hash_and_returns_the_new_token_once() {
        let file = InMemoryAssistantsFile::holding(vec![kept("Claude Code"), kept("Desk")]);
        let mint = FixedMint([9; 32]);

        let rotated = RotateToken("claude code".into())
            .run(&file, &mint, &FakeServer::default())
            .expect("the Assistant is kept");

        assert_eq!(rotated.token.expose_secret(), mint.mint().expose_secret());
        let expected = Assistant {
            token_sha256: TokenHash::of(rotated.token.expose_secret()),
            ..kept("Claude Code")
        };
        assert_eq!(
            file.read().map(|device| device.assistants),
            Ok(vec![expected.clone(), kept("Desk")])
        );
        assert_eq!(rotated.assistant, expected);
    }

    #[test]
    fn an_assistant_not_kept_or_set_by_another_file_is_refused_and_nothing_written() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a"), overriding("Team bot")]);
        let server = FakeServer::default();

        let refused = |name: &str| {
            RotateToken(name.into())
                .run(&file, &FixedMint([1; 32]), &server)
                .map(|rotated| rotated.assistant)
        };
        assert_eq!(refused("c"), Err(Error::NotFound));
        assert_eq!(
            refused("Team bot"),
            Err(Error::Overridden {
                file: overriding_file()
            })
        );
        assert!(server.handed().is_empty());
        assert_eq!(file.writes(), 0);
    }

    #[test]
    fn a_file_that_wont_write_is_refused() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a")]);
        file.refuse(Some(Error::WriteFailed));
        let server = FakeServer::default();

        let refused = RotateToken("a".into()).run(&file, &FixedMint([1; 32]), &server);

        assert!(refused.is_err());
        assert!(server.handed().is_empty());
    }
}
