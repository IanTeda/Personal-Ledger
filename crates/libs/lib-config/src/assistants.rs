//! `assistants.conf`, the device's AI Assistants (ADR-0067, ADR-0070, ADR-0071): the file's format,
//! its own record type, its own restrictive writer and, on Unix, the check that the folder and file
//! belong to the running user alone. Both Clients answer `lib-assistant`'s `AssistantsFile` port
//! over [`AssistantsConf`], mapping types only; `lib-config` never names `lib-assistant`, since the
//! Sync Server builds it too.
//!
//! The file lives in its own folder, `dirs::config_local_dir()/personal-ledger/assistants/`, apart
//! from `personal-ledger.conf`, which is usually `0644` and written by [`crate::ConfigWriter`] with
//! default modes. It is always written whole by the Client, never edited line by line, so it is
//! read with its own small parser that refuses whatever it doesn't know rather than the `config`
//! crate, which would pass an unknown key or a stray line by:
//!
//! ```ini
//! [assistant.1]
//! name = Claude Code
//! token_sha256 = <64 hex digits>
//! created = 2026-12-07
//! last_used = 2026-12-07
//! approve = ask
//! access.tags = read
//! access.bills = read-write
//! ```
//!
//! A domain is a string key here, since `lib-config` can't name `lib-assistant`'s domains, and one
//! with no `access.` line is Off. `last_used` is left out until the Assistant's first request.
//! `approve` is `ask` or `auto` (ADR-0073), and an entry without it, written before it was, asks.
//!
//! On Unix every read and write first checks the folder and file (ADR-0067): owned by the effective
//! user, a directory and a regular file rather than symlinks, and `mode & 0o077 == 0`. The file is
//! opened `O_NOFOLLOW` and checked through the open handle it is then read from, as OpenSSH checks
//! a private key. A failed check refuses with the `chmod` that fixes it and never repairs. There is
//! no check on other systems, where the folder is the non-roaming LocalAppData.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use lib_core::Date;

use crate::{Error, Result};

/// The folder under the device's local configuration folder that holds the file.
const FOLDER: &str = "assistants";
/// The file itself.
const FILE: &str = "assistants.conf";
/// Written beside the file, then renamed over it.
const PARTIAL: &str = "assistants.conf.partial";
/// Each Assistant's section is `[assistant.<id>]`.
const SECTION: &str = "assistant.";
/// Each domain's level is `access.<domain> = <level>`.
const ACCESS: &str = "access.";

const HEADER: &str = "# Personal Ledger's AI Assistants (ADR-0067). The Client writes this file: \
each token is kept\n# only as its SHA-256. This folder and file must stay readable by you alone \
(chmod 700 / 600).\n";

/// An Assistant's level for one domain, as the file spells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AssistantAccess {
    /// `off`, and what a domain with no line is.
    #[default]
    Off,
    /// `read`.
    Read,
    /// `read-write`.
    ReadWrite,
}

impl AssistantAccess {
    fn spelt(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Read => "read",
            Self::ReadWrite => "read-write",
        }
    }

    fn read(text: &str) -> Option<Self> {
        [Self::Off, Self::Read, Self::ReadWrite]
            .into_iter()
            .find(|access| access.spelt() == text)
    }
}

/// Whether an Assistant's changes are each approved in the Assistant first (ADR-0073), as the
/// file spells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AssistantApprove {
    /// `ask`: each change is asked for, and what an entry without the key is.
    #[default]
    Ask,
    /// `auto`: changes are made without asking.
    Auto,
}

impl AssistantApprove {
    fn spelt(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
        }
    }

    fn read(text: &str) -> Option<Self> {
        [Self::Ask, Self::Auto]
            .into_iter()
            .find(|approve| approve.spelt() == text)
    }
}

/// One Assistant's entry in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantRecord {
    pub id: u32,
    /// One line, as the Client wrote it.
    pub name: String,
    /// The token's SHA-256, 64 lowercase hex digits.
    pub token_sha256: String,
    pub created: Date,
    pub last_used: Option<Date>,
    pub approve: AssistantApprove,
    /// Each domain's level by its key; a domain not named is Off.
    pub access: BTreeMap<String, AssistantAccess>,
}

impl AssistantRecord {
    /// `domain`'s level, Off when the entry doesn't name it.
    pub fn access(&self, domain: &str) -> AssistantAccess {
        self.access.get(domain).copied().unwrap_or_default()
    }
}

/// The device's `assistants.conf`, read and written whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantsConf {
    path: PathBuf,
}

