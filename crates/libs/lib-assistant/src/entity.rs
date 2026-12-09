//! An Assistant (`GLOSSARY.md`): who it is on this device, its name, the SHA-256 of its token
//! (ADR-0067), the day it was added and the configuration file it comes from (ADR-0076); what it
//! may do is each Ledger's Assistant Permission. The token itself is made once, shown once and
//! never kept.

use std::collections::BTreeMap;
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lib_core::Date;
use lib_viper::assistant::ToolAccess;
use secrecy::{ExposeSecret as _, SecretString};
use sha2::{Digest as _, Sha256};

/// What an Assistant may do with one domain's Assistant Tools (ADR-0070).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Access {
    /// The domain's tools are hidden.
    #[default]
    Off,
    /// The domain's read tools are listed.
    Read,
    /// The domain's read and write tools are listed.
    ReadWrite,
}

impl Access {
    /// Whether a domain at this level lists `tool`: a read tool at Read or Read & write, a write
    /// tool only at Read & write (ADR-0070).
    pub fn allows(self, tool: ToolAccess) -> bool {
        match (self, tool) {
            (Self::Off, _) | (Self::Read, ToolAccess::Write) => false,
            (Self::Read, ToolAccess::Read) | (Self::ReadWrite, _) => true,
        }
    }
}

/// An Assistant's level per domain, by the domain's key (`AssistantTool::domain`, such as `tags`).
/// A domain it doesn't name is [`Access::Off`], so Off is never stored and two equal sets of levels
/// compare equal however they were built.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessLevels(BTreeMap<String, Access>);

impl AccessLevels {
    /// `domain`'s level, Off when it isn't named.
    pub fn get(&self, domain: &str) -> Access {
        self.0.get(domain).copied().unwrap_or_default()
    }

    /// Sets `domain`'s level; Off forgets the domain.
    pub fn set(&mut self, domain: &str, access: Access) {
        match access {
            Access::Off => {
                self.0.remove(domain);
            }
            Access::Read | Access::ReadWrite => {
                self.0.insert(domain.to_owned(), access);
            }
        }
    }

    /// Each domain whose level isn't Off, by key.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Access)> {
        self.0
            .iter()
            .map(|(domain, access)| (domain.as_str(), *access))
    }
}

impl<'d> FromIterator<(&'d str, Access)> for AccessLevels {
    fn from_iter<I: IntoIterator<Item = (&'d str, Access)>>(levels: I) -> Self {
        let mut set = Self::default();
        for (domain, access) in levels {
            set.set(domain, access);
        }
        set
    }
}

/// Whether an Assistant's changes are each approved first, in the Assistant (ADR-0073): its
/// **Approve changes**, Ask each time or Don't ask. It matters only while some domain is on Read &
/// write.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Approval {
    /// Ask each time: each change is asked for through an MCP elicitation, and an Assistant whose
    /// host can't show one is refused.
    #[default]
    Ask,
    /// Don't ask: changes are made as they are called, the decision left to the host.
    Auto,
}

/// An Assistant's token: `plk_` and 32 random bytes, base64url without padding (ADR-0067). Shown
/// once in Add assistant, then dropped; only its [`TokenHash`] is written.
#[derive(Debug, Clone)]
pub struct Token(SecretString);

impl Token {
    /// The token made from 32 random bytes, which the Client's [`crate::TokenMint`] draws from the
    /// OS random source.
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(SecretString::from(format!(
            "plk_{}",
            URL_SAFE_NO_PAD.encode(bytes)
        )))
    }

    /// The token's text, for the one time it is shown.
    pub fn expose_secret(&self) -> &str {
        self.0.expose_secret()
    }

    /// The SHA-256 that is kept in its place.
    pub fn hash(&self) -> TokenHash {
        TokenHash::of(self.expose_secret())
    }
}

/// The SHA-256 of a token, as 64 lowercase hex digits: what `personal-ledger.conf` keeps. A random
/// 256-bit token needs no salt, and the hash can't be used to log in (ADR-0067).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TokenHash(String);

