//! The MCP server end to end (ADR-0071, testing layer 4): a real listener on port 0, driven by
//! JSON-RPC posts over `reqwest` as an Assistant makes them, over a fake [`AssistantToolbox`], with
//! no `lib-database` and no Ledger file. Each Assistant's levels and Approve changes are its
//! Assistant Permission, which the fake reads from memory on each request as `lib-database` reads
//! the Open Ledger (ADR-0076). A write tool's call goes over the write channel to a test
//! thread standing in for the Client's main thread (ADR-0074). An Assistant on Ask each time has
//! each write approved first through a form elicitation and a signed `requestState` (ADR-0073),
//! posted as a 2026-07-28 client does. The device's tools come from a fake [`DeviceToolbox`] and
//! are gated by each Assistant's Log Access (ADR-0079). It follows `bin-sync-server`'s
//! `auth_flow.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lib_assistant::{
    Access, AccessLevels, Approval, AssistantPermission, AssistantServer, DeviceAccess,
    PermissionReader, Reason, ServedAssistant, ServerStatus, TokenHash, name_key,
    no_permission_message, tool_failure_message,
};
use lib_mcp::{McpServer, UseSender, WriteCalls, use_channel, write_channel};
use lib_viper::assistant::{
    AssistantToolbox, DeviceToolbox, ToolAccess, ToolAnnotations, ToolCall, ToolDescriptor,
    ToolFailure,
};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::sync::Notify;

const READER: &str = "plk_reader";
/// At Read & write on Don't ask.
const WRITER: &str = "plk_writer";
/// At Read & write on Ask each time.
const ASKER: &str = "plk_asker";
/// Another at Read & write on Ask each time.
const OTHER_ASKER: &str = "plk_other_asker";
/// Served, but with no Assistant Permission in the Open Ledger.
const STRANGER: &str = "plk_stranger";
/// At Read on the Tags, with Log Access.
const LOGGER: &str = "plk_logger";
/// With Log Access, but with no Assistant Permission in the Open Ledger.
const LOGGING_STRANGER: &str = "plk_logging_stranger";

/// Tags' `list_tags` and `hold` (which blocks until released), and the write tools `retag`, which
/// the test thread answering writes doesn't know, `add_tag` and `edit_tag`, Payees' `list_payees`
/// and `edit_payee`, and Categories' `add_category`. A write's dry run words its question as the
/// tool's Message does, over a Ledger whose one Payee is `Woolies`, whose one Tag is `gift` and
/// whose Food has a `Groceries` already.
#[derive(Clone, Default)]
struct FakeToolbox(Arc<Held>);

/// How many `hold` calls are in, what lets them out, and the Open Ledger's Assistant Permissions
/// by name key, which a test changes between requests.
#[derive(Default)]
struct Held {
    holding: AtomicUsize,
    release: Notify,
    permissions: Mutex<HashMap<String, AssistantPermission>>,
}

impl Held {
    /// Gives `permission` to its name in the Open Ledger, replacing any it had.
    fn permit(&self, permission: AssistantPermission) {
        self.permissions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name_key(&permission.name), permission);
    }

    /// Takes the Permission of the Assistant named `name` away.
    fn deny(&self, name: &str) {
        self.permissions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&name_key(name));
    }
}

/// The Open Ledger's Permissions, read afresh on each request as `lib-database` reads them.
impl PermissionReader for FakeToolbox {
    fn permission(&self, name: &str, _ledger: &Path) -> ToolCall<Option<AssistantPermission>> {
        let permission = self
            .permissions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&name_key(name))
            .cloned();
        ToolCall::new(async move { Ok(permission) })
    }
}

impl std::ops::Deref for FakeToolbox {
    type Target = Held;

    fn deref(&self) -> &Held {
        &self.0
    }
}

fn descriptor(name: &'static str, domain: &'static str, access: ToolAccess) -> ToolDescriptor {
    ToolDescriptor {
        name,
        description: "A fake tool.",
        domain,
        access,
        input_schema: json!({ "type": "object" }),
        output_schema: json!({ "type": "object" }),
        annotations: match access {
            ToolAccess::Read => ToolAnnotations::READ,
            ToolAccess::Write => ToolAnnotations {
                read_only: false,
                destructive: Some(false),
                idempotent: None,
                open_world: Some(false),
            },
        },
    }
}

impl AssistantToolbox for FakeToolbox {
    fn tools(&self) -> Arc<[ToolDescriptor]> {
        Arc::new([
            descriptor("list_tags", "tags", ToolAccess::Read),
            descriptor("hold", "tags", ToolAccess::Read),
            descriptor("retag", "tags", ToolAccess::Write),
            descriptor("add_tag", "tags", ToolAccess::Write),
            descriptor("edit_tag", "tags", ToolAccess::Write),
            descriptor("list_payees", "payees", ToolAccess::Read),
            descriptor("edit_payee", "payees", ToolAccess::Write),
            descriptor("add_category", "categories", ToolAccess::Write),
        ])
    }

    fn preview(
        &self,
        name: &str,
        arguments: Value,
        ledger: &Path,
        _assistant: &str,
    ) -> ToolCall<Option<String>> {
        let name = name.to_owned();
        let ledger = ledger
            .file_name()
            .expect("a Ledger file")
            .to_string_lossy()
            .into_owned();
        ToolCall::new(async move {
            let named = arguments["name"].as_str().unwrap_or_default().to_owned();
            match name.as_str() {
                "add_tag" => Ok(Some(format!("Add Tag {named} in {ledger}?"))),
                "edit_tag" if named == "gift" => Ok(None),
                "edit_payee" => Ok(Some(format!(
                    "Rename Payee Woolies to {named} in {ledger}?"
                ))),
                "add_category" if named == "Groceries" => {
                    Err(ToolFailure::Refused("Groceries already exists".into()))
                }
                _ => Err(ToolFailure::UnknownTool),
            }
        })
    }

    fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> ToolCall {
        let toolbox = self.clone();
        let name = name.to_owned();
        let ledger = ledger.map(Path::to_path_buf);
        ToolCall::new(async move {
            let ledger = ledger.ok_or(ToolFailure::NoLedgerOpen)?;
            match name.as_str() {
                "list_tags" => Ok(json!({
                    "ledger": ledger.display().to_string(),
                    "arguments": arguments,
                    "tags": [{ "name": "gift" }],
                })),
                "hold" => {
                    let released = toolbox.release.notified();
                    toolbox.holding.fetch_add(1, Ordering::SeqCst);
                    released.await;
                    Ok(json!({ "held": true }))
                }
                _ => Err(ToolFailure::UnknownTool),
            }
        })
    }
}

fn served(id: u32, token: &str) -> ServedAssistant {
    ServedAssistant {
        name: format!("Assistant {id}"),
        token_hash: TokenHash::of(token),
        device: DeviceAccess::default(),
    }
}

/// As [`served`], with Log Access.
fn served_logging(id: u32, token: &str) -> ServedAssistant {
    ServedAssistant {
        device: DeviceAccess { log_access: true },
        ..served(id, token)
    }
}

/// The device's `read_log`, which echoes its arguments, and a tool of a device setting no
/// Assistant has. Neither reads a Ledger.
struct FakeDevice;

impl DeviceToolbox for FakeDevice {
    fn tools(&self) -> Arc<[ToolDescriptor]> {
        Arc::new([
            descriptor("read_log", "logs", ToolAccess::Read),
            descriptor("read_screen", "screen", ToolAccess::Read),
        ])
    }

    fn call(&self, name: &str, arguments: Value) -> ToolCall {
        let name = name.to_owned();
        ToolCall::new(async move {
            match name.as_str() {
                "read_log" => Ok(json!({ "entries": [], "arguments": arguments })),
                _ => Err(ToolFailure::UnknownTool),
            }
        })
    }
}

/// The Permission of the Assistant `id` serves as, at `tags` on the Tags.
fn permission(id: u32, tags: Access, approve: Approval) -> AssistantPermission {
    AssistantPermission {
        levels: [("tags", tags)].into_iter().collect::<AccessLevels>(),
        approve,
        ..AssistantPermission::new(&format!("Assistant {id}"))
    }
}

/// As [`permission`], at Read & write on the Tags, Payees and Categories.
fn permission_widely(id: u32, approve: Approval) -> AssistantPermission {
    AssistantPermission {
        levels: [
            ("tags", Access::ReadWrite),
            ("payees", Access::ReadWrite),
            ("categories", Access::ReadWrite),
        ]
        .into_iter()
        .collect::<AccessLevels>(),
        ..permission(id, Access::ReadWrite, approve)
    }
}

/// The Ledger the server is told is open.
const HOME: &str = "/ledgers/home.pldb";

/// A server On at a port of its own, serving a reader (Tags at Read), a writer (Tags at Read &
/// write, on Don't ask), two askers (Tags at Read & write, on Ask each time) and a stranger the
/// Ledger gives no Permission, with a Ledger open, and the channel its writes reach the Client's
/// main thread on.
fn serve_writing(
    toolbox: &FakeToolbox,
    slot_wait: Duration,
    write_wait: Duration,
) -> (McpServer, String, WriteCalls) {
    serve_approving(toolbox, slot_wait, write_wait, None)
}

/// As [`serve_writing`], an approval expiring after `approval_ttl` rather than ten minutes.
fn serve_approving(
    toolbox: &FakeToolbox,
    slot_wait: Duration,
    write_wait: Duration,
    approval_ttl: Option<Duration>,
) -> (McpServer, String, WriteCalls) {
    serve_using(
        toolbox,
        slot_wait,
        write_wait,
        approval_ttl,
        use_channel().0,
    )
}

/// As [`serve_approving`], each use sent on `uses`.
fn serve_using(
    toolbox: &FakeToolbox,
    slot_wait: Duration,
    write_wait: Duration,
    approval_ttl: Option<Duration>,
    uses: UseSender,
) -> (McpServer, String, WriteCalls) {
    let (writes, calls) = write_channel();
    let mut server = McpServer::new(
        Arc::new(toolbox.clone()),
        Some(Arc::new(FakeDevice)),
        Arc::new(toolbox.clone()),
        tokio::runtime::Handle::current(),
        writes,
        uses,
    )
    .with_slot_wait(slot_wait)
    .with_write_wait(write_wait);
    if let Some(ttl) = approval_ttl {
        server = server.with_approval_ttl(ttl);
    }
    server.set_assistants(vec![
        served(1, READER),
        served(2, WRITER),
        served(3, ASKER),
        served(4, OTHER_ASKER),
        served(5, STRANGER),
        served_logging(6, LOGGER),
        served_logging(7, LOGGING_STRANGER),
    ]);
    toolbox.permit(permission(1, Access::Read, Approval::Ask));
    toolbox.permit(permission(6, Access::Read, Approval::Ask));
    toolbox.permit(permission(2, Access::ReadWrite, Approval::Auto));
    toolbox.permit(permission_widely(3, Approval::Ask));
    toolbox.permit(permission(4, Access::ReadWrite, Approval::Ask));
    server.set_ledger(Some(HOME.into()));
    let ServerStatus::On { port } = server.start(0) else {
        panic!("the server starts on a free port: {:?}", server.status());
    };
    assert_ne!(port, 0, "On reports the port bound");
    (server, format!("http://127.0.0.1:{port}/mcp"), calls)
}

