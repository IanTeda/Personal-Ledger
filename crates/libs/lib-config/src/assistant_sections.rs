//! The device's AI Assistants (ADR-0076): each one an `[AI-Assistant-<slug>]` section of a
//! configuration file, read here rather than by the `config` crate, which never sees these sections
//! (`LedgerConfig::normalise_ini` drops them), so environment variables can't define one.
//!
//! ```ini
//! [AI-Assistant-claude-code]
//! name = "Claude Code"
//! token_sha256 = <64 hex digits>
//! created = 2026-12-07
//! ```
//!
//! The header is only a label [`crate::ConfigWriter`] makes from the name; the `name` key is the
//! Assistant's identity, matched trimmed and case-folded. A section is read strictly: a key it
//! doesn't know, a key given twice, a stray line or a missing key refuses the file's Assistants,
//! naming the line, as a hand edit that would otherwise pass silently.
//!
//! Every configuration **file** layer is read, lowest first, and a higher layer naming the same
//! Assistant replaces its whole section, so no layer can swap only a token hash. Each Assistant
//! keeps its source: the user's file, or the file that set it, which Settings names as an Override.
//!
//! **The ownership check** (Unix): a file, and its folder, is trusted when it belongs to the
//! effective user, or to one of the user's groups and that group may read and write it, and other
//! users have no access at all (`mode & 0o007 == 0`). Neither may be a symlink; the file is opened
//! `O_NOFOLLOW` and checked through the handle it is then read from, as OpenSSH checks a private
//! key. It runs on the user's file on every read, whether or not it holds an Assistant, and on every
//! other file that holds one. A file that fails gives no Assistants and is reported with its path
//! and the `chmod` that fixes it; it is never repaired. There is no check on other systems.

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use lib_core::Date;
use lib_core::assistant_name::name_key;

use crate::writer::header_name;

/// The normalised prefix of an Assistant section's header: `[AI-Assistant-…]` lower-cased with
/// `-` made `_`, as `LedgerConfig::normalise_ini` reads every header. `[AI-Assistants]`, the
/// server's own section, doesn't carry it.
pub(crate) const SECTION_PREFIX: &str = "ai_assistant_";

/// The header an Assistant section is written under, before its slug.
pub(crate) const HEADER_PREFIX: &str = "AI-Assistant-";

/// Whether a line is the header of an Assistant section.
pub(crate) fn is_assistant_header(line: &str) -> bool {
    header_name(line).is_some_and(|name| name.starts_with(SECTION_PREFIX))
}

/// Whether `hex` is a token's SHA-256: 64 hex digits.
pub(crate) fn token_hash(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// One Assistant as the layers give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfAssistant {
    /// As the file holds it, trimmed.
    pub name: String,
    /// The token's SHA-256, 64 lowercase hex digits.
    pub token_sha256: String,
    pub created: Date,
    /// `None` from the user's own file; else the file that sets it, above or below the user's.
    pub source: Option<PathBuf>,
}

/// Why a file's Assistants weren't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfRefusalKind {
    /// The file (`chmod 600`), its folder (`chmod 700`) or both are open to someone other than the
    /// user, or are symlinks.
    NotRestricted { file: bool, folder: bool },
    /// The line, counted from 1, of an Assistant section it can't read.
    Garbled { line: usize },
    /// The file couldn't be read at all.
    Unreadable,
}

/// A file whose Assistants weren't read, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfRefusal {
    pub path: PathBuf,
    pub kind: ConfRefusalKind,
}

/// Every Assistant the layers give, merged by name, and every file refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfAssistants {
    /// In the order each name first appears, lowest layer first.
    pub assistants: Vec<ConfAssistant>,
    pub refused: Vec<ConfRefusal>,
}

/// The configuration files an Assistant may come from, lowest first, and which is the user's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AssistantLayers {
    files: Vec<(PathBuf, bool)>,
}

