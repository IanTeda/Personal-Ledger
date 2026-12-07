//! The server's lifecycle (ADR-0068): Off until started, then On at `127.0.0.1:<port>` or Not
//! running with why; no retry. Stopping cancels the server's `CancellationToken` and gives
//! in-flight responses about a second. The bin tells it which Ledger is open, or none, on each open
//! or close; `lib-assistant` tells it everything else through [`AssistantServer`].

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use axum::Router;
use axum::middleware;
use lib_assistant::{AssistantId, AssistantServer, Reason, ServedAssistant, ServerStatus};
use lib_viper::assistant::AssistantToolbox;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::approval::{APPROVAL_TTL, Approvals};
use crate::auth::{Assistants, bearer};
use crate::handler::{Handler, SLOT_WAIT, SNAPSHOT_SLOTS, Tools};
use crate::write::{WRITE_WAIT, WriteSender};
use crate::{Error, Result};

/// The largest request body served; a larger one is answered 413 (#1767).
const MAX_BODY_BYTES: usize = 64 * 1024;

/// How long in-flight responses have once the server is stopped (ADR-0068).
const STOP_GRACE: Duration = Duration::from_secs(1);

/// The loopback MCP server. Cheap to share: the bin holds it beside `LedgerPorts` and hands it to
/// `lib-assistant` as its [`AssistantServer`].
pub struct McpServer {
    runtime: Handle,
    assistants: Arc<Assistants>,
    tools: Arc<Tools>,
    running: Mutex<Running>,
}

/// The status, and while On the token that stops it.
struct Running {
    status: ServerStatus,
    stop: Option<CancellationToken>,
}

impl McpServer {
    /// A server, Off, serving `toolbox`'s tools on `runtime` once started, sending each write
    /// tool's call on `writes` to the Client's main thread (ADR-0074).
    pub fn new(toolbox: Arc<dyn AssistantToolbox>, runtime: Handle, writes: WriteSender) -> Self {
        Self {
            runtime,
            assistants: Arc::default(),
            tools: Arc::new(Tools {
                toolbox,
                ledger: RwLock::new(None),
                slots: Arc::new(Semaphore::new(SNAPSHOT_SLOTS)),
                slot_wait: SLOT_WAIT,
                writes,
                write_wait: WRITE_WAIT,
                approvals: Approvals::new(APPROVAL_TTL),
            }),
            running: Mutex::new(Running {
                status: ServerStatus::Off,
                stop: None,
            }),
        }
    }

    /// The same server with a call waiting `wait` for a snapshot slot rather than ten seconds, so a
    /// test of the busy refusal needn't wait the full time. Not a setting (#1767).
    pub fn with_slot_wait(mut self, wait: Duration) -> Self {
        self.tools = Arc::new(Tools {
            toolbox: Arc::clone(&self.tools.toolbox),
            ledger: RwLock::new(None),
            slots: Arc::clone(&self.tools.slots),
            slot_wait: wait,
            writes: self.tools.writes.clone(),
            write_wait: self.tools.write_wait,
            approvals: Approvals::new(self.tools.approvals.ttl()),
        });
        self
    }

    /// The same server with a write waiting `wait` for the Client's answer rather than thirty
    /// seconds, so a test of the timeout needn't wait the full time. Not a setting (ADR-0074).
    pub fn with_write_wait(mut self, wait: Duration) -> Self {
        self.tools = Arc::new(Tools {
            toolbox: Arc::clone(&self.tools.toolbox),
            ledger: RwLock::new(None),
            slots: Arc::clone(&self.tools.slots),
            slot_wait: self.tools.slot_wait,
            writes: self.tools.writes.clone(),
            write_wait: wait,
            approvals: Approvals::new(self.tools.approvals.ttl()),
        });
        self
    }