impl AssistantsConf {
    /// The file at `path`, its folder being `path`'s parent; a test's lives in a temporary folder.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The device's file, `dirs::config_local_dir()/personal-ledger/assistants/assistants.conf`, or
    /// `None` with no local configuration folder, as with no home folder.
    pub fn device() -> Option<Self> {
        let base = dirs::config_local_dir()?;
        Some(Self::new(
            base.join(crate::Config::application_name())
                .join(FOLDER)
                .join(FILE),
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Every Assistant in the file, in its order; none when the folder or the file doesn't exist.
    ///
    /// # Errors
    /// [`Error::NotRestricted`] when the folder or file is open to another user or is a symlink
    /// (Unix only), [`Error::Read`] when it can't be read, and [`Error::Garbled`] for a line, key or
    /// value it doesn't know, a required key missing, or an id or key given twice.
    pub fn read(&self) -> Result<Vec<AssistantRecord>> {
        if !exists(self.folder(), |source| Error::Read {
            path: self.folder().to_path_buf(),
            source,
        })? {
            return Ok(Vec::new());
        }
        check_folder(self.folder())?;
        let Some(mut file) = open_checked(&self.path)? else {
            return Ok(Vec::new());
        };
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|source| Error::Read {
                path: self.path.clone(),
                source,
            })?;
        parse(&text, &self.path)
    }

    /// Replaces the file with `records`: the folder is created `0o700` if it is missing, and the
    /// partial file `0o600` with `create_new`, then renamed over the file, so a failed write leaves
    /// the old file whole and the new one is never readable by another user, whatever the umask.
    ///
    /// # Errors
    /// [`Error::NotRestricted`] when the existing folder or file is open to another user (Unix
    /// only), [`Error::Validation`] for an entry the file can't hold (a name of more than one line,
    /// a malformed domain key or hash), and [`Error::Write`] when it can't be written.
    pub fn write(&self, records: &[AssistantRecord]) -> Result<()> {
        let text = render(records)?;
        let folder = self.folder();
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| Error::Write { path, source }
        };
        create_folder(folder)?;
        check_folder(folder)?;
        open_checked(&self.path)?;
        let partial = folder.join(PARTIAL);
        // A partial left by a write that failed part way is only ever this writer's own, in a
        // folder no one else can write to.
        match std::fs::remove_file(&partial) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(io(&partial)(error));
            }
            _ => {}
        }
        let mut file = create_partial(&partial)?;
        file.write_all(text.as_bytes()).map_err(io(&partial))?;
        file.sync_all().map_err(io(&partial))?;
        std::fs::rename(&partial, &self.path).map_err(io(&self.path))
    }
}

/// Whether `path` exists, not following a final symlink.
fn exists(path: &Path, io: impl FnOnce(std::io::Error) -> Error) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io(error)),
    }
}

/// Makes the folder `0o700`, and its parents with the default mode, unless it is there already.
fn create_folder(folder: &Path) -> Result<()> {
    let io = |source| Error::Write {
        path: folder.to_path_buf(),
        source,
    };
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(io(error)),
        _ => Ok(()),
    }
}

/// Opens a new partial file `0o600`, refusing one that is there.
fn create_partial(partial: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(partial).map_err(|source| Error::Write {
        path: partial.to_path_buf(),
        source,
    })
}

/// Whether `metadata` is owned by the effective user and closed to everyone else.
#[cfg(unix)]
fn restricted(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    metadata.uid() == rustix::process::geteuid().as_raw() && metadata.mode() & 0o077 == 0
}

/// Refuses a folder that is a symlink, not a directory, or open to another user.
#[cfg(unix)]
fn check_folder(folder: &Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(folder).map_err(|source| Error::Read {
        path: folder.to_path_buf(),
        source,
    })?;
    if metadata.is_dir() && restricted(&metadata) {
        Ok(())
    } else {
        Err(Error::NotRestricted {
            path: folder.to_path_buf(),
            folder: true,
        })
    }
}

#[cfg(not(unix))]
fn check_folder(_folder: &Path) -> Result<()> {
    Ok(())
}

/// The file opened for reading without following a symlink and checked through the handle, or
/// `None` when there is no file.
#[cfg(unix)]
fn open_checked(path: &Path) -> Result<Option<File>> {
    use rustix::fs::{Mode, OFlags};
    let refused = || Error::NotRestricted {
        path: path.to_path_buf(),
        folder: false,
    };
    let opened = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    );
    let file = match opened {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => return Err(refused()),
        Err(errno) => {
            return Err(Error::Read {
                path: path.to_path_buf(),
                source: errno.into(),
            });
        }
    };
    let metadata = file.metadata().map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.is_file() && restricted(&metadata) {
        Ok(Some(file))
    } else {
        Err(refused())
    }
}

