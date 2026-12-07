//! The MCP server end to end (ADR-0071, testing layer 4): a real listener on port 0, driven by
//! JSON-RPC posts over `reqwest` as an Assistant makes them, over a fake [`AssistantToolbox`], with
//! no `lib-database` and no Ledger file. A write tool's call goes over the write channel to a test
//! thread standing in for the Client's main thread (ADR-0074). It follows `bin-sync-server`'s
//! `auth_flow.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use lib_assistant::{
    Access, AccessLevels, AssistantId, AssistantServer, Reason, ServedAssistant, ServerStatus,
    TokenHash, tool_failure_message,
};
use lib_mcp::{McpServer, WriteCalls, write_channel};
use lib_viper::assistant::{
    AssistantToolbox, ToolAccess, ToolAnnotations, ToolCall, ToolDescriptor, ToolFailure,
    WriteAnswer,
};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::sync::Notify;

const READER: &str = "plk_reader";
const WRITER: &str = "plk_writer";

/// Tags' `list_tags` and `hold` (which blocks until released), and the write tools `retag`, which
/// the test thread answering writes doesn't know, and `add_tag`, and Payees' `list_payees`.
#[derive(Clone, Default)]
struct FakeToolbox(Arc<Held>);

/// How many `hold` calls are in, and what lets them out.
#[derive(Default)]
struct Held {
    holding: AtomicUsize,
    release: Notify,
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
    fn tools(&self) -> Vec<ToolDescriptor> {
        vec![
            descriptor("list_tags", "tags", ToolAccess::Read),
            descriptor("hold", "tags", ToolAccess::Read),
            descriptor("retag", "tags", ToolAccess::Write),
            descriptor("add_tag", "tags", ToolAccess::Write),
            descriptor("list_payees", "payees", ToolAccess::Read),
        ]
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

fn served(id: u32, token: &str, tags: Access) -> ServedAssistant {
    ServedAssistant {
        id: AssistantId(id),
        name: format!("Assistant {id}"),
        token_hash: TokenHash::of(token),
        access: [("tags", tags)].into_iter().collect::<AccessLevels>(),
    }
}

/// The Ledger the server is told is open.
const HOME: &str = "/ledgers/home.pldb";

/// A server On at a port of its own, serving a reader (Tags at Read) and a writer (Tags at Read &
/// write), with a Ledger open, and the channel its writes reach the Client's main thread on.
fn serve_writing(
    toolbox: &FakeToolbox,
    slot_wait: Duration,
    write_wait: Duration,
) -> (McpServer, String, WriteCalls) {
    let (writes, calls) = write_channel();
    let server = McpServer::new(
        Arc::new(toolbox.clone()),
        tokio::runtime::Handle::current(),
        writes,
    )
    .with_slot_wait(slot_wait)
    .with_write_wait(write_wait);
    server.set_assistants(vec![
        served(1, READER, Access::Read),
        served(2, WRITER, Access::ReadWrite),
    ]);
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
/// file `open` open: `add_tag` echoes its name and Assistant back, and any other tool is unknown.
fn answer_on_a_thread(mut calls: WriteCalls, open: &'static str) {
    std::thread::spawn(move || {
        while let Some(call) = calls.blocking_recv() {
            call.answer(
                Some(Path::new(open)),
                |tool, arguments, assistant| match tool {
                    "add_tag" => WriteAnswer::Wrote(json!({
                        "name": arguments["name"],
                        "assistant": assistant,
                        "changed": true,
                    })),
                    _ => WriteAnswer::Failed(ToolFailure::UnknownTool),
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
async fn each_assistant_whose_request_passes_the_bearer_check_is_reported_once_as_a_use() {
    let (_toolbox, server, url) = started();
    let list = request("tools/list", json!({}));
    assert_eq!(server.take_uses(), [], "no request, no use");

    post(&url, Some("plk_wrong"), &list).await;
    rpc(&url, READER, &list).await;
    rpc(&url, READER, &call_tool("list_tags")).await;

    assert_eq!(server.take_uses(), [AssistantId(1)]);
    assert_eq!(server.take_uses(), [], "taken uses are gone");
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
    assert_eq!(listed(&writer), ["list_tags", "hold", "retag", "add_tag"]);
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

    server.set_assistants(vec![served(2, WRITER, Access::ReadWrite)]);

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
async fn a_port_in_use_is_not_running_with_that_reason() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let server = McpServer::new(
        Arc::new(FakeToolbox::default()),
        tokio::runtime::Handle::current(),
        write_channel().0,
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
        call.answer(Some(Path::new(HOME)), |_, _, _| {
            ran = true;
            WriteAnswer::Wrote(json!({ "changed": true }))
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
