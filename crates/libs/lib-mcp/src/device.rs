//! The device's answers to `lib-assistant`'s ports, shared by both Clients (ADR-0071):
//! [`ConfAssistantsFile`] implements `AssistantsFile` over `lib_config`'s [`ConfigWriter`], which
//! reads the `[AI-Assistant-<slug>]` sections of every configuration file layer behind the
//! ownership check and writes the user's own file (ADR-0076), mapping types only; `lib_config`
//! keeps the format, the merge, the writer and the check. [`OsTokenMint`] makes each token from the
//! OS random source, [`ConfSwitch`] writes `[AI-Assistants] enabled` through the same writer. Each
//! Client keeps only its clipboard.

use lib_assistant::{
    Assistant, AssistantSource, AssistantsFile, DeviceAssistants, Error, Refusal, RefusedFile,
    ServerSwitch, Token, TokenHash, TokenMint,
};
use lib_config::{ConfAssistant, ConfRefusal, ConfRefusalKind, ConfigWriter};
use lib_core::Date;
use lib_core::configuration::{ConfigKey, ConfigValue};
use rand::RngCore as _;

/// The device's Assistants, as the configuration files `writer` reads give them, written to its
/// target, the user's `personal-ledger.conf`; with no target, as on a device with no configuration
/// folder, every read and write is refused as [`Error::NoFile`].
#[derive(Debug, Clone, Default)]
pub struct ConfAssistantsFile {
    writer: ConfigWriter,
}

impl ConfAssistantsFile {
    /// The Assistants of `config`'s files, as start-up found them, written through its writer.
    pub fn device(config: &lib_config::Config) -> Self {
        Self::over(config.writer().clone())
    }

    pub fn over(writer: ConfigWriter) -> Self {
        Self { writer }
    }

    /// No file at all, every read and write refused as [`Error::NoFile`]: for a Shell with no
    /// device to keep Assistants on.
    pub(crate) fn absent() -> Self {
        Self::default()
    }

    /// The device's Assistants, or `None` with no user's file to keep them in.
    fn device_assistants(&self) -> Option<DeviceAssistants> {
        self.writer.target()?;
        let read = self.writer.assistants();
        let mut device = DeviceAssistants {
            assistants: Vec::with_capacity(read.assistants.len()),
            refused: read.refused.into_iter().map(refused_file).collect(),
        };
        for kept in read.assistants {
            match assistant(kept) {
                Some(assistant) => device.assistants.push(assistant),
                None => tracing::error!("Read an Assistant whose token hash isn't 64 hex digits"),
            }
        }
        Some(device)
    }

    /// The user's own file among `device`'s refused files: a write is refused while it fails its
    /// check, which is never repaired.
    fn refused_target(&self, device: &DeviceAssistants) -> Option<RefusedFile> {
        let target = self.writer.target();
        device
            .refused
            .iter()
            .find(|refused| Some(refused.path.as_path()) == target)
            .cloned()
    }
}

/// The Assistant `kept` is, or `None` for a hash `lib_config` would never have read.
fn assistant(kept: ConfAssistant) -> Option<Assistant> {
    Some(Assistant {
        name: kept.name,
        token_sha256: TokenHash::from_hex(&kept.token_sha256)?,
        created: kept.created,
        log_access: kept.log_access,
        source: kept
            .source
            .map_or(AssistantSource::User, AssistantSource::Override),
    })
}

fn refused_file(refused: ConfRefusal) -> RefusedFile {
    RefusedFile {
        path: refused.path,
        refusal: match refused.kind {
            ConfRefusalKind::NotRestricted { file, folder } => {
                Refusal::NotRestricted { file, folder }
            }
            ConfRefusalKind::Garbled { line } => Refusal::Garbled { line },
            ConfRefusalKind::Unreadable => Refusal::Unreadable,
        },
    }
}

/// The refusal a failed write is, its cause logged since the refusal names none.
fn write_refusal(error: lib_config::Error) -> Error {
    match error {
        lib_config::Error::AssistantNameInUse => Error::NameInUse,
        lib_config::Error::NoSuchAssistant => Error::NotFound,
        other => {
            tracing::error!(error = %other, "Couldn't write the device's Assistants");
            Error::WriteFailed
        }
    }
}

impl AssistantsFile for ConfAssistantsFile {
    fn read(&self) -> lib_assistant::Result<DeviceAssistants> {
        self.device_assistants().ok_or(Error::NoFile)
    }

    fn add(
        &self,
        name: &str,
        token_sha256: &TokenHash,
        created: Date,
    ) -> lib_assistant::Result<()> {
        let device = self.device_assistants().ok_or(Error::NoFile)?;
        if let Some(refused) = self.refused_target(&device) {
            return Err(Error::Refused(refused));
        }
        if device.named(name).is_some() {
            return Err(Error::NameInUse);
        }
        self.writer
            .add_assistant(name, token_sha256.as_str(), created)
            .map_err(write_refusal)
    }

