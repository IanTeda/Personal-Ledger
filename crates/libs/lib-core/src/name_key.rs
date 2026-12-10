//! The key a name is matched by: an AI Assistant's (ADR-0076), shared by the conf (`lib-config`)
//! and the Ledger (`lib-assistant`, `lib-database`), and a Custom Price Source's (`lib-prices`,
//! `lib-units`), so each pair can't drift.

/// The key an Assistant's or Custom Price Source's name is matched by, in the conf and in the
/// Ledger alike: the name trimmed, then lowercased by Unicode's rules, so " claude code " is
/// "Claude Code" and "ölbot" is "Ölbot".
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_names_key_is_trimmed_and_case_folded_beyond_ascii() {
        assert_eq!(name_key(" Claude Code "), name_key("claude code"));
        assert_eq!(name_key("Ölbot"), "ölbot");
        assert_eq!(name_key("  Claude Ä "), "claude ä");
        assert_ne!(name_key("Claude Code"), name_key("ClaudeCode"));
    }
}
