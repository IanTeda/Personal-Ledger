use lib_core::Date;

use crate::Result;
use crate::entity::AssistantId;
use crate::protocols::AssistantsFile;

/// Date each Assistant in `used`, whose requests passed the bearer check, as last used `today`
/// (#1743). Written at most once per Assistant per day: an Assistant already used today, or no
/// longer kept, changes nothing, and with nothing changed the file isn't written. A use is a read
/// record, so it logs at `debug`, never `info`; a failure logs at `warn` and is the caller's to
/// drop, since the request it records has already been answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordUses {
    pub used: Vec<AssistantId>,
    pub today: Date,
}

impl RecordUses {
    /// Returns whether the file was written.
    pub fn run(self, file: &dyn AssistantsFile) -> Result<bool> {
        let outcome = self.apply(file);
        match &outcome {
            Ok(true) => tracing::debug!(used = ?self.used, "Dated the Assistants' last use"),
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(used = ?self.used, %error, "Couldn't date the Assistants' last use");
            }
        }
        outcome
    }

    fn apply(&self, file: &dyn AssistantsFile) -> Result<bool> {
        let mut assistants = file.read()?;
        let mut changed = false;
        for assistant in &mut assistants {
            if self.used.contains(&assistant.id) && assistant.last_used != Some(self.today) {
                assistant.last_used = Some(self.today);
                changed = true;
            }
        }
        if changed {
            file.write(&assistants)?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantsFile;
    use crate::interactor::test_support::{day, kept};
    use crate::{Assistant, Error};

    fn used(ids: &[u32], today: &str) -> RecordUses {
        RecordUses {
            used: ids.iter().copied().map(AssistantId).collect(),
            today: day(today),
        }
    }

    #[test]
    fn a_first_use_of_the_day_dates_the_assistant_and_a_second_writes_nothing() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a"), kept(2, "b")]);

        assert_eq!(used(&[2], "2026-12-07").run(&file), Ok(true));
        let dated = Assistant {
            last_used: Some(day("2026-12-07")),
            ..kept(2, "b")
        };
        assert_eq!(file.read(), Ok(vec![kept(1, "a"), dated.clone()]));

        assert_eq!(file.writes(), 1);
        assert_eq!(used(&[2], "2026-12-07").run(&file), Ok(false));
        assert_eq!(file.writes(), 1, "a second use the same day writes nothing");

        assert_eq!(used(&[2], "2026-12-08").run(&file), Ok(true));
        assert_eq!(file.writes(), 2, "the next day's first use writes again");
    }

    #[test]
    fn an_assistant_no_longer_kept_changes_nothing() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);

        assert_eq!(used(&[9], "2026-12-07").run(&file), Ok(false));
        assert_eq!(file.writes(), 0);
    }

    #[test]
    fn a_failed_write_is_returned_and_leaves_the_file_as_it_was() {
        let file = InMemoryAssistantsFile::holding(vec![kept(1, "a")]);
        file.refuse(Some(Error::WriteFailed));

        assert_eq!(used(&[1], "2026-12-07").run(&file), Err(Error::WriteFailed));
        file.refuse(None);
        assert_eq!(file.read(), Ok(vec![kept(1, "a")]));
    }
}
