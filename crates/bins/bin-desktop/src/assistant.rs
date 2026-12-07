//! The Desktop's answers to `lib-assistant`'s device ports (ADR-0071): [`AssistantsConfFile`]
//! implements `AssistantsFile` over `lib_config`'s `assistants.conf`, mapping types only, as
//! `settings::device` answers `DeviceFile` over `ConfigWriter`; `lib_config` keeps the format, the
//! writer and the Unix permission check. [`OsTokenMint`] makes each token from the OS random
//! source. The AI assistants page and its Dialogs, which will hold them, come later (#1735).

use lib_assistant::{
    Access, AccessLevels, Assistant, AssistantId, AssistantsFile, Chmod, Error, Token, TokenHash,
    TokenMint,
};
use lib_config::{AssistantAccess, AssistantRecord, AssistantsConf};
use rand::RngCore as _;

/// The device's `assistants.conf`, or none where the device has no local configuration folder.
#[derive(Debug, Clone)]
pub(crate) struct AssistantsConfFile {
    conf: Option<AssistantsConf>,
}

impl AssistantsConfFile {
    /// The file every Client on this device shares (ADR-0067).
    pub(crate) fn device() -> Self {
        Self {
            conf: AssistantsConf::device(),
        }
    }

    pub(crate) fn over(conf: AssistantsConf) -> Self {
        Self { conf: Some(conf) }
    }

    fn conf(&self) -> Option<&AssistantsConf> {
        self.conf.as_ref()
    }
}

/// The refusal a failed read or write is, `otherwise` for every failure but a permission check, its
/// cause logged since the refusal names only the path.
fn refusal(otherwise: Error) -> impl FnOnce(lib_config::Error) -> Error {
    move |error| match error {
        lib_config::Error::NotRestricted { path, folder } => Error::NotRestricted {
            path,
            fix: if folder { Chmod::Folder } else { Chmod::File },
        },
        other => {
            tracing::error!(error = %other, "Couldn't read or write the device's Assistants");
            otherwise
        }
    }
}

fn access(level: AssistantAccess) -> Access {
    match level {
        AssistantAccess::Off => Access::Off,
        AssistantAccess::Read => Access::Read,
        AssistantAccess::ReadWrite => Access::ReadWrite,
    }
}

fn level(access: Access) -> AssistantAccess {
    match access {
        Access::Off => AssistantAccess::Off,
        Access::Read => AssistantAccess::Read,
        Access::ReadWrite => AssistantAccess::ReadWrite,
    }
}

/// The Assistant `record` holds, or `None` for a hash `lib_config` would never have read.
fn assistant(record: AssistantRecord) -> Option<Assistant> {
    Some(Assistant {
        id: AssistantId(record.id),
        name: record.name,
        access: record
            .access
            .iter()
            .map(|(domain, level)| (domain.as_str(), access(*level)))
            .collect::<AccessLevels>(),
        token_sha256: TokenHash::from_hex(&record.token_sha256)?,
        created: record.created,
        last_used: record.last_used,
    })
}

fn record(assistant: &Assistant) -> AssistantRecord {
    AssistantRecord {
        id: assistant.id.0,
        name: assistant.name.clone(),
        token_sha256: assistant.token_sha256.as_str().to_owned(),
        created: assistant.created,
        last_used: assistant.last_used,
        access: assistant
            .access
            .iter()
            .map(|(domain, access)| (domain.to_owned(), level(access)))
            .collect(),
    }
}

impl AssistantsFile for AssistantsConfFile {
    fn read(&self) -> lib_assistant::Result<Vec<Assistant>> {
        self.conf()
            .ok_or(Error::NoFile)?
            .read()
            .map_err(refusal(Error::Unreadable))?
            .into_iter()
            .map(|record| assistant(record).ok_or(Error::Unreadable))
            .collect()
    }

    fn write(&self, assistants: &[Assistant]) -> lib_assistant::Result<()> {
        let records: Vec<AssistantRecord> = assistants.iter().map(record).collect();
        self.conf()
            .ok_or(Error::NoFile)?
            .write(&records)
            .map_err(refusal(Error::WriteFailed))
    }
}

/// Makes each token from 32 bytes of the OS random source (ADR-0067).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OsTokenMint;

impl TokenMint for OsTokenMint {
    fn mint(&self) -> Token {
        let mut bytes = [0; 32];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        Token::from_bytes(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use lib_assistant::contract::{self, AssistantsFileFactory};

    use super::*;

    /// Each check's file in a folder of its own under one temporary home.
    struct ConfFiles {
        home: tempfile::TempDir,
        made: usize,
    }

    impl AssistantsFileFactory for ConfFiles {
        type File = AssistantsConfFile;

        fn empty(&mut self) -> Self::File {
            self.made += 1;
            AssistantsConfFile::over(AssistantsConf::new(
                self.home
                    .path()
                    .join(self.made.to_string())
                    .join("assistants")
                    .join("assistants.conf"),
            ))
        }
    }

    #[test]
    fn the_conf_file_keeps_the_assistants_file_contract() {
        contract::run_all(&mut ConfFiles {
            home: tempfile::tempdir().expect("a temporary directory"),
            made: 0,
        });
    }

    #[test]
    fn with_no_local_configuration_folder_the_file_is_refused() {
        let file = AssistantsConfFile { conf: None };
        assert_eq!(file.read(), Err(Error::NoFile));
        assert_eq!(file.write(&[]), Err(Error::NoFile));
    }

    #[cfg(unix)]
    #[test]
    fn a_loosened_folder_is_refused_naming_the_chmod_that_fixes_it() {
        use std::os::unix::fs::PermissionsExt as _;

        let home = tempfile::tempdir().expect("a temporary directory");
        let folder = home.path().join("assistants");
        let file = AssistantsConfFile::over(AssistantsConf::new(folder.join("assistants.conf")));
        file.write(&[]).expect("an empty file writes");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755))
            .expect("the folder is loosened");

        assert_eq!(
            file.read(),
            Err(Error::NotRestricted {
                path: folder,
                fix: Chmod::Folder
            })
        );
    }

    #[test]
    fn each_minted_token_differs() {
        let first = OsTokenMint.mint();
        let second = OsTokenMint.mint();
        assert!(first.expose_secret().starts_with("plk_"));
        assert_ne!(first.expose_secret(), second.expose_secret());
    }
}
