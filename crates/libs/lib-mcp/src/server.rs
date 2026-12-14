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
use lib_assistant::{AssistantServer, PermissionReader, Reason, ServedAssistant, ServerStatus};
use lib_viper::assistant::{AssistantToolbox, DeviceToolbox};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::approval::{APPROVAL_TTL, Approvals};
use crate::auth::{Assistants, bearer};
use crate::handler::{Handler, SLOT_WAIT, SNAPSHOT_SLOTS, Tools};
use crate::used::UseSender;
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

/// The waits a test shortens through the `with_` builders.
struct Timings {
    slot_wait: Duration,
    write_wait: Duration,
    approval_ttl: Duration,
}

/// The status, and while On the token that stops it.
struct Running {
    status: ServerStatus,
    stop: Option<CancellationToken>,
}

impl McpServer {
    /// A server, Off, serving `toolbox`'s tools on `runtime` once started to each Assistant as
    /// its Assistant Permission, read through `permissions` on each request, allows (ADR-0076),
    /// and `device`'s as its device settings allow (ADR-0079), sending each write tool's call on
    /// `writes` (ADR-0074) and each Assistant's use on `uses` (#1787) to the Client's main thread.
    pub fn new(
        toolbox: Arc<dyn AssistantToolbox>,
        device: Option<Arc<dyn DeviceToolbox>>,
        permissions: Arc<dyn PermissionReader>,
        runtime: Handle,
        writes: WriteSender,
        uses: UseSender,
    ) -> Self {
        Self {
            runtime,
            assistants: Arc::new(Assistants::new(uses)),
            tools: Arc::new(Tools {
                toolbox,
                device,
                permissions,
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
    pub fn with_slot_wait(self, wait: Duration) -> Self {
        self.retimed(|timings| timings.slot_wait = wait)
    }

    /// The same server with a write waiting `wait` for the Client's answer rather than thirty
    /// seconds, so a test of the timeout needn't wait the full time. Not a setting (ADR-0074).
    pub fn with_write_wait(self, wait: Duration) -> Self {
        self.retimed(|timings| timings.write_wait = wait)
    }

    /// The same server with an approval expiring after `ttl` rather than ten minutes, so a test of
    /// the expiry needn't wait the full time. Not a setting (ADR-0073).
    pub fn with_approval_ttl(self, ttl: Duration) -> Self {
        self.retimed(|timings| timings.approval_ttl = ttl)
    }

    /// The same server with the waits `change` sets, for a `with_` builder run before it starts.
    fn retimed(mut self, change: impl FnOnce(&mut Timings)) -> Self {
        let mut timings = Timings {
            slot_wait: self.tools.slot_wait,
            write_wait: self.tools.write_wait,
            approval_ttl: self.tools.approvals.ttl(),
        };
        change(&mut timings);
        self.tools = Arc::new(Tools {
            toolbox: Arc::clone(&self.tools.toolbox),
            device: self.tools.device.clone(),
            permissions: Arc::clone(&self.tools.permissions),
            ledger: RwLock::new(None),
            slots: Arc::clone(&self.tools.slots),
            slot_wait: timings.slot_wait,
            writes: self.tools.writes.clone(),
            write_wait: timings.write_wait,
            approvals: Approvals::new(timings.approval_ttl),
        });
        self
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
        match self.bind(port) {
            Ok(listener) => self.run(listener, port),
            Err(error) => ServerStatus::NotRunning(refused(port, &error)),
        }
    }

    /// Serves on `listener`, bound for `port`, from now on: the status is On.
    fn run(&self, listener: tokio::net::TcpListener, port: u16) -> ServerStatus {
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

/// Why `port` couldn't be bound, logging it.
fn refused(port: u16, error: &Error) -> Reason {
    let Error::Bind(error) = error;
    tracing::warn!(port, %error, "The MCP server couldn't bind its port");
    match error.kind() {
        io::ErrorKind::AddrInUse => Reason::AddrInUse,
        _ => Reason::BindFailed,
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

    /// Binds the new port while the old still serves, then stops the old one, so a port in use
    /// never leaves the server down.
    fn move_to(&self, port: u16) -> lib_assistant::Result<()> {
        let ServerStatus::On { port: from } = self.status() else {
            return Ok(());
        };
        let listener = self
            .bind(port)
            .map_err(|error| lib_assistant::Error::PortTaken {
                port,
                reason: refused(port, &error),
            })?;
        let old = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stop
            .take();
        if let Some(old) = old {
            old.cancel();
        }
        self.run(listener, port);
        tracing::info!(from, port, "The MCP server moved");
        Ok(())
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

    fn set_ledger(&self, ledger: Option<PathBuf>) {
        *self
            .tools
            .ledger
            .write()
            .unwrap_or_else(PoisonError::into_inner) = ledger;
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop();
    }
}