impl TokenHash {
    /// The hash of the token text `token`, as a bearer check computes it from a request.
    pub fn of(token: &str) -> Self {
        let digest = Sha256::digest(token.as_bytes());
        Self(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// A hash read back from the file, if it is 64 hex digits; kept lowercase.
    pub fn from_hex(hex: &str) -> Option<Self> {
        (hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| Self(hex.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an Assistant comes from (ADR-0076): the user's own `personal-ledger.conf`, which Add,
/// Rotate token and Revoke write, or another configuration file, which they never do.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AssistantSource {
    User,
    /// Set by this file: one above the user's, an Override, or the system file below it.
    Override(PathBuf),
}

/// One Assistant as the device's configuration files give it. Its name is its identity, matched
/// by [`name_key`]: a rename is Revoke and Add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assistant {
    pub name: String,
    pub token_sha256: TokenHash,
    pub created: Date,
    pub source: AssistantSource,
}

/// Why a configuration file's Assistants weren't read (ADR-0076).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// The file, its folder or both are open to someone other than the user running Personal
    /// Ledger, or are symlinks: each fails the ownership check, and its `chmod` fixes it.
    NotRestricted { file: bool, folder: bool },
    /// The line, counted from 1, of an Assistant section it can't read.
    Garbled { line: usize },
    /// The file couldn't be read.
    Unreadable,
}

/// A configuration file whose Assistants weren't read, and why. It is never repaired.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RefusedFile {
    pub path: PathBuf,
    pub refusal: Refusal,
}

impl RefusedFile {
    /// The commands that restrict the file and its folder, as the page shows them, the file's
    /// first: `chmod 600 <file>`, `chmod 700 <folder>`. None for a file refused another way.
    pub fn fixes(&self) -> Vec<String> {
        let Refusal::NotRestricted { file, folder } = self.refusal else {
            return Vec::new();
        };
        let folder_path = self
            .path
            .parent()
            .map(|parent| parent.display().to_string());
        let mut fixes = Vec::new();
        if file {
            fixes.push(format!(
                "chmod {} {}",
                Chmod::File.mode(),
                self.path.display()
            ));
        }
        if folder && let Some(folder_path) = folder_path {
            fixes.push(format!("chmod {} {folder_path}", Chmod::Folder.mode()));
        }
        fixes
    }
}

/// The device's Assistants as one read of its configuration files gives them: every Assistant,
/// merged by name across the files, and every file refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceAssistants {
    pub assistants: Vec<Assistant>,
    pub refused: Vec<RefusedFile>,
}

impl DeviceAssistants {
    /// The Assistant named `name`, matched by [`name_key`].
    pub fn named(&self, name: &str) -> Option<&Assistant> {
        let key = name_key(name);
        self.assistants
            .iter()
            .find(|assistant| name_key(&assistant.name) == key)
    }
}

/// An Assistant's name as kept: its runs of whitespace, line breaks included, made one space and
/// its ends trimmed, so it stays one line of the file; refused when nothing is left.
pub(crate) fn kept_name(name: &str) -> crate::Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err(crate::Error::NameRequired)
    } else {
        Ok(name)
    }
}

/// An Assistant Permission (`GLOSSARY.md`, ADR-0076): what one Assistant, by name, may do with
/// this Ledger. Ledger data, not Configuration, so each Ledger keeps its own and it syncs with the
/// Ledger. An Assistant with none has every domain Off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantPermission {
    /// The name as first set, as the Permissions page shows it; matched by [`name_key`].
    pub name: String,
    pub levels: AccessLevels,
    pub approve: Approval,
    /// The last day the Assistant used this Ledger, `None` until it does.
    pub last_used: Option<Date>,
}

impl AssistantPermission {
    /// A new Permission for `name`, every domain Off and Approve changes Ask: what a first set on
    /// a name with no Permission starts from.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.trim().to_owned(),
            levels: AccessLevels::default(),
            approve: Approval::Ask,
            last_used: None,
        }
    }
}

