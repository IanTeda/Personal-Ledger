//! The device's answers to `lib-assistant`'s ports, shared by both Clients (ADR-0071):
//! [`AssistantsConfFile`] implements `AssistantsFile` over `lib_config`'s `assistants.conf`, mapping
//! types only; `lib_config` keeps the format, the writer and the Unix permission check.
//! [`OsTokenMint`] makes each token from the OS random source, [`ConfSwitch`] writes
//! `[AI-Assistants] enabled` through the device's `ConfigWriter`. Each Client keeps only its
//! clipboard.

use lib_assistant::{
    Access, AccessLevels, Approval, Assistant, AssistantId, AssistantsFile, Chmod, Error,
    ServerSwitch, Token, TokenHash, TokenMint,
};
use lib_config::{
    AssistantAccess, AssistantApprove, AssistantRecord, AssistantsConf, ConfigWriter,
};
use lib_core::configuration::{ConfigKey, ConfigValue};
use rand::RngCore as _;

/// The device's `assistants.conf`, or none where the device has no local configuration folder.
#[derive(Debug, Clone)]
pub struct AssistantsConfFile {
    conf: Option<AssistantsConf>,
}

impl AssistantsConfFile {
    /// The file every Client on this device shares (ADR-0067).
    pub fn device() -> Self {
        Self {
            conf: AssistantsConf::device(),
        }
    }

    pub fn over(conf: AssistantsConf) -> Self {
        Self { conf: Some(conf) }
    }

    /// No file at all, every read and write refused as [`Error::NoFile`]: for a Shell with no
    /// device to keep Assistants on.
    pub(crate) fn absent() -> Self {
        Self { conf: None }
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

fn approval(approve: AssistantApprove) -> Approval {
    match approve {
        AssistantApprove::Ask => Approval::Ask,
        AssistantApprove::Auto => Approval::Auto,
    }
}

fn approve(approval: Approval) -> AssistantApprove {
    match approval {
        Approval::Ask => AssistantApprove::Ask,
        Approval::Auto => AssistantApprove::Auto,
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
        approve: approval(record.approve),
    })
}

fn record(assistant: &Assistant) -> AssistantRecord {
    AssistantRecord {
        id: assistant.id.0,
        name: assistant.name.clone(),
        token_sha256: assistant.token_sha256.as_str().to_owned(),
        created: assistant.created,
        last_used: assistant.last_used,
        approve: approve(assistant.approve),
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
pub struct OsTokenMint;

impl TokenMint for OsTokenMint {
    fn mint(&self) -> Token {
        let mut bytes = [0; 32];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        Token::from_bytes(&bytes)
    }
}

/// `personal-ledger.conf`'s `[AI-Assistants] enabled` and `port`, written through the device's
/// [`ConfigWriter`] as Settings' other This device keys are, which also reports what overrides
/// the port.
#[derive(Debug, Clone)]
pub struct ConfSwitch(ConfigWriter);

impl ConfSwitch {
    pub fn new(writer: ConfigWriter) -> Self {
        Self(writer)
    }
}

impl ServerSwitch for ConfSwitch {
    fn write_enabled(&self, enabled: bool) -> lib_assistant::Result<()> {
        self.0
            .set(ConfigValue::AiAssistantsEnabled(enabled))
            .map_err(|error| {
                tracing::error!(%error, enabled, "Couldn't write the Assistant server switch");
                Error::WriteFailed
            })
    }

    fn write_port(&self, port: u16) -> lib_assistant::Result<()> {
        self.0
            .set(ConfigValue::AiAssistantsPort(port))
            .map_err(|error| {
                tracing::error!(%error, port, "Couldn't write the Assistant server's port");
                Error::WriteFailed
            })
    }

    fn port_override(&self) -> Option<String> {
        self.0.shadow(ConfigKey::AiAssistantsPort)
    }

    fn enabled_override(&self) -> Option<String> {
        self.0.shadow(ConfigKey::AiAssistantsEnabled)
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
        let file = AssistantsConfFile::absent();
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
    fn the_port_is_written_into_ai_assistants_and_its_override_named() {
        let home = tempfile::tempdir().expect("a temporary directory");
        let path = home.path().join("personal-ledger.conf");
        let switch = ConfSwitch::new(ConfigWriter::new(Some(path.clone()), Default::default()));

        switch.write_port(7430).expect("the file writes");

        let written = std::fs::read_to_string(&path).expect("the file reads");
        assert!(written.contains("[AI-Assistants]"), "{written}");
        assert!(written.contains("port = 7430"), "{written}");
        assert_eq!(switch.port_override(), None);

        let overridden = ConfSwitch::new(ConfigWriter::new(
            Some(path),
            lib_config::Overrides::environment([(
                "PERSONAL_LEDGER_AI_ASSISTANTS__PORT".to_owned(),
                "7500".to_owned(),
            )]),
        ));
        assert_eq!(
            overridden.port_override().as_deref(),
            Some("PERSONAL_LEDGER_AI_ASSISTANTS__PORT")
        );
    }

    #[test]
    fn the_switch_override_is_named_only_while_the_environment_sets_it() {
        let home = tempfile::tempdir().expect("a temporary directory");
        let path = home.path().join("personal-ledger.conf");
        let switch = ConfSwitch::new(ConfigWriter::new(Some(path.clone()), Default::default()));
        assert_eq!(switch.enabled_override(), None);

        let overridden = ConfSwitch::new(ConfigWriter::new(
            Some(path),
            lib_config::Overrides::environment([(
                "PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED".to_owned(),
                "false".to_owned(),
            )]),
        ));
        assert_eq!(
            overridden.enabled_override().as_deref(),
            Some("PERSONAL_LEDGER_AI_ASSISTANTS__ENABLED")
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