#[cfg(not(unix))]
fn open_checked(path: &Path) -> Result<Option<File>> {
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Whether `key` can be a domain's key: lowercase letters, digits, `_` and `-`.
fn domain_key(key: &str) -> bool {
    !key.is_empty()
        && key.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

fn token_hash(hex: &str) -> bool {
    hex.len() == 64
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn render(records: &[AssistantRecord]) -> Result<String> {
    let invalid = |what: &str, id: u32| Error::Validation(format!("assistant {id}: {what}"));
    let mut text = String::from(HEADER);
    for record in records {
        let name = record.name.trim();
        if name.is_empty() || name.contains(['\n', '\r']) {
            return Err(invalid("a name must be one line of text", record.id));
        }
        if !token_hash(&record.token_sha256) {
            return Err(invalid(
                "a token hash must be 64 lowercase hex digits",
                record.id,
            ));
        }
        // `write!` to a `String` never fails.
        let _ = write!(
            text,
            "\n[{SECTION}{id}]\nname = {name}\ntoken_sha256 = {hash}\ncreated = {created}\n",
            id = record.id,
            hash = record.token_sha256,
            created = record.created,
        );
        if let Some(last_used) = record.last_used {
            let _ = writeln!(text, "last_used = {last_used}");
        }
        let _ = writeln!(text, "approve = {}", record.approve.spelt());
        for (domain, access) in &record.access {
            if !domain_key(domain) {
                return Err(invalid(
                    "a domain key must be lowercase letters, digits, _ or -",
                    record.id,
                ));
            }
            let _ = writeln!(text, "{ACCESS}{domain} = {}", access.spelt());
        }
    }
    Ok(text)
}

/// One entry's keys as read so far.
#[derive(Default)]
struct Entry {
    id: u32,
    name: Option<String>,
    token_sha256: Option<String>,
    created: Option<Date>,
    last_used: Option<Date>,
    approve: Option<AssistantApprove>,
    access: BTreeMap<String, AssistantAccess>,
}

impl Entry {
    fn finish(self) -> Option<AssistantRecord> {
        Some(AssistantRecord {
            id: self.id,
            name: self.name?,
            token_sha256: self.token_sha256?,
            created: self.created?,
            last_used: self.last_used,
            approve: self.approve.unwrap_or_default(),
            access: self.access,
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
        match key {
            "name" => once(
                &mut self.name,
                (!value.is_empty()).then(|| value.to_owned()),
            ),
            "token_sha256" => once(
                &mut self.token_sha256,
                token_hash(value).then(|| value.to_owned()),
            ),
            "created" => once(&mut self.created, value.parse().ok()),
            "last_used" => once(&mut self.last_used, value.parse().ok()),
            "approve" => once(&mut self.approve, AssistantApprove::read(value)),
            _ => {
                let domain = key
                    .strip_prefix(ACCESS)
                    .filter(|domain| domain_key(domain))?;
                let access = AssistantAccess::read(value)?;
                self.access
                    .insert(domain.to_owned(), access)
                    .is_none()
                    .then_some(())
            }
        }
    }
}

fn parse(text: &str, path: &Path) -> Result<Vec<AssistantRecord>> {
    let mut records: Vec<AssistantRecord> = Vec::new();
    let mut entry: Option<(Entry, usize)> = None;
    let garbled = |line: usize| Error::Garbled {
        path: path.to_path_buf(),
        line,
    };
    let close = |entry: Option<(Entry, usize)>, records: &mut Vec<AssistantRecord>| {
        let Some((entry, opened)) = entry else {
            return Ok(());
        };
        let record = entry.finish().ok_or_else(|| garbled(opened))?;
        if records.iter().any(|kept| kept.id == record.id) {
            return Err(garbled(opened));
        }
        records.push(record);
        Ok(())
    };
    for (at, line) in text.lines().enumerate() {
        let number = at + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(section) = line.strip_prefix('[') {
            let id = section
                .strip_suffix(']')
                .and_then(|inner| inner.strip_prefix(SECTION))
                .filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| garbled(number))?;
            close(entry.take(), &mut records)?;
            entry = Some((
                Entry {
                    id,
                    ..Entry::default()
                },
                number,
            ));
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| garbled(number))?;
        let (current, _) = entry.as_mut().ok_or_else(|| garbled(number))?;
        current
            .take(key.trim(), value.trim())
            .ok_or_else(|| garbled(number))?;
    }
    close(entry, &mut records)?;
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().expect("an ISO date in a test")
    }

    fn hash(digit: char) -> String {
        digit.to_string().repeat(64)
    }

    fn record(id: u32, name: &str) -> AssistantRecord {
        AssistantRecord {
            id,
            name: name.into(),
            token_sha256: hash('a'),
            created: day("2026-12-01"),
            last_used: Some(day("2026-12-06")),
            approve: AssistantApprove::Auto,
            access: [
                ("bills".to_string(), AssistantAccess::ReadWrite),
                ("tags".to_string(), AssistantAccess::Read),
                ("payees".to_string(), AssistantAccess::Off),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// A file in its `assistants` folder under a temporary home, the folder not yet made.
    fn conf() -> (tempfile::TempDir, AssistantsConf) {
        let home = tempfile::tempdir().expect("a temporary directory");
        let path = home.path().join("personal-ledger").join(FOLDER).join(FILE);
        (home, AssistantsConf::new(path))
    }

    fn written(text: &str) -> (tempfile::TempDir, AssistantsConf) {
        let (home, conf) = conf();
        conf.write(&[]).expect("an empty file writes");
        std::fs::write(conf.path(), text).expect("the file is rewritten in place");
        (home, conf)
    }

    #[test]
    fn with_no_folder_or_no_file_there_are_no_assistants() {
        let (_home, conf) = conf();
        assert_eq!(conf.read().expect("no folder reads"), Vec::new());
        assert!(!conf.folder().exists(), "a read creates nothing");

        create_folder(conf.folder()).expect("the folder is made");
        assert_eq!(conf.read().expect("no file reads"), Vec::new());
    }

    #[test]
    fn every_field_is_written_and_read_back() {
        let (_home, conf) = conf();
        let records = vec![
            record(1, "Claude Code"),
            AssistantRecord {
                last_used: None,
                access: BTreeMap::new(),
                ..record(7, "Desk = [one] # two")
            },
        ];
        conf.write(&records).expect("the records write");
        assert_eq!(conf.read().expect("the file reads"), records);
        assert_eq!(records[1].access("tags"), AssistantAccess::Off);
    }

    #[test]
    fn the_file_is_spelt_as_documented() {
        let (_home, conf) = conf();
        conf.write(&[record(3, "Claude Code")])
            .expect("the record writes");
        let text = std::fs::read_to_string(conf.path()).expect("the file reads");
        let body = text.strip_prefix(HEADER).expect("the header first");
        assert_eq!(
            body,
            format!(
                "\n[assistant.3]\nname = Claude Code\ntoken_sha256 = {}\ncreated = 2026-12-01\n\
                 last_used = 2026-12-06\napprove = auto\naccess.bills = read-write\naccess.payees = off\n\
                 access.tags = read\n",
                hash('a')
            )
        );
    }

    #[test]
    fn a_write_replaces_the_file_through_a_partial_and_leaves_none() {
        let (_home, conf) = conf();
        conf.write(&[record(1, "a"), record(2, "b")])
            .expect("the first write");
        let stale = conf.folder().join(PARTIAL);
        std::fs::write(&stale, "half a file").expect("a stale partial is left");

        conf.write(&[record(2, "b")]).expect("the second write");

        assert_eq!(conf.read().expect("the file reads"), vec![record(2, "b")]);
        assert!(!stale.exists(), "the partial was renamed over the file");
    }

    #[test]
    fn an_entry_the_file_cant_hold_is_refused_and_nothing_is_written() {
        let (_home, conf) = conf();
        for bad in [
            record(1, "two\nlines"),
            AssistantRecord {
                token_sha256: "ABC".into(),
                ..record(1, "a")
            },
            AssistantRecord {
                access: [("Bad Key".to_string(), AssistantAccess::Read)].into(),
                ..record(1, "a")
            },
        ] {
            assert!(matches!(conf.write(&[bad]), Err(Error::Validation(_))));
        }
        assert!(!conf.path().exists());
    }

    #[test]
    fn an_unknown_or_garbled_line_key_or_value_is_refused_naming_its_line() {
        let entry = format!(
            "[assistant.1]\nname = a\ntoken_sha256 = {}\ncreated = 2026-12-01\n",
            hash('b')
        );
        for (text, line) in [
            (format!("{entry}access.tags = admin\n"), 5),
            (format!("{entry}access.tags = read\naccess.tags = off\n"), 6),
            (format!("{entry}colour = red\n"), 5),
            (format!("{entry}last_used = yesterday\n"), 5),
            (format!("{entry}approve = sometimes\n"), 5),
            (format!("{entry}approve = ask\napprove = auto\n"), 6),
            (format!("{entry}just words\n"), 5),
            (entry.replace("2026-12-01", "2026-13-01"), 4),
            (entry.replace(&hash('b'), "abc"), 3),
            (entry.replace("[assistant.1]", "[assistant.x]"), 1),
            (entry.replace("[assistant.1]", "[General]"), 1),
            (entry.replace("name = a\n", ""), 1),
            (format!("{entry}\n{entry}"), 6),
            ("name = a\n".to_string(), 1),
        ] {
            let (_home, conf) = written(&text);
            match conf.read() {
                Err(Error::Garbled { line: at, .. }) => assert_eq!(at, line, "{text}"),
                other => panic!("{text:?} should be refused at line {line}, got {other:?}"),
            }
        }
    }

    #[test]
    fn comments_and_blank_lines_are_passed_over() {
        let (_home, conf) = written(&format!(
            "# mine\n\n; also mine\n[assistant.2]\nname = a\ntoken_sha256 = {}\ncreated = 2026-12-01\n",
            hash('c')
        ));
        let read = conf.read().expect("the file reads");
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].last_used, None);
        assert_eq!(read[0].approve, AssistantApprove::Ask, "no key asks");
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        use super::*;

        fn mode(path: &Path) -> u32 {
            std::fs::metadata(path)
                .expect("the path exists")
                .permissions()
                .mode()
                & 0o777
        }

        fn set_mode(path: &Path, mode: u32) {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                .expect("the mode is set");
        }

        fn refusal(conf: &AssistantsConf) -> String {
            match conf.read() {
                Err(error @ Error::NotRestricted { .. }) => error.to_string(),
                other => panic!("expected a refusal, got {other:?}"),
            }
        }

        #[test]
        fn the_folder_is_made_0700_and_the_file_0600() {
            let (_home, conf) = conf();
            conf.write(&[record(1, "a")]).expect("the record writes");
            assert_eq!(mode(conf.folder()), 0o700);
            assert_eq!(mode(conf.path()), 0o600);

            conf.write(&[record(1, "a"), record(2, "b")])
                .expect("a rewrite");
            assert_eq!(mode(conf.path()), 0o600, "a rewrite keeps the file closed");
        }

        #[test]
        fn a_loosened_folder_is_refused_naming_chmod_700_and_never_repaired() {
            let (_home, conf) = conf();
            conf.write(&[record(1, "a")]).expect("the record writes");
            set_mode(conf.folder(), 0o750);

            let message = refusal(&conf);
            assert!(
                message.contains(&format!("chmod 700 {}", conf.folder().display())),
                "{message}"
            );
            assert!(matches!(
                conf.write(&[]),
                Err(Error::NotRestricted { folder: true, .. })
            ));
            assert_eq!(mode(conf.folder()), 0o750);
            set_mode(conf.folder(), 0o700);
            assert_eq!(conf.read().expect("restored"), vec![record(1, "a")]);
        }

        #[test]
        fn a_loosened_file_is_refused_naming_chmod_600_and_never_repaired() {
            let (_home, conf) = conf();
            conf.write(&[record(1, "a")]).expect("the record writes");
            set_mode(conf.path(), 0o644);

            let message = refusal(&conf);
            assert!(
                message.contains(&format!("chmod 600 {}", conf.path().display())),
                "{message}"
            );
            assert!(matches!(
                conf.write(&[]),
                Err(Error::NotRestricted { folder: false, .. })
            ));
            assert_eq!(mode(conf.path()), 0o644);
        }

        #[test]
        fn a_symlinked_file_or_folder_is_refused() {
            let (home, conf) = conf();
            conf.write(&[record(1, "a")]).expect("the record writes");
            let elsewhere = home.path().join("elsewhere.conf");
            std::fs::rename(conf.path(), &elsewhere).expect("the file moves");
            symlink(&elsewhere, conf.path()).expect("a symlink to it");
            assert!(matches!(
                conf.read(),
                Err(Error::NotRestricted { folder: false, .. })
            ));

            let real = home.path().join("real-folder");
            std::fs::rename(conf.folder(), &real).expect("the folder moves");
            symlink(&real, conf.folder()).expect("a symlink to it");
            assert!(matches!(
                conf.read(),
                Err(Error::NotRestricted { folder: true, .. })
            ));
        }
    }
}