/// The key an Assistant's name is matched by, in the conf and in the Ledger alike (ADR-0076): the
/// name trimmed, then lowercased by Unicode's rules, so " claude code " is "Claude Code" and
/// "ölbot" is "Ölbot".
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The `chmod` that restricts a configuration file or its folder to its owner (ADR-0076).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chmod {
    /// `chmod 700`, for the folder.
    Folder,
    /// `chmod 600`, for the file.
    File,
}

impl Chmod {
    /// The mode, as `chmod` is given it.
    pub fn mode(self) -> &'static str {
        match self {
            Self::Folder => "700",
            Self::File => "600",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_allows_nothing_read_only_reads_and_read_write_both() {
        let allowed = |access: Access, tool| access.allows(tool);

        assert!(!allowed(Access::Off, ToolAccess::Read));
        assert!(!allowed(Access::Off, ToolAccess::Write));
        assert!(allowed(Access::Read, ToolAccess::Read));
        assert!(!allowed(Access::Read, ToolAccess::Write));
        assert!(allowed(Access::ReadWrite, ToolAccess::Read));
        assert!(allowed(Access::ReadWrite, ToolAccess::Write));
    }

    #[test]
    fn a_token_is_plk_and_its_32_bytes_in_base64url_without_padding() {
        let token = Token::from_bytes(&[0xff; 32]);
        assert_eq!(token.expose_secret(), format!("plk_{}8", "_".repeat(42)));
    }

    #[test]
    fn a_tokens_hash_is_its_sha256_in_lowercase_hex() {
        assert_eq!(
            TokenHash::of("abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            Token::from_bytes(&[0; 32]).hash(),
            TokenHash::of(Token::from_bytes(&[0; 32]).expose_secret())
        );
    }

    #[test]
    fn a_hash_reads_back_only_as_64_hex_digits() {
        let upper = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert_eq!(TokenHash::from_hex(upper), Some(TokenHash::of("abc")));
        assert_eq!(TokenHash::from_hex("ba78"), None);
        assert_eq!(TokenHash::from_hex(&"g".repeat(64)), None);
    }

    #[test]
    fn a_token_never_shows_in_debug() {
        let token = Token::from_bytes(&[7; 32]);
        assert!(!format!("{token:?}").contains(token.expose_secret()));
    }

    #[test]
    fn a_domain_not_named_is_off_and_off_is_never_kept() {
        let mut levels: AccessLevels = [("tags", Access::Read), ("bills", Access::Off)]
            .into_iter()
            .collect();
        assert_eq!(levels.get("tags"), Access::Read);
        assert_eq!(levels.get("bills"), Access::Off);
        assert_eq!(levels.get("payees"), Access::Off);

        levels.set("tags", Access::Off);
        assert_eq!(levels, AccessLevels::default());
    }

    #[test]
    fn a_names_key_is_trimmed_and_case_folded_beyond_ascii() {
        assert_eq!(name_key(" Claude Code "), name_key("claude code"));
        assert_eq!(name_key("Ölbot"), "ölbot");
        assert_ne!(name_key("Claude Code"), name_key("ClaudeCode"));
    }

    #[test]
    fn a_name_is_one_trimmed_line_and_blank_is_refused() {
        assert_eq!(kept_name("  Claude\n Code "), Ok("Claude Code".into()));
        assert_eq!(kept_name(" \n\t"), Err(crate::Error::NameRequired));
    }

    #[test]
    fn a_loose_file_names_the_chmods_that_fix_it() {
        let refused = |file, folder| RefusedFile {
            path: PathBuf::from("/home/me/.config/personal-ledger/personal-ledger.conf"),
            refusal: Refusal::NotRestricted { file, folder },
        };
        assert_eq!(
            refused(true, true).fixes(),
            [
                "chmod 600 /home/me/.config/personal-ledger/personal-ledger.conf",
                "chmod 700 /home/me/.config/personal-ledger"
            ]
        );
        assert_eq!(
            refused(false, true).fixes(),
            ["chmod 700 /home/me/.config/personal-ledger"]
        );
        let garbled = RefusedFile {
            refusal: Refusal::Garbled { line: 3 },
            ..refused(true, true)
        };
        assert_eq!(garbled.fixes(), Vec::<String>::new());
    }
}