    fn replace_token(&self, name: &str, token_sha256: &TokenHash) -> lib_assistant::Result<()> {
        let device = self.device_assistants().ok_or(Error::NoFile)?;
        if let Some(refused) = self.refused_target(&device) {
            return Err(Error::Refused(refused));
        }
        self.writer
            .replace_assistant_token(name, token_sha256.as_str())
            .map_err(write_refusal)
    }

    fn set_log_access(&self, name: &str, log_access: bool) -> lib_assistant::Result<()> {
        let device = self.device_assistants().ok_or(Error::NoFile)?;
        if let Some(refused) = self.refused_target(&device) {
            return Err(Error::Refused(refused));
        }
        self.writer
            .set_assistant_log_access(name, log_access)
            .map_err(write_refusal)
    }

    fn remove(&self, name: &str) -> lib_assistant::Result<()> {
        let device = self.device_assistants().ok_or(Error::NoFile)?;
        if let Some(refused) = self.refused_target(&device) {
            return Err(Error::Refused(refused));
        }
        self.writer.remove_assistant(name).map_err(write_refusal)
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

    /// Each check's files in a folder of their own under one temporary home, each restricted as
    /// the ownership check wants.
    struct ConfFiles {
        home: tempfile::TempDir,
        made: usize,
    }

    impl ConfFiles {
        /// A new `personal-ledger.conf` path in a folder of its own, not yet made.
        fn path(&mut self, folder: &str) -> std::path::PathBuf {
            self.made += 1;
            self.home
                .path()
                .join(self.made.to_string())
                .join(folder)
                .join("personal-ledger.conf")
        }
    }

    impl AssistantsFileFactory for ConfFiles {
        type File = ConfAssistantsFile;

        fn empty(&mut self) -> Self::File {
            let user = self.path("personal-ledger");
            ConfAssistantsFile::over(ConfigWriter::with_layer_files(
                Some(user.clone()),
                vec![(user, true)],
            ))
        }

        fn overriding(&mut self, name: &str) -> (Self::File, std::path::PathBuf) {
            let user = self.path("personal-ledger");
            let system = self.path("etc");
            // Written by hand, restricted, as an administrator's file would be.
            let writer = ConfigWriter::with_layer_files(Some(system.clone()), Vec::new());
            writer
                .add_assistant(name, &"a".repeat(64), "2026-12-01".parse().expect("a date"))
                .expect("the system file writes");
            let file = ConfAssistantsFile::over(ConfigWriter::with_layer_files(
                Some(user.clone()),
                vec![(system.clone(), false), (user, true)],
            ));
            (file, system)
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
        let file = ConfAssistantsFile::absent();
        assert_eq!(file.read(), Err(Error::NoFile));
        assert_eq!(
            file.add(
                "a",
                &TokenHash::of("a"),
                "2026-12-01".parse().expect("a date")
            ),
            Err(Error::NoFile)
        );
        assert_eq!(file.remove("a"), Err(Error::NoFile));
    }

    #[cfg(unix)]
    #[test]
    fn a_loose_users_file_is_refused_naming_its_fix_and_never_written() {
        use std::os::unix::fs::PermissionsExt as _;

        let mut files = ConfFiles {
            home: tempfile::tempdir().expect("a temporary directory"),
            made: 0,
        };
        let file = files.empty();
        let today = "2026-12-01".parse().expect("a date");
        file.add("a", &TokenHash::of("a"), today)
            .expect("a new name adds");
        let path = file.writer.target().expect("a target").to_path_buf();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
            .expect("the file is loosened");
        let loose = RefusedFile {
            path: path.clone(),
            refusal: Refusal::NotRestricted {
                file: true,
                folder: false,
            },
        };

        let read = file.read().expect("the files read");
        assert_eq!(read.assistants, Vec::new(), "its Assistants aren't read");
        assert_eq!(read.refused, std::slice::from_ref(&loose));
        assert_eq!(loose.fixes(), [format!("chmod 600 {}", path.display())]);
        let before = std::fs::read_to_string(&path).expect("the file reads");
        assert_eq!(
            file.add("b", &TokenHash::of("b"), today),
            Err(Error::Refused(loose.clone()))
        );
        assert_eq!(file.remove("a"), Err(Error::Refused(loose)));
        assert_eq!(
            std::fs::read_to_string(&path).expect("the file reads"),
            before
        );
        assert_eq!(
            std::fs::metadata(&path)
                .expect("the file")
                .permissions()
                .mode()
                & 0o777,
            0o644,
            "never repaired"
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
