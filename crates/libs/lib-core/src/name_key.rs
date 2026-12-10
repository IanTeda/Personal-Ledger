//! The key a name is matched by: an AI Assistant's (ADR-0076), shared by the conf (`lib-config`)
//! and the Ledger (`lib-assistant`, `lib-database`), and a Custom Price Source's (`lib-prices`,
//! `lib-units`), so each pair can't drift.

/// The key an Assistant's or Custom Price Source's name is matched by, in the conf and in the
/// Ledger alike: the name trimmed, then lowercased by Unicode's rules, so " claude code " is
/// "Claude Code" and "ölbot" is "Ölbot".
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Whether two names have the same key. Matched once per source per Unit, so an ASCII pair, the
/// usual name, compares without allocating: for ASCII, `eq_ignore_ascii_case` on the trimmed
/// names is exactly `to_lowercase` equality, so it agrees with `name_key`.
pub fn same_name(a: &str, b: &str) -> bool {
    let (ta, tb) = (a.trim(), b.trim());
    if ta.is_ascii() && tb.is_ascii() {
        ta.eq_ignore_ascii_case(tb)
    } else {
        name_key(a) == name_key(b)
    }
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

    #[test]
    fn same_name_agrees_with_comparing_keys() {
        for (a, b) in [
            (" Broker ", "broker"),
            ("Ölbot", "ölbot"),
            ("Broker", "Brokers"),
        ] {
            assert_eq!(
                same_name(a, b),
                name_key(a) == name_key(b),
                "{a:?} vs {b:?}"
            );
        }
        assert!(same_name(" Broker ", "broker"));
        assert!(same_name("Ölbot", "ölbot"));
        assert!(!same_name("Broker", "Brokers"));
    }
}
