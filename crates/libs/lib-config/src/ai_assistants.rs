//! # The `[AI-Assistants]` section
//!
//! The Assistants' MCP server (ADR-0068): `enabled`, which Settings › AI assistants' switch
//! writes, and `port`, which its Change port writes, warning that every Assistant's own
//! configuration holds the URL too. The Assistants themselves are `[AI-Assistant-<slug>]` sections
//! (`crate::assistant_sections`), not here.

/// The port the server binds on `127.0.0.1` unless the file says otherwise (ADR-0034).
pub const DEFAULT_PORT: u16 = 7421;

/// Configuration for the `[AI-Assistants]` section.
#[derive(Debug, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct AiAssistantsConfig {
    /// Whether the server runs, off until switched on.
    pub enabled: bool,
    pub port: u16,
}

impl Default for AiAssistantsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
        }
    }
}

impl AiAssistantsConfig {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The defaults seeded into a layered configuration builder.
    pub fn default_config_values() -> Vec<(&'static str, String)> {
        vec![
            ("ai_assistants.enabled", "false".to_string()),
            ("ai_assistants.port", DEFAULT_PORT.to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_off_on_port_7421_until_the_file_says_otherwise() {
        let section = crate::ledger::parsed_for_test("", &[]).ai_assistants_config();
        assert_eq!(section, AiAssistantsConfig::default());
        assert!(!section.enabled());
        assert_eq!(section.port(), 7421);
    }

    #[test]
    fn the_section_reads_its_keys_and_an_environment_variable_outranks_it() {
        let section = crate::ledger::parsed_for_test(
            "[AI-Assistants]\nenabled = true\nport = 7500\n",
            &[("PERSONAL_LEDGER_AI_ASSISTANTS__PORT", "7600")],
        )
        .ai_assistants_config();
        assert!(section.enabled());
        assert_eq!(section.port(), 7600);
    }
}
