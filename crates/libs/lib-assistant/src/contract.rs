//! The checks every [`AssistantsFile`] keeps (ADR-0071, Testing item 2, ADR-0076), run over the
//! in-memory file here and over `lib-mcp`'s adapter over `lib-config`'s files, so the fake the
//! Interactors' tests use can be trusted. Each check runs on a file of its own from an
//! [`AssistantsFileFactory`], writes through the port or an Interactor, and expects to read back
//! what was written, and only that. The file's modes are `lib-config`'s own tests: a fake has none.
//!
//! The checks every [`AssistantPermissions`] keeps (ADR-0076) follow, run over the in-memory
//! Permissions here and over `lib-database`'s store, each on Permissions of its own from a
//! [`PermissionsFactory`], reloaded as a restart would before each read.

use lib_core::Date;

use crate::Error;
use crate::entity::{
    Access, Approval, Assistant, AssistantPermission, AssistantSource, DeviceAssistants, TokenHash,
};
use crate::fake::{FakeServer, FixedMint};
use crate::interactor::{
    AddAssistant, RemovePermission, RevokeAssistant, RotateToken, SetApprove, SetLevel,
    SetLogAccess,
};
use crate::protocols::{AssistantDomain, AssistantPermissions, AssistantsFile};

/// Builds the files a check runs on, each of its own.
pub trait AssistantsFileFactory {
    type File: AssistantsFile;

    /// Files that take writes to the user's own and hold no Assistants yet.
    fn empty(&mut self) -> Self::File;

    /// Files whose only Assistant, `name`, is set by a file above the user's: an Override. Returns
    /// the files and the overriding file's path.
    fn overriding(&mut self, name: &str) -> (Self::File, std::path::PathBuf);
}

/// Runs every check over files from `factory`.
pub fn run_all(factory: &mut impl AssistantsFileFactory) {
    an_empty_file_reads_no_assistants(&factory.empty());
    add_reads_back(&factory.empty());
    add_refuses_a_name_in_use(&factory.empty());
    rotate_reads_back(&factory.empty());
    revoke_reads_back(&factory.empty());
    log_access_reads_back(&factory.empty());
    a_name_not_in_the_users_file_is_not_found(&factory.empty());
    an_override_is_refused_rotate_and_revoke(factory);
}

fn day(text: &str) -> Date {
    text.parse().expect("an ISO date in the contract")
}

fn read(file: &impl AssistantsFile) -> DeviceAssistants {
    file.read().expect("the file reads")
}

fn mine(name: &str, token: &str, created: &str) -> Assistant {
    Assistant {
        name: name.into(),
        token_sha256: TokenHash::of(token),
        created: day(created),
        source: AssistantSource::User,
        log_access: false,
    }
}

/// Two Assistants added through the port, a name with the characters an INI line could misread
/// among them.
fn add_two(file: &impl AssistantsFile) -> Vec<Assistant> {
    let two = vec![
        mine("Claude Code", "plk_first", "2026-11-30"),
        mine(
            "Desktop: the = sign & [brackets] # ;",
            "plk_second",
            "2026-12-07",
        ),
    ];
    for assistant in &two {
        file.add(&assistant.name, &assistant.token_sha256, assistant.created)
            .expect("a new name adds");
    }
    two
}

pub fn an_empty_file_reads_no_assistants(file: &impl AssistantsFile) {
    assert_eq!(
        read(file),
        DeviceAssistants::default(),
        "a new file holds no Assistants"
    );
}

pub fn add_reads_back(file: &impl AssistantsFile) {
    let two = add_two(file);
    assert_eq!(read(file).assistants, two);

    let added = AddAssistant {
        name: " Third ".into(),
        today: day("2026-12-08"),
    }
    .run(file, &FixedMint([3; 32]), &FakeServer::default())
    .expect("a new name is added");

    let kept = read(file).assistants;
    assert_eq!(kept.len(), 3);
    assert_eq!(kept.last(), Some(&added.assistant));
    assert_eq!(added.assistant.name, "Third");
    assert_eq!(added.assistant.token_sha256, added.token.hash());
    assert!(
        kept.iter().all(|assistant| !assistant
            .token_sha256
            .as_str()
            .contains(added.token.expose_secret())),
        "only the hash is kept"
    );
}

