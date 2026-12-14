use lib_core::Date;

use super::hand_over_afresh;
use crate::entity::{Assistant, Token, kept_name};
use crate::protocols::{AssistantServer, AssistantsFile, TokenMint};
use crate::{Error, Result};

/// Add an Assistant named `name`, on `today`, with a newly minted token (ADR-0067). It grants
/// nothing: what it may do is each Ledger's Assistant Permission (ADR-0076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddAssistant {
    pub name: String,
    pub today: Date,
}

/// An added Assistant and its token: the one time the token is known, to be shown once and dropped.
#[derive(Debug, Clone)]
pub struct Added {
    pub assistant: Assistant,
    pub token: Token,
}

impl AddAssistant {
    /// Writes the Assistant's section to the user's file, keeping only the token's hash, hands the
    /// server every Assistant kept, and returns it with the token. Refuses a blank name, a name an
    /// Assistant on the device has (trimmed, case-folded), a refused file, or one that won't write.
    pub fn run(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Added> {
        let outcome = self.apply(file, mint, server);
        match &outcome {
            Ok(_) => tracing::info!("Added an Assistant"),
            Err(refusal) => tracing::info!(%refusal, "Refused to add an Assistant"),
        }
        outcome
    }

    fn apply(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Added> {
        let name = kept_name(&self.name)?;
        let device = file.read()?;
        if let Some(refused) = device.refused.first() {
            return Err(Error::Refused(refused.clone()));
        }
        if device.named(&name).is_some() {
            return Err(Error::NameInUse);
        }
        let token = mint.mint();
        file.add(&name, &token.hash(), self.today)?;
        let device = hand_over_afresh(file, server)?;
        let assistant = device.named(&name).cloned().ok_or(Error::WriteFailed)?;
        Ok(Added { assistant, token })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::entity::{AssistantSource, Refusal, RefusedFile, TokenHash};
    use crate::fake::{FakeServer, FixedMint, InMemoryAssistantsFile};
    use crate::interactor::test_support::{day, kept, overriding};

    fn add(name: &str) -> AddAssistant {
        AddAssistant {
            name: name.into(),
            today: day("2026-12-07"),
        }
    }

    #[test]
    fn adding_hands_the_server_every_assistant_with_the_new_tokens_hash() {
        let file = InMemoryAssistantsFile::holding(vec![kept("a")]);
        let server = FakeServer::default();

        let added = add("b")
            .run(&file, &FixedMint([4; 32]), &server)
            .expect("a new name");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| (served.name.as_str(), served.token_hash.clone()))
                .collect::<Vec<_>>(),
            [("a", TokenHash::of("a")), ("b", added.token.hash())]
        );
    }

    #[test]
    fn adding_keeps_the_tokens_hash_in_the_users_file_and_returns_the_token_once() {
        let file = InMemoryAssistantsFile::default();
        let mint = FixedMint([9; 32]);

        let added = add(" Claude \n Code ")
            .run(&file, &mint, &FakeServer::default())
            .expect("a new name");

        assert!(added.token.expose_secret().starts_with("plk_"));
        assert_eq!(added.token.expose_secret(), mint.mint().expose_secret());
        let kept = file.read().expect("the in-memory file reads").assistants;
        assert_eq!(
            kept,
            vec![Assistant {
                name: "Claude Code".into(),
                token_sha256: TokenHash::of(added.token.expose_secret()),
                created: day("2026-12-07"),
                source: AssistantSource::User,
                log_access: false,
            }]
        );
        assert_eq!(kept.first(), Some(&added.assistant));
    }

    #[test]
    fn a_blank_name_or_one_in_use_is_refused_and_nothing_is_written() {
        let file =
            InMemoryAssistantsFile::holding(vec![kept("Claude Code"), overriding("Team bot")]);
        let server = FakeServer::default();

        for (name, refusal) in [
            ("  ", Error::NameRequired),
            (" claude  CODE ", Error::NameInUse),
            ("team bot", Error::NameInUse),
        ] {
            assert_eq!(
                add(name)
                    .run(&file, &FixedMint([1; 32]), &server)
                    .map(|added| added.assistant),
                Err(refusal),
                "{name:?}"
            );
        }
        assert!(server.handed().is_empty());
        assert_eq!(file.writes(), 0);
    }

    #[test]
    fn with_a_refused_file_nothing_is_added() {
        let file = InMemoryAssistantsFile::default();
        let loose = RefusedFile {
            path: PathBuf::from("/home/me/.config/personal-ledger/personal-ledger.conf"),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: false,
            },
        };
        file.refuse_files(vec![loose.clone()]);

        assert_eq!(
            add("a")
                .run(&file, &FixedMint([1; 32]), &FakeServer::default())
                .map(|added| added.assistant),
            Err(Error::Refused(loose))
        );
        assert_eq!(file.writes(), 0);
    }
}