/// As [`serve_writing`], its writes answered on a test thread with `HOME` open.
fn serve(toolbox: &FakeToolbox, slot_wait: Duration) -> (McpServer, String) {
    let (server, url, calls) = serve_writing(toolbox, slot_wait, Duration::from_secs(30));
    answer_on_a_thread(calls, HOME);
    (server, url)
}

/// Answers each write on a thread of its own, as the Client's main thread does, with the Ledger
/// file `open` open: `add_tag` echoes its name and Assistant back, `edit_tag` changes nothing, and
/// any other tool is unknown.
fn answer_on_a_thread(mut calls: WriteCalls, open: &'static str) {
    std::thread::spawn(move || {
        while let Some(call) = calls.blocking_recv() {
            call.answer(
                Some((Path::new(open), ())),
                |(), tool, arguments, assistant| match tool {
                    "add_tag" => Ok(json!({
                        "name": arguments["name"],
                        "assistant": assistant,
                        "changed": true,
                    })),
                    "edit_tag" => Ok(json!({
                        "name": arguments["name"],
                        "changed": false,
                    })),
                    _ => Err(ToolFailure::UnknownTool),
                },
            );
        }
    });
}

fn started() -> (FakeToolbox, McpServer, String) {
    let toolbox = FakeToolbox::default();
    let (server, url) = serve(&toolbox, Duration::from_secs(10));
    (toolbox, server, url)
}

fn add_tag(name: &str) -> Value {
    request(
        "tools/call",
        json!({ "name": "add_tag", "arguments": { "name": name } }),
    )
}

fn request(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
}

fn call_tool(name: &str) -> Value {
    request("tools/call", json!({ "name": name, "arguments": {} }))
}

