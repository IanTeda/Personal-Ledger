use lib_core::Date;

use super::hand_over;
use crate::entity::{Assistant, AssistantDraft, AssistantId, Token};
use crate::protocols::{AssistantServer, AssistantsFile, TokenMint};
use crate::{Error, Result};

/// Add the Assistant a draft describes, on `today`, with a newly minted token (ADR-0067).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddAssistant {
    pub draft: AssistantDraft,
    pub today: Date,
}

/// An added Assistant and its token: the one time the token is known, to be shown once and dropped.
#[derive(Debug, Clone)]
pub struct Added {
    pub assistant: Assistant,
    pub token: Token,
}

impl AddAssistant {
    /// Writes the Assistant under one more than the highest id kept, keeping only the token's hash,
    /// hands the server every Assistant kept, and returns it with the token. Refuses a blank name,
    /// or a file that won't read or write.
    pub fn run(
        self,
        file: &dyn AssistantsFile,
        mint: &dyn TokenMint,
        server: &dyn AssistantServer,
    ) -> Result<Added> {
        let outcome = self.apply(file, mint, server);
        match &outcome {
            Ok(added) => {
                tracing::info!(assistant_id = %added.assistant.id, "Added an Assistant");
            }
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
        let name = self.draft.name()?;
        let mut assistants = file.read()?;
        let highest = assistants.iter().map(|kept| kept.id.0).max().unwrap_or(0);
        let id = highest.checked_add(1).ok_or(Error::WriteFailed)?;
        let token = mint.mint();
        let assistant = Assistant {
            id: AssistantId(id),
            name,
            access: self.draft.access,
            token_sha256: token.hash(),
            created: self.today,
            last_used: None,
            approve: self.draft.approve,
        };
        assistants.push(assistant.clone());
        file.write(&assistants)?;
        hand_over(server, &assistants);
        Ok(Added { assistant, token })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Access, Approval, TokenHash};
    use crate::fake::{FakeServer, FixedMint, InMemoryAssistantsFile};
    use crate::interactor::test_support::{day, draft, kept};

    #[test]
    fn adding_hands_the_server_every_assistant_with_the_new_tokens_hash() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);
        let server = FakeServer::default();

        let added = AddAssistant {
            draft: draft("b", &[("tags", Access::Read)]),
            today: day("2026-12-07"),
        }
        .run(&file, &FixedMint([4; 32]), &server)
        .expect("a named Assistant");

        let handed = server.handed();
        assert_eq!(handed.len(), 1);
        assert_eq!(
            handed[0]
                .iter()
                .map(|served| (served.id, served.token_hash.clone()))
                .collect::<Vec<_>>(),
            [
                (AssistantId(1), TokenHash::of("a")),
                (AssistantId(2), added.token.hash())
            ]
        );
    }

    #[test]
    fn adding_keeps_the_tokens_hash_and_returns_the_token_once() {
        let file = InMemoryAssistantsFile::default();
        let mint = FixedMint([9; 32]);

        let added = AddAssistant {
            draft: draft(" Claude Code ", &[("tags", Access::Read)]),
            today: day("2026-12-07"),
        }
        .run(&file, &mint, &FakeServer::default())
        .expect("a named Assistant");

        assert!(added.token.expose_secret().starts_with("plk_"));
        assert_eq!(added.token.expose_secret(), mint.mint().expose_secret());
        let kept = file.read().expect("the in-memory file reads");
        assert_eq!(
            kept,
            vec![Assistant {
                id: AssistantId(1),
                name: "Claude Code".into(),
                access: [("tags", Access::Read)].into_iter().collect(),
                token_sha256: TokenHash::of(added.token.expose_secret()),
                created: day("2026-12-07"),
                last_used: None,
                approve: Approval::Ask,
            }]
        );
        assert_eq!(kept.first(), Some(&added.assistant));
    }

    #[test]
    fn adding_keeps_approve_changes_as_drafted() {
        let file = InMemoryAssistantsFile::default();

        let added = AddAssistant {
            draft: AssistantDraft {
                approve: Approval::Auto,
                ..draft("Desk", &[("tags", Access::ReadWrite)])
            },
            today: day("2026-12-07"),
        }
        .run(&file, &FixedMint([2; 32]), &FakeServer::default())
        .expect("a named Assistant");

        assert_eq!(added.assistant.approve, Approval::Auto);
        assert_eq!(
            file.read()
                .map(|kept| kept.first().map(|kept| kept.approve)),
            Ok(Some(Approval::Auto))
        );
    }

    #[test]
    fn a_new_assistant_takes_one_more_than_the_highest_id() {
        let file = InMemoryAssistantsFile::holding(vec![kept(4, "a"), kept(2, "b")]);

        let added = AddAssistant {
            draft: draft("c", &[]),
            today: day("2026-12-07"),
        }
        .run(&file, &FixedMint([1; 32]), &FakeServer::default())
        .expect("a named Assistant");

        assert_eq!(added.assistant.id, AssistantId(5));
        assert_eq!(file.read().map(|kept| kept.len()), Ok(3));
    }

    #[test]
    fn a_blank_name_is_refused_and_nothing_is_written() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);
        let server = FakeServer::default();

        let refused = AddAssistant {
            draft: draft("  ", &[("tags", Access::Read)]),
            today: day("2026-12-07"),
        }
        .run(&file, &FixedMint([1; 32]), &server);

        assert!(matches!(refused, Err(Error::NameRequired)));
        assert!(server.handed().is_empty());
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }
}
