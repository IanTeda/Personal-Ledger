//! # Authorization code store
//!
//! Short-lived, single-use, process-local -- unlike the refresh token, an authorization
//! code only needs to survive the few seconds between the `/authorize` redirect and the
//! Client's `/token` exchange, so it lives in memory rather than the durable store
//! (ADR-0010).

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;

/// An issued-but-not-yet-redeemed authorization code and what it was issued for.
#[derive(Debug, Clone)]
pub struct AuthorizationCode {
    pub code_challenge: String,
    pub redirect_uri: String,
    pub sync_user_id: lib_core::RowID,
    pub expires_at: lib_core::Timestamp,
}

/// Codes are valid for 2 minutes -- long enough for a human to submit the login form,
/// short enough that a leaked-but-unused code is worthless almost immediately.
const CODE_TTL: std::time::Duration = std::time::Duration::from_secs(2 * 60);

/// The Sync Server's in-memory table of outstanding authorization codes.
#[derive(Debug, Default)]
pub struct CodeStore {
    codes: Mutex<HashMap<String, AuthorizationCode>>,
}

impl CodeStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mint a new authorization code for `sync_user_id` at `now`, recording the PKCE
    /// `code_challenge` and `redirect_uri` it was issued against.
    pub fn issue(
        &self,
        code_challenge: String,
        redirect_uri: String,
        sync_user_id: lib_core::RowID,
        now: lib_core::Timestamp,
    ) -> String {
        let mut bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        let code = URL_SAFE_NO_PAD.encode(bytes);

        let entry = AuthorizationCode {
            code_challenge,
            redirect_uri,
            sync_user_id,
            expires_at: now + CODE_TTL,
        };

        self.codes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(code.clone(), entry);

        code
    }

    /// Consume a code at `now` -- single-use: it's removed whether or not it was found or has
    /// expired, so a second attempt with the same code always fails.
    pub fn redeem(&self, code: &str, now: lib_core::Timestamp) -> Option<AuthorizationCode> {
        let entry = self
            .codes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(code)?;

        if entry.expires_at < now {
            return None;
        }

        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> lib_core::Timestamp {
        lib_core::Timestamp::at(
            lib_core::Date::ymd(2026, 6, 1),
            lib_core::TimeOfDay::MIDNIGHT,
        )
    }

    #[test]
    fn issue_then_redeem_returns_the_recorded_entry() {
        let store = CodeStore::new();
        let sync_user_id = lib_core::RowID::new();

        let code = store.issue(
            "challenge".to_string(),
            "http://127.0.0.1:1234/callback".to_string(),
            sync_user_id,
            now(),
        );
        let entry = store.redeem(&code, now()).unwrap();

        assert_eq!(entry.code_challenge, "challenge");
        assert_eq!(entry.sync_user_id, sync_user_id);
    }

    #[test]
    fn redeem_is_single_use() {
        let store = CodeStore::new();
        let code = store.issue(
            "challenge".to_string(),
            "http://127.0.0.1:1234/callback".to_string(),
            lib_core::RowID::new(),
            now(),
        );

        assert!(store.redeem(&code, now()).is_some());
        assert!(store.redeem(&code, now()).is_none());
    }

    #[test]
    fn redeem_rejects_an_unknown_code() {
        let store = CodeStore::new();
        assert!(store.redeem("never-issued", now()).is_none());
    }

    #[test]
    fn redeem_rejects_an_expired_code() {
        let store = CodeStore::new();
        let sync_user_id = lib_core::RowID::new();

        // Insert directly with an already-past expiry, bypassing the normal 2-minute TTL.
        let code = "expired-code".to_string();
        store.codes.lock().unwrap().insert(
            code.clone(),
            AuthorizationCode {
                code_challenge: "challenge".to_string(),
                redirect_uri: "http://127.0.0.1:1234/callback".to_string(),
                sync_user_id,
                expires_at: lib_core::Timestamp::at(
                    lib_core::Date::ymd(2026, 1, 1),
                    lib_core::TimeOfDay::MIDNIGHT,
                ),
            },
        );

        assert!(store.redeem(&code, now()).is_none());
    }

    #[test]
    fn redeem_rejects_a_code_past_its_ttl_on_the_callers_clock() {
        let store = CodeStore::new();
        let code = store.issue(
            "challenge".to_string(),
            "http://127.0.0.1:1234/callback".to_string(),
            lib_core::RowID::new(),
            now(),
        );

        assert!(
            store
                .redeem(&code, now() + CODE_TTL + std::time::Duration::from_secs(1))
                .is_none()
        );
    }
}
