//! Approving an Assistant's change (ADR-0073). An Assistant on Ask each time has each write tool
//! call answered first with `input_required`: one form elicitation with no fields, naming the
//! change and the open Ledger, which its host shows the person as Approve or Decline, and a
//! `requestState` its retry echoes with the answer. The server keeps no request open and no
//! queue: everything the retry needs is in the state.
//!
//! The state is HMAC-signed with a key made each time the server starts and kept only in memory,
//! so a restart voids every open approval. The signature binds it to the Assistant, the tool and
//! a SHA-256 of the arguments; the signed payload holds the Ledger's path and a nonce. It expires
//! after [`APPROVAL_TTL`], and a nonce once spent is remembered until then, so it is single-use.
//! Every state that won't open (forged, tampered with, another call's, expired) is answered alike,
//! as `rmcp`'s codec asks, with the spent ones.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use lib_assistant::{AssistantId, approval_question};
use lib_viper::assistant::ToolFailure;
use rand::RngCore as _;
use rmcp::model::{
    ClientCapabilities, ElicitRequest, ElicitRequestParams, ElicitResult, ElicitationAction,
    ElicitationSchema, InputRequest, InputRequiredResult, InputResponses, ProtocolVersion,
    RequestStateCodec, SealOptions,
};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

/// How long an approval asked for stays good (ADR-0073).
pub(crate) const APPROVAL_TTL: Duration = Duration::from_secs(10 * 60);

/// The key the approval's form is asked for and answered under.
const APPROVE: &str = "approve";

/// The signing key and the nonces spent while it signs.
pub(crate) struct Approvals {
    codec: RwLock<RequestStateCodec>,
    spent: Mutex<HashMap<String, Instant>>,
    ttl: Duration,
}

/// What a retry's approval allows: the change, or nothing and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    Approved,
    Refused(ToolFailure),
}

/// A retry's approval as its request carries it.
pub(crate) struct Retry<'r> {
    pub(crate) state: &'r str,
    pub(crate) responses: Option<&'r InputResponses>,
}

impl Approvals {
    /// Approvals lasting `ttl`, signed with a fresh key.
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            codec: RwLock::new(fresh_codec()),
            spent: Mutex::default(),
            ttl,
        }
    }

    pub(crate) fn ttl(&self) -> Duration {
        self.ttl
    }

    /// A fresh key, made as the server starts: every approval signed before is void, so the nonces
    /// spent under it needn't be remembered.
    pub(crate) fn rekey(&self) {
        *self.codec.write().unwrap_or_else(PoisonError::into_inner) = fresh_codec();
        self.spent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The `input_required` answer to a first call: the approval's form and its signed state.
    pub(crate) fn ask(
        &self,
        assistant: AssistantId,
        tool: &str,
        arguments: &Value,
        ledger: &Path,
    ) -> InputRequiredResult {
        let binding = binding(assistant, tool, arguments);
        let payload = json!({
            "nonce": nonce(),
            "ledger": ledger.to_string_lossy(),
        });
        let state = self
            .codec
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .seal_with(
                payload.to_string().as_bytes(),
                &SealOptions::new()
                    .associated_data(binding.as_bytes())
                    .ttl(self.ttl),
            );
        let ledger_name = ledger
            .file_name()
            .map_or_else(|| ledger.to_string_lossy(), |name| name.to_string_lossy());
        let form = ElicitRequest::new(ElicitRequestParams::FormElicitationParams {
            meta: None,
            message: approval_question(tool, &arguments.to_string(), &ledger_name),
            requested_schema: ElicitationSchema::new(BTreeMap::new()),
        });
        InputRequiredResult::new(
            Some(BTreeMap::from([(
                APPROVE.to_owned(),
                InputRequest::Elicitation(form),
            )])),
            Some(state),
        )
    }

    /// Whether a retry is approved for this call against `ledger`, the Ledger open now. Opening the
    /// state spends it, whatever the answer. Refused as [`ToolFailure::ApprovalExpired`] for a
    /// state that won't open or was spent, [`ToolFailure::LedgerChanged`] for one asked for with
    /// another Ledger open, and [`ToolFailure::Declined`] unless the person approved.
    pub(crate) fn check(
        &self,
        assistant: AssistantId,
        tool: &str,
        arguments: &Value,
        ledger: &Path,
        retry: &Retry<'_>,
    ) -> Verdict {
        let binding = binding(assistant, tool, arguments);
        let opened = self
            .codec
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .open_json_with::<Value>(retry.state, binding.as_bytes());
        let payload = match opened {
            Ok(payload) => payload,
            Err(error) => {
                tracing::info!(%assistant, tool, %error, "Refused an Assistant's change: its approval won't open");
                return Verdict::Refused(ToolFailure::ApprovalExpired);
            }
        };
        let nonce = payload["nonce"].as_str().unwrap_or_default();
        if !self.spend(nonce) {
            tracing::info!(%assistant, tool, "Refused an Assistant's change: its approval was used");
            return Verdict::Refused(ToolFailure::ApprovalExpired);
        }
        if payload["ledger"].as_str() != Some(&*ledger.to_string_lossy()) {
            tracing::info!(%assistant, tool, "Refused an Assistant's change: approved for a Ledger not open");
            return Verdict::Refused(ToolFailure::LedgerChanged);
        }
        let approved = retry
            .responses
            .and_then(|responses| responses.get(APPROVE))
            .and_then(|answer| serde_json::from_value::<ElicitResult>(answer.clone()).ok())
            .is_some_and(|answer| answer.action == ElicitationAction::Accept);
        if approved {
            Verdict::Approved
        } else {
            tracing::info!(%assistant, tool, "An Assistant's change was declined");
            Verdict::Refused(ToolFailure::Declined)
        }
    }

    /// Marks `nonce` spent, returning whether it wasn't already. Spent nonces are kept until their
    /// state would have expired anyway, then forgotten.
    fn spend(&self, nonce: &str) -> bool {
        if nonce.is_empty() {
            return false;
        }
        let now = Instant::now();
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        spent.retain(|_, until| *until > now);
        spent.insert(nonce.to_owned(), now + self.ttl).is_none()
    }
}

/// Whether the host sending a request can show an approval: it speaks 2026-07-28 or later, where a
/// server answers `input_required`, and declares form elicitation (an `elicitation` with neither
/// mode named is form, as the protocol has it).
pub(crate) fn can_elicit(
    protocol: Option<&ProtocolVersion>,
    capabilities: Option<&ClientCapabilities>,
) -> bool {
    let current =
        protocol.is_some_and(|version| version.as_str() >= ProtocolVersion::V_2026_07_28.as_str());
    let form = capabilities
        .and_then(|capabilities| capabilities.elicitation.as_ref())
        .is_some_and(|elicitation| elicitation.form.is_some() || elicitation.url.is_none());
    current && form
}

/// What the state is signed against besides itself: the Assistant, the tool and the arguments'
/// SHA-256, so it can't be spent by another Assistant or on another change.
fn binding(assistant: AssistantId, tool: &str, arguments: &Value) -> String {
    let digest = Sha256::digest(arguments.to_string().as_bytes());
    let hash: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{assistant}\n{tool}\n{hash}")
}

/// A codec over 32 bytes from the OS random source, the minimum `rmcp` asks of a key.
fn fresh_codec() -> RequestStateCodec {
    let mut key = vec![0; RequestStateCodec::MIN_KEY_LENGTH];
    rand::rngs::OsRng.fill_bytes(&mut key);
    RequestStateCodec::new_unchecked(key)
}

fn nonce() -> String {
    let mut bytes = [0_u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