impl AssistantLayers {
    /// The layers, lowest first, each with whether it is the user's file.
    pub(crate) fn files(&self) -> &[(PathBuf, bool)] {
        &self.files
    }

    /// The layers in precedence order, lowest first, each with whether it is the user's file.
    pub(crate) fn new(files: Vec<(PathBuf, bool)>) -> Self {
        let mut kept: Vec<(PathBuf, bool)> = Vec::with_capacity(files.len());
        for (path, user) in files {
            // A file named twice, as `--config` naming the user's own, is one layer.
            match kept.iter_mut().find(|(seen, _)| *seen == path) {
                Some((_, seen_user)) => *seen_user |= user,
                None => kept.push((path, user)),
            }
        }
        Self { files: kept }
    }

    /// Reads every layer afresh, running the ownership check as the module docs say.
    pub(crate) fn read(&self) -> ConfAssistants {
        let mut read = ConfAssistants::default();
        for (path, user) in &self.files {
            let sections = match read_layer(path, *user) {
                Ok(sections) => sections,
                Err(error) => {
                    let kind = match error {
                        crate::Error::AssistantFileRefused(kind) => kind,
                        _ => ConfRefusalKind::Unreadable,
                    };
                    tracing::warn!(path = %path.display(), refusal = ?kind, "Read no Assistants from a configuration file");
                    read.refused.push(ConfRefusal {
                        path: path.clone(),
                        kind,
                    });
                    continue;
                }
            };
            let source = (!*user).then(|| path.clone());
            for section in sections {
                let assistant = ConfAssistant {
                    name: section.name,
                    token_sha256: section.token_sha256,
                    created: section.created,
                    source: source.clone(),
                };
                let key = name_key(&assistant.name);
                match read
                    .assistants
                    .iter_mut()
                    .find(|kept| name_key(&kept.name) == key)
                {
                    Some(kept) => *kept = assistant,
                    None => read.assistants.push(assistant),
                }
            }
        }
        read
    }
}

/// One Assistant section as a file holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) name: String,
    pub(crate) token_sha256: String,
    pub(crate) created: Date,
}

/// A layer's Assistant sections, or why it gives none. A file that doesn't exist gives none; the
/// user's file is checked whatever it holds, any other only when it holds an Assistant section.
fn read_layer(path: &Path, user: bool) -> crate::Result<Vec<Section>> {
    match read_checked_if(path, user, is_assistant_header)? {
        Some(text) => parse(&text),
        None => Ok(Vec::new()),
    }
}

/// A layer's text through the ownership check: the user's file is checked whatever it holds, any
/// other only when a line satisfies `is_header`, and `None` when there is no file or no such
/// section to read.
pub(crate) fn read_checked_if(
    path: &Path,
    user: bool,
    is_header: fn(&str) -> bool,
) -> crate::Result<Option<String>> {
    if !user {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            // The `config` crate reads every layer too, and refuses the start over a file it
            // can't: here it only costs the sections.
            Err(_) => return Err(ConfRefusalKind::Unreadable.into()),
        };
        if !text.lines().any(is_header) {
            return Ok(None);
        }
    }
    read_checked(path)
}

/// The file's text, read through a handle the ownership check passed, or `None` when there is no
/// file.
fn read_checked(path: &Path) -> crate::Result<Option<String>> {
    let opened = open_checked(path)?;
    let folder = path.parent().map_or(Ok(true), folder_trusted)?;
    let Some((mut file, file_trusted)) = opened else {
        return Ok(None);
    };
    if !file_trusted || !folder {
        return Err(ConfRefusalKind::NotRestricted {
            file: !file_trusted,
            folder: !folder,
        }
        .into());
    }
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|_| ConfRefusalKind::Unreadable)?;
    Ok(Some(text))
}

