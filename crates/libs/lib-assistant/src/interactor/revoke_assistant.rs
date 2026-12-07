use crate::entity::AssistantId;
use crate::protocols::AssistantsFile;
use crate::{Error, Result};

/// Revoke an Assistant: its entry, token hash included, is removed, so its token no longer passes
/// the bearer check (ADR-0067).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevokeAssistant(pub AssistantId);

impl RevokeAssistant {
    /// Refuses an Assistant no longer kept, or a file that won't read or write.
    pub fn run(self, file: &dyn AssistantsFile) -> Result<()> {
        let outcome = self.apply(file);
        match &outcome {
            Ok(()) => tracing::info!(assistant_id = %self.0, "Revoked an Assistant"),
            Err(refusal) => {
                tracing::info!(assistant_id = %self.0, %refusal, "Refused to revoke an Assistant");
            }
        }
        outcome
    }

    fn apply(self, file: &dyn AssistantsFile) -> Result<()> {
        let mut assistants = file.read()?;
        let before = assistants.len();
        assistants.retain(|kept| kept.id != self.0);
        if assistants.len() == before {
            return Err(Error::NotFound(self.0));
        }
        file.write(&assistants)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantsFile;
    use crate::interactor::test_support::kept;

    #[test]
    fn revoking_removes_only_that_entry() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);

        assert_eq!(RevokeAssistant(AssistantId(1)).run(&file), Ok(()));
        assert_eq!(file.read(), Ok(vec![kept(2, "b")]));
    }

    #[test]
    fn an_assistant_no_longer_kept_is_refused() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);

        assert_eq!(
            RevokeAssistant(AssistantId(3)).run(&file),
            Err(Error::NotFound(AssistantId(3)))
        );
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }
}
