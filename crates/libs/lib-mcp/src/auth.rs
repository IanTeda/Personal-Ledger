//! The bearer check (ADR-0067): a request names its Assistant by its token, which is hashed and
//! looked up among the Assistants the server was last handed. A request with no token, or one not
//! among them, is answered 401 and never reaches `rmcp`. Each Assistant holds a
//! `CancellationToken`, so Revoke ends its requests still in flight. A request that passes is
//! sent as its Assistant's use to the Client, which dates it (#1757, #1787), unless it only called
//! a device tool (ADR-0079).

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use lib_assistant::{DeviceAccess, ServedAssistant, TokenHash};
use tokio_util::sync::CancellationToken;

use crate::used::{LedgerUse, UseSender};

/// The Assistant a request passed the bearer check as, put in the request's extensions for the
/// tool handlers, which filter by its name's Assistant Permission in the Open Ledger (ADR-0076).
#[derive(Debug, Clone)]
pub(crate) struct Caller {
    /// The Assistant's name as last handed, which labels its changes (ADR-0075) and finds its
    /// Assistant Permission (ADR-0076).
    pub(crate) name: String,
    /// The hash the request's token matched, which an approval is bound to so a rotation voids it
    /// (ADR-0073).
    pub(crate) token_hash: TokenHash,
    /// Its device settings as last handed, which gate the device's tools (ADR-0079).
    pub(crate) device: DeviceAccess,
    revoked: CancellationToken,
}

#[cfg(test)]
impl Caller {
    /// The Assistant `name`, with device settings `device`, as a unit test calls as.
    pub(crate) fn named(name: &str, device: DeviceAccess) -> Self {
        Self {
            name: name.to_owned(),
            token_hash: TokenHash::of(name),
            device,
            revoked: CancellationToken::new(),
        }
    }
}

/// The Assistants served, by token hash, and the channel each one's use is sent to the Client on
/// (#1757, #1787).
#[derive(Debug)]
pub(crate) struct Assistants {
    served: RwLock<HashMap<TokenHash, Caller>>,
    uses: UseSender,
}

impl Assistants {
    /// None served yet, each use to come sent on `uses`.
    pub(crate) fn new(uses: UseSender) -> Self {
        Self {
            served: RwLock::default(),
            uses,
        }
    }

    /// Replaces the Assistants served. A hash no longer among them, as after a Revoke or a rotated
    /// token, is revoked: its requests in flight end at once. A hash kept keeps its requests, with its new access from the next one.
    pub(crate) fn set(&self, assistants: Vec<ServedAssistant>) {
        let mut served = self.served.write().unwrap_or_else(PoisonError::into_inner);
        let mut next = HashMap::with_capacity(assistants.len());
        for assistant in assistants {
            let revoked = served
                .remove(&assistant.token_hash)
                .map(|caller| caller.revoked)
                .unwrap_or_default();
            next.insert(
                assistant.token_hash.clone(),
                Caller {
                    name: assistant.name,
                    token_hash: assistant.token_hash,
                    device: assistant.device,
                    revoked,
                },
            );
        }
        for gone in served.values() {
            gone.revoked.cancel();
        }
        *served = next;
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
    let revoked = caller.revoked.clone();
    let name = caller.name.clone();
    let ledger_use = LedgerUse::default();
    request.extensions_mut().insert(caller);
    request.extensions_mut().insert(ledger_use.clone());
    let response = tokio::select! {
        response = next.run(request) => response,
        () = revoked.cancelled() => unauthorised(),
    };
    // Any request that passes is a use, but a device tool's call; the Client dates its Permission,
    // at most once a day (ADR-0076). Sent before the response leaves, so the Assistant never sees
    // an answer ahead of its use.
    if ledger_use.counts() {
        assistants.uses.used(&name);
    }
    response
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
