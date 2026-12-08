//! The checks every [`AssistantsFile`] keeps (ADR-0071, Testing item 2), run over the in-memory file
//! here and over each Client's shim over `lib-config`'s `assistants.conf`, so the fake the
//! Interactors' tests use can be trusted. Each check runs on a file of its own from an
//! [`AssistantsFileFactory`], writes through the port or an Interactor, and expects to read back
//! what was written, and only that. The file's modes are `lib-config`'s own tests: a fake has none.

use lib_core::Date;

use crate::entity::{
    Access, AccessLevels, Approval, Assistant, AssistantDraft, AssistantId, TokenHash,
};
use crate::fake::{FakeServer, FixedMint};
use crate::interactor::{AddAssistant, EditAssistant, RevokeAssistant};
use crate::protocols::AssistantsFile;

/// Builds the file a check runs on, each empty and of its own.
pub trait AssistantsFileFactory {
    type File: AssistantsFile;

    /// A file that takes writes and holds no Assistants yet.
    fn empty(&mut self) -> Self::File;
}

/// Runs every check over files from `factory`.
pub fn run_all(factory: &mut impl AssistantsFileFactory) {
    an_empty_file_reads_no_assistants(&factory.empty());
    every_field_round_trips(&factory.empty());
    add_reads_back(&factory.empty());
    edit_reads_back(&factory.empty());
    revoke_reads_back(&factory.empty());
    the_last_used_update_reads_back(&factory.empty());
}

fn day(text: &str) -> Date {
    text.parse().expect("an ISO date in the contract")
}

/// Two Assistants with every field set, levels of each kind among them.
fn two_assistants() -> Vec<Assistant> {
    vec![
        Assistant {
            id: AssistantId(1),
            name: "Claude Code".into(),
            access: [
                ("accounts", Access::Read),
                ("bills", Access::ReadWrite),
                ("tags", Access::Off),
            ]
            .into_iter()
            .collect(),
            token_sha256: TokenHash::of("plk_first"),
            created: day("2026-11-30"),
            last_used: Some(day("2026-12-06")),
            approve: Approval::Auto,
        },
        Assistant {
            id: AssistantId(12),
            name: "Desktop: the = sign & [brackets]".into(),
            access: AccessLevels::default(),
            token_sha256: TokenHash::of("plk_second"),
            created: day("2026-12-07"),
            last_used: None,
            approve: Approval::Ask,
        },
    ]
}

fn read(file: &impl AssistantsFile) -> Vec<Assistant> {
    file.read().expect("the file reads")
}

pub fn an_empty_file_reads_no_assistants(file: &impl AssistantsFile) {
    assert_eq!(read(file), Vec::new(), "a new file holds no Assistants");
    file.write(&[]).expect("an empty list writes");
    assert_eq!(read(file), Vec::new(), "an emptied file holds none");
}

pub fn every_field_round_trips(file: &impl AssistantsFile) {
    let assistants = two_assistants();
    file.write(&assistants).expect("the Assistants write");
    assert_eq!(read(file), assistants);
}

pub fn add_reads_back(file: &impl AssistantsFile) {
    file.write(&two_assistants()).expect("the Assistants write");
    let added = AddAssistant {
        draft: AssistantDraft {
            name: "Third".into(),
            access: [("payees", Access::Read)].into_iter().collect(),
            approve: Approval::Auto,
        },
        today: day("2026-12-08"),
    }
    .run(file, &FixedMint([3; 32]), &FakeServer::default())
    .expect("a named Assistant is added");

    let kept = read(file);
    assert_eq!(kept.len(), 3);
    assert_eq!(kept.last(), Some(&added.assistant));
    assert_eq!(added.assistant.id, AssistantId(13));
    assert_eq!(added.assistant.token_sha256, added.token.hash());
    assert!(
        kept.iter().all(|assistant| !assistant
            .token_sha256
            .as_str()
            .contains(added.token.expose_secret())),
        "only the hash is kept"
    );
}

pub fn edit_reads_back(file: &impl AssistantsFile) {
    let mut expected = two_assistants();
    file.write(&expected).expect("the Assistants write");
    EditAssistant {
        id: AssistantId(1),
        draft: AssistantDraft {
            name: "Renamed".into(),
            access: [("tags", Access::ReadWrite)].into_iter().collect(),
            approve: Approval::Ask,
        },
    }
    .run(file, &FakeServer::default())
    .expect("a kept Assistant is edited");

    if let Some(first) = expected.first_mut() {
        first.name = "Renamed".into();
        first.access = [("tags", Access::ReadWrite)].into_iter().collect();
        first.approve = Approval::Ask;
    }
    assert_eq!(read(file), expected);
}

pub fn revoke_reads_back(file: &impl AssistantsFile) {
    let mut expected = two_assistants();
    file.write(&expected).expect("the Assistants write");
    RevokeAssistant(AssistantId(12))
        .run(file, &FakeServer::default())
        .expect("a kept Assistant is revoked");

    expected.retain(|assistant| assistant.id != AssistantId(12));
    assert_eq!(read(file), expected);
}

pub fn the_last_used_update_reads_back(file: &impl AssistantsFile) {
    let mut assistants = two_assistants();
    file.write(&assistants).expect("the Assistants write");
    for assistant in &mut assistants {
        assistant.last_used = Some(day("2026-12-09"));
    }
    file.write(&assistants).expect("the uses write");
    assert_eq!(read(file), assistants);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::InMemoryAssistantsFile;

    struct InMemory;

    impl AssistantsFileFactory for InMemory {
        type File = InMemoryAssistantsFile;

        fn empty(&mut self) -> Self::File {
            InMemoryAssistantsFile::default()
        }
    }

    #[test]
    fn the_in_memory_file_keeps_the_contract() {
        run_all(&mut InMemory);
    }
}
