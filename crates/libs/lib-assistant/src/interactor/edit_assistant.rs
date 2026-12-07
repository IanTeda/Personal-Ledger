use crate::entity::{AssistantDraft, AssistantId};
use crate::protocols::AssistantsFile;
use crate::{Assistant, Error, Result};

/// Change an Assistant's name, its level per domain and its Approve changes, keeping its token
/// (ADR-0070, ADR-0073).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditAssistant {
    pub id: AssistantId,
    pub draft: AssistantDraft,
}

impl EditAssistant {
    /// Returns the Assistant as written. Refuses a blank name, an Assistant no longer kept, or a
    /// file that won't read or write.
    pub fn run(self, file: &dyn AssistantsFile) -> Result<Assistant> {
        let id = self.id;
        let outcome = self.apply(file);
        match &outcome {
            Ok(_) => tracing::info!(assistant_id = %id, "Edited an Assistant"),
            Err(refusal) => {
                tracing::info!(assistant_id = %id, %refusal, "Refused to edit an Assistant");
            }
        }
        outcome
    }

    fn apply(self, file: &dyn AssistantsFile) -> Result<Assistant> {
        let name = self.draft.name()?;
        let mut assistants = file.read()?;
        let assistant = assistants
            .iter_mut()
            .find(|kept| kept.id == self.id)
            .ok_or(Error::NotFound(self.id))?;
        assistant.name = name;
        assistant.access = self.draft.access;
        assistant.approve = self.draft.approve;
        let edited = assistant.clone();
        file.write(&assistants)?;
        Ok(edited)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Access, Approval};
    use crate::fake::InMemoryAssistantsFile;
    use crate::interactor::test_support::{draft, kept};

    #[test]
    fn editing_changes_the_name_levels_and_approve_changes_and_keeps_the_rest() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);

        let edited = EditAssistant {
            id: AssistantId(2),
            draft: AssistantDraft {
                approve: Approval::Auto,
                ..draft(" Desk ", &[("bills", Access::ReadWrite)])
            },
        }
        .run(&file)
        .expect("a kept Assistant");

        let expected = Assistant {
            name: "Desk".into(),
            access: [("bills", Access::ReadWrite)].into_iter().collect(),
            approve: Approval::Auto,
            ..kept(2, "b")
        };
        assert_eq!(edited, expected);
        assert_eq!(file.read(), Ok(vec![kept(1, "a"), expected]));
    }

    #[test]
    fn an_assistant_no_longer_kept_or_a_blank_name_is_refused_and_nothing_written() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);

        assert_eq!(
            EditAssistant {
                id: AssistantId(7),
                draft: draft("x", &[]),
            }
            .run(&file),
            Err(Error::NotFound(AssistantId(7)))
        );
        assert_eq!(
            EditAssistant {
                id: AssistantId(1),
                draft: draft("", &[]),
            }
            .run(&file),
            Err(Error::NameRequired)
        );
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }
}
