//! Configuration loading and validation errors.

use config::ConfigError as ConfigLibError;

/// Result alias for this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors produced while loading or validating configuration.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// A `config`-crate error: file not found, invalid syntax, or a parse failure.
    #[error("Configuration parsing error: {0}")]
    Parsing(#[from] ConfigLibError),

    /// A validation failure with a descriptive message.
    #[error("Invalid configuration: {0}")]
    Validation(String),

    /// An invalid socket address string.
    #[error("Invalid server address: {0}")]
    InvalidServerAddress(#[from] std::net::AddrParseError),

    /// A `locale` setting that isn't a well-formed BCP-47 language tag.
    #[error("Invalid locale {value:?}: expected a BCP-47 language tag such as \"en-GB\"")]
    InvalidLocale {
        /// The rejected value, as given.
        value: String,
    },

    /// A configuration file Settings writes couldn't be read or written.
    #[error("Could not write configuration file {path:?}: {source}")]
    Write {
        /// The file written.
        path: std::path::PathBuf,
        /// Why it failed.
        source: std::io::Error,
    },

    /// The user's file already holds an Assistant section of that name (ADR-0076).
    #[error("the configuration file already holds an assistant of that name")]
    AssistantNameInUse,

    /// A configuration file's Assistants weren't read (ADR-0076): it costs only its Assistants,
    /// and the reading reports it as a refused file rather than raising it.
    #[error("the configuration file's assistants weren't read: {0:?}")]
    AssistantFileRefused(crate::ConfRefusalKind),

    /// The user's file holds no Assistant section of that name.
    #[error("the configuration file holds no assistant of that name")]
    NoSuchAssistant,

    /// The user's file already holds that Price Source (ADR-0043).
    #[error("the configuration file already holds that price source")]
    PriceSourceInUse,

    /// The user's file holds no section for that Price Source.
    #[error("the configuration file holds no such price source")]
    NoSuchPriceSource,

    /// Two commands are bound to the same key, leaving one unreachable.
    #[error("Invalid key binding config: {0}")]
    InvalidKeyBindingConfig(String),
}

impl From<crate::ConfRefusalKind> for Error {
    fn from(kind: crate::ConfRefusalKind) -> Self {
        Self::AssistantFileRefused(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use std::net::SocketAddr;

    #[test]
    fn validation_variant_formats_as_expected() {
        let err = Error::Validation("missing field x".into());
        assert_eq!(err.to_string(), "Invalid configuration: missing field x");
    }

    #[test]
    fn invalid_server_address_variant_formats_as_expected() {
        // produce an AddrParseError from an intentionally invalid socket addr
        let parse_err = "not_an_ip:80".parse::<SocketAddr>().unwrap_err();
        let err = Error::InvalidServerAddress(parse_err);
        let s = err.to_string();
        assert!(s.starts_with("Invalid server address:"));
    }

    #[test]
    fn parsing_variant_wraps_config_error() {
        // Create a temporary file with invalid JSON to provoke a parse error
        let mut path = std::env::temp_dir();
        path.push("plb_invalid_config.json");
        let mut f = File::create(&path).expect("create temp file");
        // invalid JSON
        write!(f, "not a json").expect("write invalid content");

        let builder = config::Config::builder()
            .add_source(config::File::from(path).format(config::FileFormat::Json));

        let cfg_err = builder.build().expect_err("expected config build to fail");
        let err = Error::Parsing(cfg_err);
        let s = err.to_string();
        assert!(s.starts_with("Configuration parsing error:"));
    }
}