pub fn add_refuses_a_name_in_use(file: &impl AssistantsFile) {
    let two = add_two(file);
    assert_eq!(
        file.add(
            " claude code ",
            &TokenHash::of("plk_other"),
            day("2026-12-09")
        ),
        Err(Error::NameInUse)
    );
    assert_eq!(
        AddAssistant {
            name: "CLAUDE   CODE".into(),
            today: day("2026-12-09"),
        }
        .run(file, &FixedMint([4; 32]), &FakeServer::default())
        .map(|added| added.assistant),
        Err(Error::NameInUse)
    );
    assert_eq!(read(file).assistants, two, "nothing was written");
}

pub fn rotate_reads_back(file: &impl AssistantsFile) {
    let mut expected = add_two(file);
    let rotated = RotateToken("claude code".into())
        .run(file, &FixedMint([5; 32]), &FakeServer::default())
        .expect("a kept Assistant is rotated");

    if let Some(first) = expected.first_mut() {
        first.token_sha256 = rotated.token.hash();
    }
    assert_eq!(read(file).assistants, expected);
}

pub fn revoke_reads_back(file: &impl AssistantsFile) {
    let mut expected = add_two(file);
    RevokeAssistant("CLAUDE CODE".into())
        .run(file, &FakeServer::default())
        .expect("a kept Assistant is revoked");

    expected.remove(0);
    assert_eq!(read(file).assistants, expected);
}

pub fn log_access_reads_back(file: &impl AssistantsFile) {
    let mut expected = add_two(file);
    assert!(
        expected.iter().all(|assistant| !assistant.log_access),
        "a new Assistant has no Log Access"
    );
    SetLogAccess {
        name: "claude code".into(),
        log_access: true,
    }
    .run(file, &FakeServer::default())
    .expect("a kept Assistant's Log Access is set");

    if let Some(first) = expected.first_mut() {
        first.log_access = true;
    }
    assert_eq!(read(file).assistants, expected);

    file.set_log_access("Claude Code", false)
        .expect("a kept Assistant's Log Access is set");
    if let Some(first) = expected.first_mut() {
        first.log_access = false;
    }
    assert_eq!(read(file).assistants, expected);
}

pub fn a_name_not_in_the_users_file_is_not_found(file: &impl AssistantsFile) {
    add_two(file);
    assert_eq!(
        file.replace_token("Nobody", &TokenHash::of("x")),
        Err(Error::NotFound)
    );
    assert_eq!(file.remove("Nobody"), Err(Error::NotFound));
    assert_eq!(file.set_log_access("Nobody", true), Err(Error::NotFound));
}