    /// The same server with an approval expiring after `ttl` rather than ten minutes, so a test of
    /// the expiry needn't wait the full time. Not a setting (ADR-0073).
    pub fn with_approval_ttl(mut self, ttl: Duration) -> Self {
        self.tools = Arc::new(Tools {
            toolbox: Arc::clone(&self.tools.toolbox),
            ledger: RwLock::new(None),
            slots: Arc::clone(&self.tools.slots),
            slot_wait: self.tools.slot_wait,
            writes: self.tools.writes.clone(),
            write_wait: self.tools.write_wait,
            approvals: Approvals::new(ttl),
        });
        self
    }

    /// The Ledger file the Client has open, or none: every tool call from now reads it (ADR-0068).
    pub fn set_ledger(&self, ledger: Option<PathBuf>) {
        *self
            .tools
            .ledger
            .write()
            .unwrap_or_else(PoisonError::into_inner) = ledger;
    }

    fn router(&self, stop: &CancellationToken) -> Router {
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .enforce_origin_validation()
            .with_max_request_body_bytes(MAX_BODY_BYTES)
            .with_cancellation_token(stop.child_token());
        let tools = Arc::clone(&self.tools);
        let service = StreamableHttpService::new(
            move || Ok(Handler(Arc::clone(&tools))),
            Arc::new(NeverSessionManager::default()),
            config,
        );
        Router::new()
            .route_service("/mcp", service)
            .layer(middleware::from_fn_with_state(
                Arc::clone(&self.assistants),
                bearer,
            ))
    }

    /// Binds and starts serving, as [`AssistantServer::start`] reports.
    fn serve(&self, port: u16) -> ServerStatus {
        let listener = match self.bind(port) {
            Ok(listener) => listener,
            Err(Error::Bind(error)) => {
                let reason = match error.kind() {
                    io::ErrorKind::AddrInUse => Reason::AddrInUse,
                    _ => Reason::BindFailed,
                };
                tracing::warn!(port, %error, "The MCP server couldn't bind its port");
                return ServerStatus::NotRunning(reason);
            }
        };
        let port = listener.local_addr().map_or(port, |address| address.port());
        // Each start signs with a key of its own, so a restart voids every open approval.
        self.tools.approvals.rekey();
        let stop = CancellationToken::new();
        let router = self.router(&stop);
        let stopped = stop.clone();
        self.runtime.spawn(async move {
            let serving = axum::serve(listener, router)
                .with_graceful_shutdown(stopped.clone().cancelled_owned())
                .into_future();
            let grace = async {
                stopped.cancelled().await;
                tokio::time::sleep(STOP_GRACE).await;
            };
            tokio::select! {
                served = serving => if let Err(error) = served {
                    tracing::error!(%error, "The MCP server stopped serving");
                },
                () = grace => {}
            }
        });
        tracing::info!(port, "The MCP server is serving");
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Running {
            status: ServerStatus::On { port },
            stop: Some(stop),
        };
        ServerStatus::On { port }
    }

    /// Binds `127.0.0.1:port` there and then, so a port in use is known before `start` returns.
    fn bind(&self, port: u16) -> Result<tokio::net::TcpListener> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        listener.set_nonblocking(true)?;
        let _entered = self.runtime.enter();
        Ok(tokio::net::TcpListener::from_std(listener)?)
    }
}

impl AssistantServer for McpServer {
    fn start(&self, port: u16) -> ServerStatus {
        if let ServerStatus::On { .. } = self.status() {
            return self.status();
        }
        let status = self.serve(port);
        if let ServerStatus::NotRunning(_) = status {
            self.running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .status = status;
        }
        status
    }

    fn stop(&self) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(stop) = running.stop.take() {
            stop.cancel();
            tracing::info!("The MCP server stopped");
        }
        running.status = ServerStatus::Off;
    }

    fn status(&self) -> ServerStatus {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status
    }

    fn set_assistants(&self, assistants: Vec<ServedAssistant>) {
        self.assistants.set(assistants);
    }

    fn take_uses(&self) -> Vec<AssistantId> {
        self.assistants.take_uses()
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop();
    }
}