async fn post(url: &str, token: Option<&str>, body: &Value) -> reqwest::Response {
    let mut post = reqwest::Client::new()
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .json(body);
    // A 2026-07-28 client names its version, the method and the tool in headers as well as in the
    // body (SEP-2243).
    if let Some(version) =
        body["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str()
    {
        post = post
            .header("MCP-Protocol-Version", version)
            .header("Mcp-Method", body["method"].as_str().unwrap());
        if let Some(name) = body["params"]["name"].as_str() {
            post = post.header("Mcp-Name", name);
        }
    }
    if let Some(token) = token {
        post = post.bearer_auth(token);
    }
    post.send().await.expect("the server answers")
}

/// The JSON-RPC response to `body`, sent as `token`.
async fn rpc(url: &str, token: &str, body: &Value) -> Value {
    let response = post(url, Some(token), body).await;
    assert_eq!(response.status(), StatusCode::OK);
    response.json().await.expect("a JSON-RPC response")
}

fn listed(response: &Value) -> Vec<&str> {
    response["result"]["tools"]
        .as_array()
        .expect("a tool list")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_without_a_token_or_with_a_wrong_one_is_401() {
    let (_toolbox, _server, url) = started();
    let list = request("tools/list", json!({}));

    let none = post(&url, None, &list).await;
    let wrong = post(&url, Some("plk_wrong"), &list).await;

    assert_eq!(none.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_assistant_whose_request_passes_the_bearer_check_is_sent_once_as_a_use() {
    let toolbox = FakeToolbox::default();
    let (sender, mut uses) = use_channel();
    let (server, url, _calls) = serve_using(
        &toolbox,
        Duration::from_secs(10),
        Duration::from_secs(30),
        None,
        sender,
    );
    let list = request("tools/list", json!({}));

    post(&url, Some("plk_wrong"), &list).await;
    rpc(&url, READER, &list).await;
    rpc(&url, READER, &call_tool("list_tags")).await;

    assert_eq!(uses.recv().await.as_deref(), Some("Assistant 1"));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), uses.recv())
            .await
            .is_err(),
        "a refused request is no use, and a use waiting is sent once"
    );
    rpc(&url, READER, &list).await;
    assert_eq!(
        uses.recv().await.as_deref(),
        Some("Assistant 1"),
        "a use received is sent again"
    );
    drop(server);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_with_an_origin_is_refused() {
    let (_toolbox, _server, url) = started();

    let response = reqwest::Client::new()
        .post(&url)
        .header("Accept", "application/json, text/event-stream")
        .header("Origin", "https://evil.example")
        .bearer_auth(READER)
        .json(&request("tools/list", json!({})))
        .send()
        .await
        .expect("the server answers");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_list_shows_only_the_tools_the_assistants_access_allows() {
    let (_toolbox, _server, url) = started();
    let list = request("tools/list", json!({}));

    let reader = rpc(&url, READER, &list).await;
    let writer = rpc(&url, WRITER, &list).await;

    assert_eq!(listed(&reader), ["list_tags", "hold"]);
    assert_eq!(
        listed(&writer),
        ["list_tags", "hold", "retag", "add_tag", "edit_tag"]
    );
    let list_tags = &reader["result"]["tools"][0];
    assert_eq!(list_tags["annotations"]["readOnlyHint"], json!(true));
    assert_eq!(list_tags["inputSchema"], json!({ "type": "object" }));
    assert_eq!(list_tags["outputSchema"], json!({ "type": "object" }));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_call_answers_with_structured_content_and_a_text_copy() {
    let (_toolbox, _server, url) = started();

    let response = rpc(
        &url,
        READER,
        &request(
            "tools/call",
            json!({ "name": "list_tags", "arguments": { "active": true } }),
        ),
    )
    .await;

    let result = &response["result"];
    let expected = json!({
        "ledger": "/ledgers/home.pldb",
        "arguments": { "active": true },
        "tags": [{ "name": "gift" }],
    });
    assert_eq!(result["structuredContent"], expected, "{response}");
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, expected);
    assert_eq!(result["isError"], json!(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_ledger_open_a_tool_call_is_a_tool_error_saying_so() {
    let (_toolbox, server, url) = started();
    server.set_ledger(None);

    let response = rpc(&url, READER, &call_tool("list_tags")).await;

    let result = &response["result"];
    assert_eq!(result["isError"], json!(true), "{response}");
    assert_eq!(
        result["content"][0]["text"],
        json!(tool_failure_message(&ToolFailure::NoLedgerOpen))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_tool_and_a_withheld_one_are_the_same_invalid_params_error() {
    let (_toolbox, _server, url) = started();

    let unknown = rpc(&url, READER, &call_tool("drop_tables")).await;
    let other_domain = rpc(&url, READER, &call_tool("list_payees")).await;
    let write_at_read = rpc(&url, READER, &call_tool("retag")).await;
    let gone_from_the_toolbox = rpc(&url, WRITER, &call_tool("retag")).await;

    for response in [
        &unknown,
        &other_domain,
        &write_at_read,
        &gone_from_the_toolbox,
    ] {
        assert_eq!(response["error"]["code"], json!(-32602), "{response}");
    }
    assert_eq!(unknown["error"], other_domain["error"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn revoke_cuts_an_assistant_off_at_once_its_call_in_flight_included() {
    let (toolbox, server, url) = started();
    assert_eq!(
        post(&url, Some(READER), &call_tool("list_tags"))
            .await
            .status(),
        StatusCode::OK
    );
    let held = tokio::spawn({
        let url = url.clone();
        async move { post(&url, Some(READER), &call_tool("hold")).await.status() }
    });
    while toolbox.holding.load(Ordering::SeqCst) < 1 {
        tokio::task::yield_now().await;
    }

    server.set_assistants(vec![served(2, WRITER)]);

    assert_eq!(held.await.unwrap(), StatusCode::UNAUTHORIZED);
    let after = post(&url, Some(READER), &call_tool("list_tags")).await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
    let kept = post(&url, Some(WRITER), &call_tool("list_tags")).await;
    assert_eq!(
        kept.status(),
        StatusCode::OK,
        "an Assistant kept is not cut off"
    );
    toolbox.release.notify_waiters();
}

#[tokio::test(flavor = "multi_thread")]
async fn rotating_refuses_the_old_token_at_once_and_passes_the_new_one() {
    let (toolbox, server, url) = started();
    let held = tokio::spawn({
        let url = url.clone();
        async move { post(&url, Some(READER), &call_tool("hold")).await.status() }
    });
    while toolbox.holding.load(Ordering::SeqCst) < 1 {
        tokio::task::yield_now().await;
    }

    server.set_assistants(vec![served(1, "plk_reader_rotated"), served(2, WRITER)]);

    assert_eq!(
        held.await.unwrap(),
        StatusCode::UNAUTHORIZED,
        "a request running with the old token ends"
    );
    let old = post(&url, Some(READER), &call_tool("list_tags")).await;
    assert_eq!(old.status(), StatusCode::UNAUTHORIZED);
    let new = post(&url, Some("plk_reader_rotated"), &call_tool("list_tags")).await;
    assert_eq!(new.status(), StatusCode::OK);
    toolbox.release.notify_waiters();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_in_use_is_not_running_with_that_reason() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let server = McpServer::new(
        Arc::new(FakeToolbox::default()),
        None,
        Arc::new(FakeToolbox::default()),
        tokio::runtime::Handle::current(),
        write_channel().0,
        use_channel().0,
    );

    let status = server.start(port);

    assert_eq!(status, ServerStatus::NotRunning(Reason::AddrInUse));
    assert_eq!(server.status(), ServerStatus::NotRunning(Reason::AddrInUse));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fifth_snapshot_call_waits_then_is_refused_as_busy() {
    let toolbox = FakeToolbox::default();
    let (_server, url) = serve(&toolbox, Duration::from_millis(300));
    let held: Vec<_> = (0..4)
        .map(|_| {
            let url = url.clone();
            tokio::spawn(async move { rpc(&url, READER, &call_tool("hold")).await })
        })
        .collect();
    while toolbox.holding.load(Ordering::SeqCst) < 4 {
        tokio::task::yield_now().await;
    }

    let started = std::time::Instant::now();
    let fifth = rpc(&url, WRITER, &call_tool("list_tags")).await;

    assert!(started.elapsed() >= Duration::from_millis(300), "it waited");
    assert_eq!(fifth["result"]["isError"], json!(true), "{fifth}");
    assert_eq!(
        fifth["result"]["content"][0]["text"],
        json!(tool_failure_message(&ToolFailure::Busy))
    );
    toolbox.release.notify_waiters();
    for call in held {
        let response = call.await.unwrap();
        assert_eq!(
            response["result"]["structuredContent"],
            json!({ "held": true })
        );
    }
    let freed = rpc(&url, WRITER, &call_tool("list_tags")).await;
    assert_eq!(
        freed["result"]["isError"],
        json!(false),
        "the slots are freed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_over_64_kib_is_answered_413() {
    let (_toolbox, _server, url) = started();
    let padding = "x".repeat(64 * 1024);

    let response = post(
        &url,
        Some(READER),
        &request(
            "tools/call",
            json!({ "name": "list_tags", "arguments": { "padding": padding } }),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_turns_the_server_off_and_closes_its_port() {
    let (_toolbox, server, url) = started();

    server.stop();

    assert_eq!(server.status(), ServerStatus::Off);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let refused = reqwest::Client::new().post(&url).send().await;
    assert!(refused.is_err(), "nothing listens once stopped");
}

/// A port nothing holds right now, found by binding port 0 and letting it go.
fn free_port() -> u16 {
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    probe.local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_serves_on_the_new_port_and_closes_the_old_one() {
    let (_toolbox, server, old) = started();
    let port = free_port();

    server.move_to(port).expect("the free port binds");

    assert_eq!(server.status(), ServerStatus::On { port });
    let new = format!("http://127.0.0.1:{port}/mcp");
    let listed = rpc(&new, READER, &request("tools/list", json!({}))).await;
    assert!(listed["result"]["tools"].is_array(), "{listed}");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let refused = reqwest::Client::new().post(&old).send().await;
    assert!(
        refused.is_err(),
        "nothing listens on the old port once moved"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_to_a_port_in_use_leaves_the_old_one_serving() {
    let (_toolbox, server, old) = started();
    let ServerStatus::On { port: from } = server.status() else {
        panic!("the server is on");
    };
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();

    assert_eq!(
        server.move_to(port),
        Err(lib_assistant::Error::PortTaken {
            port,
            reason: Reason::AddrInUse
        })
    );

    assert_eq!(server.status(), ServerStatus::On { port: from });
    let listed = rpc(&old, READER, &request("tools/list", json!({}))).await;
    assert!(listed["result"]["tools"].is_array(), "{listed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn add_tag_goes_to_the_clients_main_thread_and_answers_with_its_row() {
    let (_toolbox, _server, url) = started();

    let response = rpc(&url, WRITER, &add_tag("holiday")).await;

    let result = &response["result"];
    assert_eq!(result["isError"], json!(false), "{response}");
    assert_eq!(
        result["structuredContent"],
        json!({ "name": "holiday", "assistant": "Assistant 2", "changed": true })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_is_withheld_from_an_assistant_at_read() {
    let (_toolbox, _server, url) = started();

    let response = rpc(&url, READER, &add_tag("holiday")).await;

    assert_eq!(response["error"]["code"], json!(-32602), "{response}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_for_a_ledger_no_longer_open_is_refused_saying_so() {
    let toolbox = FakeToolbox::default();
    let (_server, url, calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));
    // The Client has since opened another Ledger than the one the server named.
    answer_on_a_thread(calls, "/ledgers/other.pldb");

    let response = rpc(&url, WRITER, &add_tag("holiday")).await;

    let result = &response["result"];
    assert_eq!(result["isError"], json!(true), "{response}");
    assert_eq!(
        result["content"][0]["text"],
        json!(tool_failure_message(&ToolFailure::LedgerChanged))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_ledger_open_a_write_is_refused_without_reaching_the_client() {
    let toolbox = FakeToolbox::default();
    let (server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));
    server.set_ledger(None);

    let response = rpc(&url, WRITER, &add_tag("holiday")).await;

    assert_eq!(
        response["result"]["content"][0]["text"],
        json!(tool_failure_message(&ToolFailure::NoLedgerOpen))
    );
    assert!(calls.try_recv().is_err(), "nothing was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_the_client_doesnt_answer_in_time_is_not_answered_and_never_runs() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) = serve_writing(
        &toolbox,
        Duration::from_secs(10),
        Duration::from_millis(300),
    );
    // The main thread is busy: the call waits on the channel until after the server gives up.
    let (busy_until, free) = std::sync::mpsc::channel::<()>();
    let held = std::thread::spawn(move || {
        let call = calls.blocking_recv().expect("the write is sent");
        busy_until.send(()).expect("the test waits for the call");
        wait_until_given_up(&call);
        let mut ran = false;
        call.answer(Some((Path::new(HOME), ())), |(), _, _, _| {
            ran = true;
            Ok(json!({ "changed": true }))
        });
        ran
    });

    let started = std::time::Instant::now();
    let response = rpc(&url, WRITER, &add_tag("holiday")).await;

    assert!(started.elapsed() >= Duration::from_millis(300), "it waited");
    assert_eq!(response["result"]["isError"], json!(true), "{response}");
    assert_eq!(
        response["result"]["content"][0]["text"],
        json!(tool_failure_message(&ToolFailure::NotAnswered))
    );
    free.recv().expect("the call reached the main thread");
    assert!(
        !held.join().unwrap(),
        "a call the server gave up on never runs"
    );
}

/// Waits until the server has stopped awaiting `call`'s answer.
fn wait_until_given_up(call: &lib_mcp::WriteCall) {
    while call.is_awaited() {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The form elicitation a 2026-07-28 client declares.
fn eliciting() -> Value {
    json!({ "elicitation": { "form": {} } })
}

/// `add_tag` called as a 2026-07-28 client declaring `capabilities` calls it, with the
/// `requestState` and the approval's answer of a retry.
fn asked(name: &str, capabilities: Value, state: Option<&str>, answer: Option<Value>) -> Value {
    asked_to(
        "add_tag",
        json!({ "name": name }),
        capabilities,
        state,
        answer,
    )
}

/// The write `tool` called on `arguments` as [`asked`] calls `add_tag`.
fn asked_to(
    tool: &str,
    arguments: Value,
    capabilities: Value,
    state: Option<&str>,
    answer: Option<Value>,
) -> Value {
    let mut params = json!({
        "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": capabilities,
        },
        "name": tool,
        "arguments": arguments,
    });
    if let Some(state) = state {
        params["requestState"] = json!(state);
    }
    if let Some(answer) = answer {
        params["inputResponses"] = json!({ "approve": answer });
    }
    request("tools/call", params)
}

fn accept() -> Option<Value> {
    Some(json!({ "action": "accept", "content": {} }))
}

/// The first call's `input_required` result, checked as one form elicitation with no fields, and
/// its `requestState`.
async fn ask(url: &str, token: &str, name: &str) -> String {
    let response = rpc(url, token, &asked(name, eliciting(), None, None)).await;
    let result = &response["result"];
    assert_eq!(result["resultType"], json!("input_required"), "{response}");
    let approve = &result["inputRequests"]["approve"];
    assert_eq!(approve["method"], json!("elicitation/create"), "{response}");
    assert_eq!(approve["params"]["mode"], json!("form"));
    assert_eq!(
        approve["params"]["requestedSchema"]["properties"],
        json!({}),
        "no fields: Approve or Decline only"
    );
    result["requestState"]
        .as_str()
        .expect("a requestState to echo")
        .to_owned()
}

fn failure_text(response: &Value) -> &Value {
    assert_eq!(response["result"]["isError"], json!(true), "{response}");
    &response["result"]["content"][0]["text"]
}

#[tokio::test(flavor = "multi_thread")]
async fn on_ask_each_time_a_write_asks_first_and_the_approved_retry_makes_it() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));

    let response = rpc(&url, ASKER, &asked("holiday", eliciting(), None, None)).await;

    assert_eq!(
        response["result"]["inputRequests"]["approve"]["params"]["message"],
        json!("Add Tag holiday in home.pldb?"),
        "{response}"
    );
    assert!(
        calls.try_recv().is_err(),
        "nothing is written before the approval"
    );
    let state = ask(&url, ASKER, "holiday").await;
    answer_on_a_thread(calls, HOME);

    let approved = rpc(
        &url,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;

    assert_eq!(approved["result"]["isError"], json!(false), "{approved}");
    assert_eq!(
        approved["result"]["structuredContent"],
        json!({ "name": "holiday", "assistant": "Assistant 3", "changed": true })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_or_dismissed_approval_is_declined_and_nothing_is_written() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));

    for answer in [
        Some(json!({ "action": "decline" })),
        Some(json!({ "action": "cancel" })),
        None,
    ] {
        let state = ask(&url, ASKER, "holiday").await;

        let response = rpc(
            &url,
            ASKER,
            &asked("holiday", eliciting(), Some(&state), answer),
        )
        .await;

        assert_eq!(
            failure_text(&response),
            &json!(tool_failure_message(&ToolFailure::Declined))
        );
    }
    assert!(calls.try_recv().is_err(), "nothing was sent to the Client");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replayed_approval_is_refused_as_used() {
    let (_toolbox, _server, url) = started();
    let state = ask(&url, ASKER, "holiday").await;
    let first = rpc(
        &url,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;
    assert_eq!(first["result"]["isError"], json!(false), "{first}");

    let replayed = rpc(
        &url,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;

    assert_eq!(
        failure_text(&replayed),
        &json!(tool_failure_message(&ToolFailure::ApprovalExpired))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_past_its_time_is_refused_as_expired() {
    let toolbox = FakeToolbox::default();
    let (_server, url, calls) = serve_approving(
        &toolbox,
        Duration::from_secs(10),
        Duration::from_secs(30),
        Some(Duration::from_millis(100)),
    );
    answer_on_a_thread(calls, HOME);
    let state = ask(&url, ASKER, "holiday").await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    let late = rpc(
        &url,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;

    assert_eq!(
        failure_text(&late),
        &json!(tool_failure_message(&ToolFailure::ApprovalExpired))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tampered_approval_or_one_for_another_call_is_refused_as_expired() {
    let (_toolbox, server, url) = started();
    let state = ask(&url, ASKER, "holiday").await;
    let mut tampered = state.clone().into_bytes();
    let last = tampered.len() - 1;
    tampered[last] = if tampered[last] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(tampered).unwrap();

    let refusals = [
        rpc(
            &url,
            ASKER,
            &asked("holiday", eliciting(), Some(&tampered), accept()),
        )
        .await,
        rpc(
            &url,
            ASKER,
            &asked("travel", eliciting(), Some(&state), accept()),
        )
        .await,
        rpc(
            &url,
            OTHER_ASKER,
            &asked("holiday", eliciting(), Some(&state), accept()),
        )
        .await,
        rpc(
            &url,
            ASKER,
            &asked("holiday", eliciting(), Some("rs1.forged.state"), accept()),
        )
        .await,
    ];

    for refused in &refusals {
        assert_eq!(
            failure_text(refused),
            &json!(tool_failure_message(&ToolFailure::ApprovalExpired))
        );
    }
    server.stop();
    let ServerStatus::On { port } = server.start(0) else {
        panic!("the server starts again: {:?}", server.status());
    };
    let restarted = format!("http://127.0.0.1:{port}/mcp");
    let after_restart = rpc(
        &restarted,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;
    assert_eq!(
        failure_text(&after_restart),
        &json!(tool_failure_message(&ToolFailure::ApprovalExpired)),
        "a restart voids every open approval"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_asked_under_a_token_since_rotated_is_refused_as_expired() {
    let toolbox = FakeToolbox::default();
    let (server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));
    let state = ask(&url, ASKER, "holiday").await;
    let rotated = "plk_asker_rotated";
    server.set_assistants(vec![served(3, rotated)]);

    let refused = rpc(
        &url,
        rotated,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;

    assert_eq!(
        failure_text(&refused),
        &json!(tool_failure_message(&ToolFailure::ApprovalExpired)),
        "a rotation voids the Assistant's open approvals"
    );
    assert!(calls.try_recv().is_err(), "nothing was sent to the Client");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_for_a_ledger_no_longer_open_is_refused_saying_so() {
    let toolbox = FakeToolbox::default();
    let (server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));
    let state = ask(&url, ASKER, "holiday").await;
    server.set_ledger(Some("/ledgers/other.pldb".into()));

    let response = rpc(
        &url,
        ASKER,
        &asked("holiday", eliciting(), Some(&state), accept()),
    )
    .await;

    assert_eq!(
        failure_text(&response),
        &json!(tool_failure_message(&ToolFailure::LedgerChanged))
    );
    assert!(calls.try_recv().is_err(), "nothing was sent to the Client");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_cant_show_an_approval_is_refused_naming_dont_ask() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));

    let no_elicitation = rpc(&url, ASKER, &asked("holiday", json!({}), None, None)).await;
    let url_only = rpc(
        &url,
        ASKER,
        &asked(
            "holiday",
            json!({ "elicitation": { "url": {} } }),
            None,
            None,
        ),
    )
    .await;
    let legacy = rpc(&url, ASKER, &add_tag("holiday")).await;
    let tools = rpc(&url, ASKER, &request("tools/list", json!({}))).await;

    for refused in [&no_elicitation, &url_only, &legacy] {
        assert_eq!(
            failure_text(refused),
            &json!(tool_failure_message(&ToolFailure::CantApprove))
        );
    }
    assert!(
        listed(&tools).contains(&"add_tag"),
        "its write tools are still listed"
    );
    assert!(calls.try_recv().is_err(), "nothing was sent to the Client");
}

#[tokio::test(flavor = "multi_thread")]
async fn on_dont_ask_a_write_is_made_without_asking_even_from_a_host_that_can_ask() {
    let (_toolbox, _server, url) = started();

    let response = rpc(&url, WRITER, &asked("holiday", eliciting(), None, None)).await;

    assert_eq!(response["result"]["isError"], json!(false), "{response}");
    assert_eq!(
        response["result"]["structuredContent"]["changed"],
        json!(true)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_edit_asks_the_question_its_dry_run_words_naming_the_row_and_the_ledger() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));

    let response = rpc(
        &url,
        ASKER,
        &asked_to(
            "edit_payee",
            json!({ "id": "payee-1", "name": "Woolworths" }),
            eliciting(),
            None,
            None,
        ),
    )
    .await;

    assert_eq!(
        response["result"]["inputRequests"]["approve"]["params"]["message"],
        json!("Rename Payee Woolies to Woolworths in home.pldb?"),
        "{response}"
    );
    assert!(
        calls.try_recv().is_err(),
        "nothing is written before the approval"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_call_its_dry_run_refuses_is_refused_with_nothing_asked() {
    let toolbox = FakeToolbox::default();
    let (_server, url, mut calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));

    let response = rpc(
        &url,
        ASKER,
        &asked_to(
            "add_category",
            json!({ "name": "Groceries", "parent_id": "food" }),
            eliciting(),
            None,
            None,
        ),
    )
    .await;

    assert!(response["result"]["inputRequests"].is_null(), "{response}");
    assert_eq!(failure_text(&response), &json!("Groceries already exists"));
    assert!(calls.try_recv().is_err(), "nothing was sent to the Client");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_call_that_changes_nothing_asks_nothing_and_answers_changed_false() {
    let toolbox = FakeToolbox::default();
    let (_server, url, calls) =
        serve_writing(&toolbox, Duration::from_secs(10), Duration::from_secs(30));
    answer_on_a_thread(calls, HOME);

    let response = rpc(
        &url,
        ASKER,
        &asked_to(
            "edit_tag",
            json!({ "id": "tag-1", "name": "gift" }),
            eliciting(),
            None,
            None,
        ),
    )
    .await;

    assert!(response["result"]["inputRequests"].is_null(), "{response}");
    assert_eq!(response["result"]["isError"], json!(false), "{response}");
    assert_eq!(
        response["result"]["structuredContent"]["changed"],
        json!(false)
    );
}

/// The `initialize` an Assistant's host opens with.
fn initialize() -> Value {
    request(
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "a test host", "version": "1.0" },
        }),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn an_assistant_the_ledger_gives_no_permission_lists_nothing_and_is_told_why() {
    let (_toolbox, _server, url) = started();
    let told = json!(no_permission_message("Assistant 5"));

    let listed_tools = rpc(&url, STRANGER, &request("tools/list", json!({}))).await;
    let opened = rpc(&url, STRANGER, &initialize()).await;
    let read = rpc(&url, STRANGER, &call_tool("list_tags")).await;
    let unknown = rpc(&url, STRANGER, &call_tool("drop_tables")).await;
    let permitted = rpc(&url, READER, &initialize()).await;

    assert_eq!(listed(&listed_tools), Vec::<&str>::new());
    assert_eq!(opened["result"]["instructions"], told, "{opened}");
    assert_eq!(failure_text(&read), &told);
    assert_eq!(failure_text(&unknown), &told, "any call answers it");
    assert_eq!(
        permitted["result"]["instructions"],
        Value::Null,
        "an Assistant with a Permission is told nothing: {permitted}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_denied_assistant_gets_the_same_answer_for_a_withheld_device_tool_as_for_an_unknown_one()
{
    let (_toolbox, _server, url) = started();
    let told = json!(no_permission_message("Assistant 5"));

    let withheld = rpc(&url, STRANGER, &call_tool("read_log")).await;
    let unknown = rpc(&url, STRANGER, &call_tool("drop_tables")).await;

    assert_eq!(failure_text(&withheld), &told, "{withheld}");
    assert_eq!(failure_text(&withheld), failure_text(&unknown));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_ledger_open_every_tool_is_listed_and_a_call_says_none_is_open() {
    let (_toolbox, server, url) = started();
    server.set_ledger(None);

    let listed_tools = rpc(&url, STRANGER, &request("tools/list", json!({}))).await;
    let read = rpc(&url, STRANGER, &call_tool("list_tags")).await;

    assert_eq!(listed(&listed_tools).len(), 8, "{listed_tools}");
    assert_eq!(
        failure_text(&read),
        &json!(tool_failure_message(&ToolFailure::NoLedgerOpen))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_permission_changed_between_two_requests_applies_on_the_second() {
    let (toolbox, _server, url) = started();
    let list = request("tools/list", json!({}));
    assert_eq!(
        listed(&rpc(&url, READER, &list).await),
        ["list_tags", "hold"]
    );

    toolbox.permit(AssistantPermission {
        levels: [("payees", Access::Read)].into_iter().collect(),
        ..permission(1, Access::Off, Approval::Ask)
    });

    assert_eq!(
        listed(&rpc(&url, READER, &list).await),
        ["list_payees"],
        "Tags now Off, Payees at Read"
    );
    let withheld = rpc(&url, READER, &call_tool("list_tags")).await;
    assert_eq!(
        withheld["error"]["code"],
        json!(-32602),
        "a domain Off is an unknown tool"
    );

    toolbox.deny("Assistant 1");
    let gone = rpc(&url, READER, &call_tool("list_tags")).await;
    assert_eq!(
        failure_text(&gone),
        &json!(no_permission_message("Assistant 1"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn approve_changes_follows_the_permission_from_one_request_to_the_next() {
    let (toolbox, _server, url) = started();

    let asked_first = rpc(
        &url,
        OTHER_ASKER,
        &asked("holiday", eliciting(), None, None),
    )
    .await;
    assert_eq!(
        asked_first["result"]["resultType"],
        json!("input_required"),
        "on Ask each time: {asked_first}"
    );

    toolbox.permit(permission(4, Access::ReadWrite, Approval::Auto));
    let made = rpc(
        &url,
        OTHER_ASKER,
        &asked("holiday", eliciting(), None, None),
    )
    .await;

    assert_eq!(
        made["result"]["structuredContent"],
        json!({ "name": "holiday", "assistant": "Assistant 4", "changed": true }),
        "on Don't ask the change is made at once: {made}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_log_access_read_log_follows_the_ledgers_tools_and_answers_with_a_ledger_open_or_none()
{
    let (_toolbox, server, url) = started();
    let list = request("tools/list", json!({}));
    let read_log = request(
        "tools/call",
        json!({ "name": "read_log", "arguments": { "level": "warn" } }),
    );

    assert_eq!(
        listed(&rpc(&url, LOGGER, &list).await),
        ["list_tags", "hold", "read_log"]
    );
    let open = rpc(&url, LOGGER, &read_log).await;
    server.set_ledger(None);
    let none_open = rpc(&url, LOGGER, &read_log).await;

    for response in [&open, &none_open] {
        assert_eq!(response["result"]["isError"], json!(false), "{response}");
        assert_eq!(
            response["result"]["structuredContent"],
            json!({ "entries": [], "arguments": { "level": "warn" } })
        );
    }
    assert!(
        listed(&rpc(&url, LOGGER, &list).await).contains(&"read_log"),
        "listed with no Ledger open too"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_log_access_read_log_is_unlisted_and_a_call_is_an_unknown_tool() {
    let (_toolbox, server, url) = started();
    let list = request("tools/list", json!({}));

    let reader = rpc(&url, READER, &list).await;
    let called = rpc(&url, READER, &call_tool("read_log")).await;
    let unknown = rpc(&url, READER, &call_tool("drop_tables")).await;
    let other_setting = rpc(&url, LOGGER, &call_tool("read_screen")).await;
    server.set_ledger(None);
    let none_open = rpc(&url, READER, &call_tool("read_log")).await;

    assert!(!listed(&reader).contains(&"read_log"), "{reader}");
    for response in [&called, &other_setting, &none_open] {
        assert_eq!(response["error"]["code"], json!(-32602), "{response}");
        assert_eq!(response["error"], unknown["error"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn log_access_gates_read_log_whatever_the_ledgers_permission_says() {
    let (_toolbox, _server, url) = started();

    let listed_tools = rpc(&url, LOGGING_STRANGER, &request("tools/list", json!({}))).await;
    let read = rpc(&url, LOGGING_STRANGER, &call_tool("read_log")).await;

    assert_eq!(
        listed(&listed_tools),
        ["read_log"],
        "no Ledger tool, but the log's"
    );
    assert_eq!(read["result"]["isError"], json!(false), "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_of_a_device_tool_is_no_use_of_the_ledger() {
    let toolbox = FakeToolbox::default();
    let (sender, mut uses) = use_channel();
    let (_server, url, _calls) = serve_using(
        &toolbox,
        Duration::from_secs(10),
        Duration::from_secs(30),
        None,
        sender,
    );

    let read = rpc(&url, LOGGER, &call_tool("read_log")).await;

    assert_eq!(read["result"]["isError"], json!(false), "{read}");
    assert!(
        tokio::time::timeout(Duration::from_millis(100), uses.recv())
            .await
            .is_err(),
        "reading the log dates no Ledger's Last used"
    );
    rpc(&url, LOGGER, &call_tool("list_tags")).await;
    assert_eq!(
        uses.recv().await.as_deref(),
        Some("Assistant 6"),
        "a Ledger tool's call still is"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_retimed_after_a_ledger_is_set_keeps_that_ledger_open() {
    let toolbox = FakeToolbox::default();
    let (writes, _calls) = write_channel();
    let server = McpServer::new(
        Arc::new(toolbox.clone()),
        Some(Arc::new(FakeDevice)),
        Arc::new(toolbox.clone()),
        tokio::runtime::Handle::current(),
        writes,
        use_channel().0,
    );
    server.set_assistants(vec![served(1, READER)]);
    toolbox.permit(permission(1, Access::Read, Approval::Ask));
    server.set_ledger(Some(HOME.into()));
    let server = server.with_slot_wait(Duration::from_secs(10));
    let ServerStatus::On { port } = server.start(0) else {
        panic!("the server starts on a free port: {:?}", server.status());
    };

    let response = rpc(
        &format!("http://127.0.0.1:{port}/mcp"),
        READER,
        &call_tool("list_tags"),
    )
    .await;

    assert_eq!(response["result"]["isError"], json!(false), "{response}");
    assert_eq!(
        response["result"]["structuredContent"]["ledger"],
        json!(HOME),
        "{response}"
    );
}
