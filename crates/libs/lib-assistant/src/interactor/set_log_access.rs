use super::users_own;
use crate::Result;
use crate::protocols::AssistantsFile;

/// Turn the Log Access of the user's own Assistant named `name` on or off (ADR-0079): whether it
/// may read this device's log. Device data, so it writes the user's configuration file, never a
/// Ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetLogAccess {
    pub name: String,
    pub log_access: bool,
}

impl SetLogAccess {
    /// Writes Log Access. Refused for a name no Assistant has, or one another file sets; a value the
    /// Assistant already has writes nothing.
    pub fn run(self, file: &dyn AssistantsFile) -> Result<()> {
        let outcome = self.apply(file);
        match &outcome {
            Ok(()) => tracing::info!(
                log_access = self.log_access,
                "Set an Assistant's Log Access"
            ),
            Err(refusal) => tracing::info!(
                log_access = self.log_access,
                %refusal,
                "Refused to set an Assistant's Log Access"
            ),
        }
        outcome
    }

    fn apply(&self, file: &dyn AssistantsFile) -> Result<()> {
        let device = file.read()?;
        let assistant = users_own(&device, &self.name)?;
        if assistant.log_access == self.log_access {
            return Ok(());
        }
        file.set_log_access(&assistant.name, self.log_access)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::fake::InMemoryAssistantsFile;
    use crate::interactor::test_support::{kept, overriding, overriding_file};

    fn set(name: &str, log_access: bool) -> SetLogAccess {
        SetLogAccess {
            name: name.into(),
            log_access,
        }
    }

    #[test]
    fn log_access_is_turned_on_then_off_on_the_assistant_named_alone() {
        let file = InMemoryAssistantsFile::holding(vec![kept("Claude Code"), kept("Desk")]);

        set(" claude code ", true)
            .run(&file)
            .expect("a kept Assistant");
        let on = file.read().expect("reads").assistants;
        assert!(on[0].log_access);
        assert!(!on[1].log_access, "only the Assistant named");

        set("Claude Code", false)
            .run(&file)
            .expect("a kept Assistant");
        assert!(!file.read().expect("reads").assistants[0].log_access);
        assert_eq!(file.writes(), 2);
    }

    #[test]
    fn an_unchanged_value_writes_nothing() {
        let file = InMemoryAssistantsFile::holding(vec![kept("Claude Code")]);

        set("Claude Code", false)
            .run(&file)
            .expect("unchanged is Ok");

        assert_eq!(file.writes(), 0);
    }

    #[test]
    fn an_assistant_not_kept_or_set_by_another_file_is_refused_and_nothing_written() {
        let file = InMemoryAssistantsFile::holding(vec![overriding("Team bot")]);

        assert_eq!(set("Nobody", true).run(&file), Err(Error::NotFound));
        assert_eq!(
            set("team bot", true).run(&file),
            Err(Error::Overridden {
                file: overriding_file()
            })
        );
        assert_eq!(file.writes(), 0);
    }
}
