//! The bearer check (ADR-0067): a request names its Assistant by its token, which is hashed and
//! looked up among the Assistants the server was last handed. A request with no token, or one not
//! among them, is answered 401 and never reaches `rmcp`. Each Assistant holds a
//! `CancellationToken`, so Revoke ends its requests still in flight. A request that passes is
//! noted as its Assistant's use, which the Client takes and dates (#1757).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use lib_assistant::{AccessLevels, Approval, AssistantId, ServedAssistant, TokenHash};
use tokio_util::sync::CancellationToken;

/// The Assistant a request passed the bearer check as, put in the request's extensions for the
/// tool handlers to filter by.
#[derive(Debug, Clone)]
pub(crate) struct Caller {
    pub(crate) id: AssistantId,
    /// The Assistant's name as last handed, which labels its changes (ADR-0075).
    pub(crate) name: String,
    pub(crate) access: AccessLevels,
    /// Whether each write is approved first (ADR-0073).
    pub(crate) approve: Approval,
    revoked: CancellationToken,
}

/// The Assistants served, by token hash, and those a request has passed as since the Client last
/// took them (#1757).
#[derive(Debug, Default)]
pub(crate) struct Assistants {
    served: RwLock<HashMap<TokenHash, Caller>>,
    used: Mutex<Vec<AssistantId>>,
}

impl Assistants {
    /// Replaces the Assistants served. A hash no longer among them is revoked: its requests in
    /// flight end at once. A hash kept keeps its requests, with its new access from the next one.
    pub(crate) fn set(&self, assistants: Vec<ServedAssistant>) {
        let mut served = self.served.write().unwrap_or_else(PoisonError::into_inner);
        let mut next = HashMap::with_capacity(assistants.len());
        for assistant in assistants {
            let revoked = served
                .remove(&assistant.token_hash)
                .map(|caller| caller.revoked)
                .unwrap_or_default();
            next.insert(
                assistant.token_hash,
                Caller {
                    id: assistant.id,
                    name: assistant.name,
                    access: assistant.access,
                    approve: assistant.approve,
                    revoked,
                },
            );
        }
        for gone in served.values() {
            gone.revoked.cancel();
        }
        *served = next;
    }

    /// Each Assistant a request has passed as since the last call, once each.
    pub(crate) fn take_uses(&self) -> Vec<AssistantId> {
        std::mem::take(&mut *self.used.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn used(&self, id: AssistantId) {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        if !used.contains(&id) {
            used.push(id);
        }
    }

    fn find(&self, hash: &TokenHash) -> Option<Caller> {
        self.served
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(hash)
            .cloned()
    }
}

/// Lets a request through as its Assistant, or answers 401.
pub(crate) async fn bearer(
    State(assistants): State<Arc<Assistants>>,
    mut request: Request,
    next: Next,
) -> Response {
    let caller = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|token| assistants.find(&TokenHash::of(token.trim())));
    let Some(caller) = caller else {
        tracing::warn!("Refused an MCP request with no token or one no Assistant holds");
        return unauthorised();
    };
    // Any request that passes is a use; the Client dates it, at most once a day (#1743).
    assistants.used(caller.id);
    let revoked = caller.revoked.clone();
    request.extensions_mut().insert(caller);
    tokio::select! {
        response = next.run(request) => response,
        () = revoked.cancelled() => unauthorised(),
    }
}

/// A bare 401, which an Assistant configured with a token shows as a failed connection rather
/// than starting OAuth (the transport research, #1736).
fn unauthorised() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer error=\"invalid_token\""),
        )],
    )
        .into_response()
}