pub fn an_override_is_refused_rotate_and_revoke(factory: &mut impl AssistantsFileFactory) {
    let (file, overriding) = factory.overriding("Team bot");
    let before = read(&file);
    assert_eq!(
        before
            .assistants
            .iter()
            .map(|kept| (kept.name.as_str(), kept.source.clone()))
            .collect::<Vec<_>>(),
        [("Team bot", AssistantSource::Override(overriding.clone()))]
    );

    let refused = Error::Overridden { file: overriding };
    assert_eq!(
        RotateToken("team bot".into())
            .run(&file, &FixedMint([6; 32]), &FakeServer::default())
            .map(|rotated| rotated.assistant),
        Err(refused.clone())
    );
    assert_eq!(
        RevokeAssistant("Team Bot".into()).run(&file, &FakeServer::default()),
        Err(refused.clone())
    );
    assert_eq!(
        SetLogAccess {
            name: "team bot".into(),
            log_access: true
        }
        .run(&file, &FakeServer::default()),
        Err(refused)
    );
    assert_eq!(
        file.add("TEAM BOT", &TokenHash::of("plk_mine"), day("2026-12-09")),
        Err(Error::NameInUse),
        "an Override's name is in use too"
    );
    assert_eq!(
        file.remove("Team bot"),
        Err(Error::NotFound),
        "the user's file doesn't hold it"
    );
    assert_eq!(read(&file), before);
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

fn domains() -> Vec<AssistantDomain> {
    ["tags", "bills", "payees", "accounts"]
        .into_iter()
        .map(|key| AssistantDomain {
            key: key.into(),
            writes: key == "bills",
        })
        .collect()
}

fn set_level(permissions: &mut impl AssistantPermissions, name: &str, domain: &str, level: Access) {
    SetLevel {
        name: name.into(),
        domain: domain.into(),
        level,
    }
    .run(permissions, &domains())
    .expect("the contract sets a level the rules allow");
}

fn set_approve(permissions: &mut impl AssistantPermissions, name: &str, approve: Approval) {
    SetApprove {
        name: name.into(),
        approve,
    }
    .run(permissions)
    .expect("the contract sets Approve changes on a Permission that writes");
}

fn remove(permissions: &mut impl AssistantPermissions, name: &str) {
    RemovePermission { name: name.into() }.run(permissions);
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

    set_level(&mut permissions, "Claude Code", "tags", Access::Read);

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
    set_level(&mut permissions, "Claude Code", "tags", Access::Read);
    set_level(&mut permissions, "Claude Code", "bills", Access::ReadWrite);
    set_level(&mut permissions, "Claude Code", "payees", Access::Read);
    set_level(&mut permissions, "Claude Code", "payees", Access::Off);
    set_level(&mut permissions, "Desktop", "accounts", Access::Read);
    set_level(&mut permissions, "Desktop", "accounts", Access::Off);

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
    set_level(&mut permissions, "Claude Code", "bills", Access::ReadWrite);
    set_approve(&mut permissions, "Claude Code", Approval::Auto);
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Claude Code",
            &[("bills", Access::ReadWrite)],
            Approval::Auto,
            None
        )]
    );

    set_level(&mut permissions, "Claude Code", "tags", Access::Read);
    set_approve(&mut permissions, "Claude Code", Approval::Ask);
    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [permission(
            "Claude Code",
            &[("bills", Access::ReadWrite), ("tags", Access::Read)],
            Approval::Ask,
            None
        )]
    );
}

pub fn remove_takes_the_levels_with_it(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    set_level(&mut permissions, "Claude Code", "tags", Access::Read);
    set_level(&mut permissions, "Claude Code", "bills", Access::ReadWrite);
    set_approve(&mut permissions, "Claude Code", Approval::Auto);
    set_level(&mut permissions, "Desktop", "tags", Access::Read);
    let mut permissions = factory.reload(permissions);

    remove(&mut permissions, "Claude Code");
    remove(&mut permissions, "Never added");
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

    set_level(&mut permissions, "Claude Code", "accounts", Access::Read);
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
    set_level(&mut permissions, "Claude Code", "tags", Access::Read);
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
    set_level(&mut permissions, "Claude Code", "bills", Access::Read);
    let (_, list) = listed(factory, permissions);
    assert_eq!(
        list.first().and_then(|permission| permission.last_used),
        Some(day("2026-12-09")),
        "a later set keeps Last used"
    );
}

pub fn names_match_trimmed_and_case_folded(factory: &mut impl PermissionsFactory) {
    let mut permissions = factory.empty();
    set_level(&mut permissions, "Claude Code", "tags", Access::Read);
    set_level(
        &mut permissions,
        " claude code ",
        "bills",
        Access::ReadWrite,
    );
    set_approve(&mut permissions, "CLAUDE CODE", Approval::Auto);
    set_level(&mut permissions, "Ölbot", "tags", Access::Read);
    set_level(&mut permissions, "ölbot", "payees", Access::Read);
    permissions.record_use(" ÖLBOT", day("2026-12-09"));
    let (mut permissions, list) = listed(factory, permissions);
    assert_eq!(
        list,
        [
            permission(
                "Claude Code",
                &[("bills", Access::ReadWrite), ("tags", Access::Read)],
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

    remove(&mut permissions, " claude code");
    remove(&mut permissions, "ölbot");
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

        fn overriding(&mut self, name: &str) -> (Self::File, std::path::PathBuf) {
            let path = std::path::PathBuf::from("/etc/personal-ledger/personal-ledger.conf");
            let file = InMemoryAssistantsFile::holding(vec![Assistant {
                source: AssistantSource::Override(path.clone()),
                ..mine(name, "plk_team", "2026-12-01")
            }]);
            (file, path)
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
