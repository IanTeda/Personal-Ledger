//! The checks every [`AssistantsFile`] keeps (ADR-0071, Testing item 2), run over the in-memory file
//! here and over each Client's shim over `lib-config`'s `assistants.conf`, so the fake the
//! Interactors' tests use can be trusted. Each check runs on a file of its own from an
//! [`AssistantsFileFactory`], writes through the port or an Interactor, and expects to read back
//! what was written, and only that. The file's modes are `lib-config`'s own tests: a fake has none.
//!
//! The checks every [`AssistantPermissions`] keeps (ADR-0076) follow, run over the in-memory
//! Permissions here and over `lib-database`'s store, each on Permissions of its own from a
//! [`PermissionsFactory`], reloaded as a restart would before each read.

use lib_core::Date;

use crate::entity::{
    Access, AccessLevels, Approval, Assistant, AssistantDraft, AssistantId, AssistantPermission,
    TokenHash,
};
use crate::fake::{FakeServer, FixedMint};
use crate::interactor::{AddAssistant, EditAssistant, RevokeAssistant};
use crate::protocols::{AssistantPermissions, AssistantsFile};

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

/// Builds the Permissions a check runs on, each empty and of its own.
pub trait PermissionsFactory {
    type Permissions: AssistantPermissions;

    /// A Ledger's Permissions holding none yet.
    fn empty(&mut self) -> Self::Permissions;

    /// Ends the writes made on `permissions` and loads them afresh from wherever they are kept, as
    /// a restart would.
    fn reload(&mut self, permissions: Self::Permissions) -> Self::Permissions;
}

/// Runs every Permissions check over Permissions from `factory`.
pub fn run_permissions(factory: &mut impl PermissionsFactory) {
    a_first_set_creates_the_permission(factory);
    each_domains_level_is_kept_and_off_is_absent(factory);
    approve_changes_is_kept(factory);
    remove_takes_the_levels_with_it(factory);
    a_use_sets_last_used_and_never_grants(factory);
    names_match_trimmed_and_case_folded(factory);
}

fn listed<F: PermissionsFactory>(
    factory: &mut F,
    permissions: F::Permissions,
) -> (F::Permissions, Vec<AssistantPermission>) {
    let permissions = factory.reload(permissions);
    let list = permissions.list();
    (permissions, list)
}

fn permission(
    name: &str,
    levels: &[(&str, Access)],
    approve: Approval,
    last_used: Option<Date>,
) -> AssistantPermission {
    AssistantPermission {
        name: name.into(),
        levels: levels.iter().copied().collect(),
        approve,
        last_used,
    }
}

pub fn a_first_set_creates_the_permission(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    assert_eq!(permissions.list(), Vec::new(), "a new Ledger has none");

    permissions.set_level("Claude Code", "tags", Access::Read);

    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Claude Code",
            &[("tags", Access::Read)],
            Approval::Ask,
            None
        )]
    );
}

pub fn each_domains_level_is_kept_and_off_is_absent(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    permissions.set_level("Claude Code", "tags", Access::Read);
    permissions.set_level("Claude Code", "bills", Access::ReadWrite);
    permissions.set_level("Claude Code", "payees", Access::Read);
    permissions.set_level("Claude Code", "payees", Access::Off);
    permissions.set_level("Desktop", "accounts", Access::Off);

    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [
            permission(
                "Claude Code",
                &[("bills", Access::ReadWrite), ("tags", Access::Read)],
                Approval::Ask,
                None
            ),
            permission("Desktop", &[], Approval::Ask, None),
        ]
    );
    assert_eq!(list[0].levels.get("payees"), Access::Off);
}

pub fn approve_changes_is_kept(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    permissions.set_approve("Claude Code", Approval::Auto);
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission("Claude Code", &[], Approval::Auto, None)],
        "a first set of Approve changes creates the Permission"
    );

    permissions.set_level("Claude Code", "tags", Access::Read);
    permissions.set_approve("Claude Code", Approval::Ask);
    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Claude Code",
            &[("tags", Access::Read)],
            Approval::Ask,
            None
        )]
    );
}

pub fn remove_takes_the_levels_with_it(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    permissions.set_level("Claude Code", "tags", Access::Read);
    permissions.set_level("Claude Code", "bills", Access::ReadWrite);
    permissions.set_approve("Claude Code", Approval::Auto);
    permissions.set_level("Desktop", "tags", Access::Read);
    let mut permissions = factory.reload(permissions);

    permissions.remove("Claude Code");
    permissions.remove("Never added");
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Desktop",
            &[("tags", Access::Read)],
            Approval::Ask,
            None
        )]
    );

    permissions.set_level("Claude Code", "accounts", Access::Read);
    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list.first(),
        Some(&permission(
            "Claude Code",
            &[("accounts", Access::Read)],
            Approval::Ask,
            None
        )),
        "a name set again starts from nothing"
    );
}

pub fn a_use_sets_last_used_and_never_grants(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    permissions.set_level("Claude Code", "tags", Access::Read);
    permissions.record_use("Claude Code", day("2026-12-08"));
    permissions.record_use("Unknown", day("2026-12-08"));
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Claude Code",
            &[("tags", Access::Read)],
            Approval::Ask,
            Some(day("2026-12-08"))
        )]
    );

    permissions.record_use("Claude Code", day("2026-12-09"));
    permissions.set_level("Claude Code", "bills", Access::Read);
    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list.first().and_then(|permission| permission.last_used),
        Some(day("2026-12-09")),
        "a later set keeps Last used"
    );
}

pub fn names_match_trimmed_and_case_folded(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    permissions.set_level("Claude Code", "tags", Access::Read);
    permissions.set_level(" claude code ", "bills", Access::Read);
    permissions.set_approve("CLAUDE CODE", Approval::Auto);
    permissions.set_level("Ölbot", "tags", Access::Read);
    permissions.set_level("ölbot", "payees", Access::Read);
    permissions.record_use(" ÖLBOT", day("2026-12-09"));
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [
            permission(
                "Claude Code",
                &[("bills", Access::Read), ("tags", Access::Read)],
                Approval::Auto,
                None
            ),
            permission(
                "Ölbot",
                &[("payees", Access::Read), ("tags", Access::Read)],
                Approval::Ask,
                Some(day("2026-12-09"))
            ),
        ],
        "one Permission per name, shown as first set"
    );

    permissions.remove(" claude code");
    permissions.remove("ölbot");
    let (_, list) = listed(factory, permissions);
    assert_eq!(list, Vec::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{InMemoryAssistantPermissions, InMemoryAssistantsFile};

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

    struct InMemoryPermissions;

    impl PermissionsFactory for InMemoryPermissions {
        type Permissions = InMemoryAssistantPermissions;

        fn empty(&mut self) -> Self::Permissions {
            InMemoryAssistantPermissions::default()
        }

        fn reload(&mut self, permissions: Self::Permissions) -> Self::Permissions {
            permissions
        }
    }

    #[test]
    fn the_in_memory_permissions_keep_the_contract() {
        run_permissions(&mut InMemoryPermissions);
    }
}