/// Whether a file or folder with these owner, group and mode bits is trusted by a user whose
/// effective uid is `euid` and who is in `groups`: owned by the user, or by one of the user's
/// groups with group read and write, and closed to everyone else.
pub(crate) fn trusted(uid: u32, gid: u32, mode: u32, euid: u32, groups: &[u32]) -> bool {
    let others_closed = mode & 0o007 == 0;
    let group_rw = groups.contains(&gid) && mode & 0o060 == 0o060;
    others_closed && (uid == euid || group_rw)
}

#[cfg(unix)]
fn trusted_metadata(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let mut groups: Vec<u32> = rustix::process::getgroups()
        .map(|groups| {
            groups
                .into_iter()
                .map(rustix::process::Gid::as_raw)
                .collect()
        })
        .unwrap_or_default();
    groups.push(rustix::process::getegid().as_raw());
    trusted(
        metadata.uid(),
        metadata.gid(),
        metadata.mode(),
        rustix::process::geteuid().as_raw(),
        &groups,
    )
}

/// Whether the folder is a directory, not a symlink, that the ownership check passes; a folder
/// that doesn't exist holds no file to distrust.
#[cfg(unix)]
fn folder_trusted(folder: &Path) -> crate::Result<bool> {
    match std::fs::symlink_metadata(folder) {
        Ok(metadata) => Ok(metadata.is_dir() && trusted_metadata(&metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(_) => Err(ConfRefusalKind::Unreadable.into()),
    }
}

#[cfg(not(unix))]
fn folder_trusted(_folder: &Path) -> crate::Result<bool> {
    Ok(true)
}

/// The file opened for reading without following a symlink, with whether the check passes through
/// the handle, or `None` when there is no file. A symlink fails the check.
#[cfg(unix)]
fn open_checked(path: &Path) -> crate::Result<Option<(File, bool)>> {
    use rustix::fs::{Mode, OFlags};
    let opened = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    );
    let file = match opened {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => {
            return Err(ConfRefusalKind::NotRestricted {
                file: true,
                folder: !path.parent().map_or(Ok(true), folder_trusted)?,
            }
            .into());
        }
        Err(_) => return Err(ConfRefusalKind::Unreadable.into()),
    };
    let metadata = file.metadata().map_err(|_| ConfRefusalKind::Unreadable)?;
    let passes = metadata.is_file() && trusted_metadata(&metadata);
    Ok(Some((file, passes)))
}

#[cfg(not(unix))]
fn open_checked(path: &Path) -> crate::Result<Option<(File, bool)>> {
    match File::open(path) {
        Ok(file) => Ok(Some((file, true))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(ConfRefusalKind::Unreadable.into()),
    }
}

/// A value as written, one pair of surrounding double quotes taken off.
pub(crate) fn unquoted(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(value)
}

/// One section's keys as read so far.
#[derive(Default)]
struct Entry {
    name: Option<String>,
    token_sha256: Option<String>,
    created: Option<Date>,
}

impl Entry {
    fn finish(self) -> Option<Section> {
        Some(Section {
            name: self.name?,
            token_sha256: self.token_sha256?,
            created: self.created?,
        })
    }

    /// Takes `key = value`, or `None` for a key it doesn't know, a value it can't read, or a key
    /// already given.
    fn take(&mut self, key: &str, value: &str) -> Option<()> {
        fn once<T>(slot: &mut Option<T>, value: Option<T>) -> Option<()> {
            if slot.is_some() {
                return None;
            }
            *slot = Some(value?);
            Some(())
        }
        let value = unquoted(value);
        match key {
            "name" => once(
                &mut self.name,
                (!value.trim().is_empty()).then(|| value.trim().to_owned()),
            ),
            "token_sha256" => once(
                &mut self.token_sha256,
                token_hash(value).then(|| value.to_ascii_lowercase()),
            ),
            "created" => once(&mut self.created, value.parse().ok()),
            _ => None,
        }
    }
}

/// The Assistant sections of a whole file's `text`, every other section passed over, or the line
/// of the first it can't read.
pub(crate) fn parse(text: &str) -> crate::Result<Vec<Section>> {
    let garbled = |line: usize| ConfRefusalKind::Garbled { line };
    let mut sections: Vec<Section> = Vec::new();
    // The section open, with the line its header is on, while it is an Assistant's.
    let mut entry: Option<(Entry, usize)> = None;
    let mut close = |entry: Option<(Entry, usize)>| -> crate::Result<()> {
        let Some((entry, opened)) = entry else {
            return Ok(());
        };
        let section = entry.finish().ok_or(garbled(opened))?;
        let key = name_key(&section.name);
        if sections.iter().any(|kept| name_key(&kept.name) == key) {
            return Err(garbled(opened).into());
        }
        sections.push(section);
        Ok(())
    };
    for (at, line) in text.lines().enumerate() {
        let number = at + 1;
        if let Some(header) = header_name(line) {
            close(entry.take())?;
            if header.starts_with(SECTION_PREFIX) {
                entry = Some((Entry::default(), number));
            }
            continue;
        }
        let Some((current, _)) = entry.as_mut() else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        let (key, value) = trimmed.split_once('=').ok_or(garbled(number))?;
        current.take(key.trim(), value).ok_or(garbled(number))?;
    }
    close(entry)?;
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `parse`'s refusal as the kind it carries, for comparing.
    fn parse(text: &str) -> Result<Vec<Section>, ConfRefusalKind> {
        super::parse(text).map_err(|error| match error {
            crate::Error::AssistantFileRefused(kind) => kind,
            other => panic!("parse refuses only as a kind: {other}"),
        })
    }

    fn hash(digit: char) -> String {
        digit.to_string().repeat(64)
    }

    fn day(text: &str) -> Date {
        text.parse().expect("an ISO date in a test")
    }

    fn section(header: &str, name: &str, digit: char) -> String {
        format!(
            "[{header}]\nname = \"{name}\"\ntoken_sha256 = {}\ncreated = 2026-12-01\n",
            hash(digit)
        )
    }

    #[test]
    fn only_assistant_sections_are_read_and_quotes_are_taken_off() {
        let text = format!(
            "[General]\ntoasts = false\n\n{}\n[AI-Assistants]\nenabled = true\n\n[ai-assistant-desk]\nname = Desk = [one] # two\ntoken_sha256 = {}\ncreated = 2026-12-02\n",
            section("AI-Assistant-claude-code", "Claude Code", 'a'),
            hash('B'),
        );

        assert_eq!(
            parse(&text),
            Ok(vec![
                Section {
                    name: "Claude Code".into(),
                    token_sha256: hash('a'),
                    created: day("2026-12-01"),
                },
                Section {
                    name: "Desk = [one] # two".into(),
                    token_sha256: hash('b'),
                    created: day("2026-12-02"),
                },
            ])
        );
    }

    #[test]
    fn the_strict_parse_refuses_naming_the_line() {
        let entry = section("AI-Assistant-a", "a", 'b');
        for (text, line) in [
            (format!("{entry}colour = red\n"), 5),
            (format!("{entry}name = again\n"), 5),
            (format!("{entry}just words\n"), 5),
            (entry.replace("2026-12-01", "2026-13-01"), 4),
            (entry.replace(&hash('b'), "abc"), 3),
            (entry.replace("name = \"a\"\n", ""), 1),
            (entry.replace("name = \"a\"", "name = \"  \""), 2),
            (
                format!("{entry}\n{}", section("AI-Assistant-b", " A ", 'c')),
                6,
            ),
        ] {
            assert_eq!(
                parse(&text),
                Err(ConfRefusalKind::Garbled { line }),
                "{text}"
            );
        }
    }

    #[test]
    fn comments_blank_lines_and_other_sections_stray_lines_are_passed_over() {
        let text = format!(
            "stray at the top\n[General]\nnot a key\n{}# mine\n\n; also mine\n",
            section("AI-Assistant-a", "a", 'c')
        );
        assert_eq!(parse(&text).map(|sections| sections.len()), Ok(1));
    }

    #[test]
    fn the_ownership_check_passes_the_owner_and_a_read_write_group_and_closes_others() {
        let me = 1000;
        let mine = 1000;
        let shared = 2000;
        let groups = [mine, shared];
        assert!(trusted(me, mine, 0o600, me, &groups), "owner 0600");
        assert!(trusted(me, mine, 0o640, me, &groups), "owner, group read");
        assert!(
            trusted(9, shared, 0o660, me, &groups),
            "group rw, a group I'm in"
        );
        assert!(
            !trusted(me, mine, 0o644, me, &groups),
            "0644 is open to others"
        );
        assert!(!trusted(9, 3000, 0o660, me, &groups), "a group I'm not in");
        assert!(!trusted(9, shared, 0o640, me, &groups), "group read only");
        assert!(!trusted(9, 9, 0o600, me, &groups), "someone else's");
        assert!(trusted(9, shared, 0o770, me, &groups), "a shared folder");
    }

    /// A configuration file in a folder of its own under `home`, both restricted.
    fn layer(home: &Path, folder: &str, text: &str) -> PathBuf {
        let dir = home.join(folder);
        std::fs::create_dir(&dir).expect("the folder is made");
        let path = dir.join("personal-ledger.conf");
        std::fs::write(&path, text).expect("the file is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                .expect("the folder's mode is set");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .expect("the file's mode is set");
        }
        path
    }

    fn names(read: &ConfAssistants) -> Vec<(String, String, Option<PathBuf>)> {
        read.assistants
            .iter()
            .map(|kept| {
                (
                    kept.name.clone(),
                    kept.token_sha256.clone(),
                    kept.source.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn a_higher_layer_replaces_the_whole_section_by_folded_name() {
        let home = tempfile::tempdir().expect("a temporary directory");
        let system = layer(
            home.path(),
            "system",
            &format!(
                "{}\n{}",
                section("AI-Assistant-team", "Team bot", 'a'),
                section("AI-Assistant-claude", "Claude Code", 'b')
            ),
        );
        let user = layer(
            home.path(),
            "user",
            &format!(
                "{}\n{}",
                section("AI-Assistant-claude", " claude code ", 'c'),
                section("AI-Assistant-desk", "Desk", 'd')
            ),
        );
        let above = layer(
            home.path(),
            "cwd",
            &section("AI-Assistant-other-label", "DESK", 'e'),
        );

        let read = AssistantLayers::new(vec![
            (system.clone(), false),
            (user, true),
            (above.clone(), false),
            (home.path().join("missing.conf"), false),
        ])
        .read();

        assert_eq!(read.refused, Vec::new());
        assert_eq!(
            names(&read),
            [
                ("Team bot".into(), hash('a'), Some(system)),
                ("claude code".into(), hash('c'), None),
                ("DESK".into(), hash('e'), Some(above)),
            ]
        );
    }

    #[test]
    fn a_garbled_file_costs_only_its_assistants() {
        let home = tempfile::tempdir().expect("a temporary directory");
        let user = layer(home.path(), "user", &section("AI-Assistant-a", "a", 'a'));
        let bad = layer(
            home.path(),
            "cwd",
            &format!("{}colour = red\n", section("AI-Assistant-b", "b", 'b')),
        );

        let read = AssistantLayers::new(vec![(user, true), (bad.clone(), false)]).read();

        assert_eq!(names(&read), [("a".into(), hash('a'), None)]);
        assert_eq!(
            read.refused,
            [ConfRefusal {
                path: bad,
                kind: ConfRefusalKind::Garbled { line: 5 }
            }]
        );
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        use super::*;

        fn set_mode(path: &Path, mode: u32) {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                .expect("the mode is set");
        }

        fn refusal(layers: &AssistantLayers) -> Vec<ConfRefusalKind> {
            layers
                .read()
                .refused
                .into_iter()
                .map(|refused| refused.kind)
                .collect()
        }

        #[test]
        fn owner_0600_and_group_rw_0660_pass_and_0644_is_refused_never_repaired() {
            let home = tempfile::tempdir().expect("a temporary directory");
            let user = layer(home.path(), "user", &section("AI-Assistant-a", "a", 'a'));
            let layers = AssistantLayers::new(vec![(user.clone(), true)]);
            assert_eq!(layers.read().assistants.len(), 1, "owner 0600");

            // The file is the user's, in the user's own group: 0660 passes either way.
            set_mode(&user, 0o660);
            assert_eq!(layers.read().assistants.len(), 1, "group rw 0660");

            set_mode(&user, 0o644);
            let read = layers.read();
            assert!(read.assistants.is_empty());
            assert_eq!(
                refusal(&layers),
                [ConfRefusalKind::NotRestricted {
                    file: true,
                    folder: false
                }]
            );
            assert_eq!(
                std::fs::metadata(&user)
                    .expect("the file")
                    .permissions()
                    .mode()
                    & 0o777,
                0o644,
                "never repaired"
            );
        }

        #[test]
        fn the_users_file_is_checked_even_with_no_assistant_and_others_only_with_one() {
            let home = tempfile::tempdir().expect("a temporary directory");
            let user = layer(home.path(), "user", "[General]\ntoasts = false\n");
            let plain = layer(home.path(), "cwd", "[General]\ntoasts = true\n");
            set_mode(&user, 0o644);
            set_mode(&plain, 0o644);

            let layers = AssistantLayers::new(vec![(user.clone(), true), (plain, false)]);

            assert_eq!(
                layers.read().refused,
                [ConfRefusal {
                    path: user,
                    kind: ConfRefusalKind::NotRestricted {
                        file: true,
                        folder: false
                    }
                }]
            );
        }

        #[test]
        fn a_loose_folder_is_refused() {
            let home = tempfile::tempdir().expect("a temporary directory");
            let user = layer(home.path(), "user", &section("AI-Assistant-a", "a", 'a'));
            set_mode(user.parent().expect("a folder"), 0o755);

            assert_eq!(
                refusal(&AssistantLayers::new(vec![(user, true)])),
                [ConfRefusalKind::NotRestricted {
                    file: false,
                    folder: true
                }]
            );
        }

        #[test]
        fn a_symlinked_file_or_folder_is_refused() {
            let home = tempfile::tempdir().expect("a temporary directory");
            let real = layer(home.path(), "real", &section("AI-Assistant-a", "a", 'a'));
            let dir = home.path().join("user");
            std::fs::create_dir(&dir).expect("the folder is made");
            set_mode(&dir, 0o700);
            let linked = dir.join("personal-ledger.conf");
            symlink(&real, &linked).expect("a symlink to the file");
            assert_eq!(
                refusal(&AssistantLayers::new(vec![(linked, true)])),
                [ConfRefusalKind::NotRestricted {
                    file: true,
                    folder: false
                }]
            );

            let folder_link = home.path().join("linked");
            symlink(real.parent().expect("a folder"), &folder_link)
                .expect("a symlink to the folder");
            assert_eq!(
                refusal(&AssistantLayers::new(vec![(
                    folder_link.join("personal-ledger.conf"),
                    true
                )])),
                [ConfRefusalKind::NotRestricted {
                    file: false,
                    folder: true
                }]
            );
        }

        #[test]
        fn a_loose_override_costs_only_its_own_assistants() {
            let home = tempfile::tempdir().expect("a temporary directory");
            let user = layer(home.path(), "user", &section("AI-Assistant-a", "a", 'a'));
            let loose = layer(home.path(), "cwd", &section("AI-Assistant-b", "b", 'b'));
            set_mode(&loose, 0o644);

            let read = AssistantLayers::new(vec![(user, true), (loose.clone(), false)]).read();

            assert_eq!(names(&read), [("a".into(), hash('a'), None)]);
            assert_eq!(read.refused.len(), 1);
            assert_eq!(read.refused[0].path, loose);
        }
    }
}
