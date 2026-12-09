//! The configuration file layers every device-held section is read from: which files, which is the
//! user's, and the ownership check each is read through (see [`crate::assistant_sections`] for the
//! check's rules). The Assistant and Price Source readers are `impl ConfLayers` blocks in their
//! own modules.

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Why a file's sections weren't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfRefusalKind {
    /// The file (`chmod 600`), its folder (`chmod 700`) or both are open to someone other than the
    /// user, or are symlinks.
    NotRestricted { file: bool, folder: bool },
    /// The line, counted from 1, of a section it can't read.
    Garbled { line: usize },
    /// The file couldn't be read at all.
    Unreadable,
}

/// A file whose sections weren't read, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfRefusal {
    pub path: PathBuf,
    pub kind: ConfRefusalKind,
}

/// The configuration files a section may come from, lowest first, and which is the user's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConfLayers {
    files: Vec<(PathBuf, bool)>,
}

impl ConfLayers {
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
}

/// The refusal a failed read carries.
pub(crate) fn refusal_kind(error: crate::Error) -> ConfRefusalKind {
    match error {
        crate::Error::FileRefused(kind) => kind,
        _ => ConfRefusalKind::Unreadable,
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
