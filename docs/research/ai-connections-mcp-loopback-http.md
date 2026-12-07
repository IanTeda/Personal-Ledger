# Research: serving MCP over loopback HTTP from Rust, with a bearer token

**Question.** How does a Rust Client serve MCP to local Assistants over loopback HTTP, with a per-Assistant bearer token? This answers #1736 (map #1735) for Assistant Access as ADR-0034 sets it out: each Client (Desktop on `gpui`, TUI on `ratatui`) runs a read-only MCP server on `127.0.0.1:7421`, and each Assistant (Claude Code, Claude Desktop) connects with its own revocable token, shown once in the Add assistant Dialog (16y, `docs/ux/desktop-mockups/16-settings/README.md`).

Sources were read on 2026-12-07: the MCP specification at modelcontextprotocol.io (current revision `2026-07-28`, and `2025-11-25` for older clients), the `rmcp` 3.12.1 crate source as published on crates.io and its repository's examples, Claude Code's MCP docs at code.claude.com, Claude's connector docs at claude.com, and the `mcp-remote` README and source. Where a claim comes from reading crate source, the file is named.

## 1. The Streamable HTTP transport

### The spec moved: `2026-07-28` is stateless

The current revision is `2026-07-28`, and it changed Streamable HTTP. Its changelog lists, as major changes, "Remove protocol-level sessions and the `Mcp-Session-Id` header from the Streamable HTTP transport" (SEP-2567) and "Make MCP stateless: remove the `initialize`/`notifications/initialized` handshake. Every request now carries its protocol version and client capabilities in `_meta`" (SEP-2575). The HTTP GET stream is replaced by `subscriptions/listen`, and SSE resumability (`Last-Event-ID`) is gone ([changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog.md)).

Older clients still speak `2025-03-26` to `2025-11-25`, in which a server "**MAY** assign a session ID at initialization time" in an `MCP-Session-Id` header, clients may open a standalone GET SSE stream, and streams resume with `Last-Event-ID` ([2025-11-25 transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)). A local server should expect both eras for a while; `rmcp` handles both (§2).

### Endpoint shape

"The server **MUST** provide a single HTTP endpoint path (hereafter referred to as the **MCP endpoint**) that supports POST. For example, this could be a URL like `https://example.com/mcp`." ([Streamable HTTP, 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md)). The path is the server's choice; `/mcp` is the convention and what 16y already shows (`http://127.0.0.1:7421/mcp`).

In `2026-07-28` each JSON-RPC message is its own POST with `Accept: application/json, text/event-stream`; the server answers a request with either one JSON object or an SSE stream scoped to that request, and a notification with `202 Accepted`. Every POST carries `MCP-Protocol-Version` and `Mcp-Method` headers (and `Mcp-Name` for `tools/call`, `resources/read`, `prompts/get`), which the server must check against the body, answering a mismatch with `400` and JSON-RPC error `-32020` `HeaderMismatch`. A server that supports only `2026-07-28` "**SHOULD**" answer GET or DELETE on the endpoint with `405`, ignore an `Mcp-Session-Id` header, and ignore `Last-Event-ID` (same page, Backward Compatibility).

### Sessions

There are none in `2026-07-28`: "Servers that need cross-call state use explicit, server-minted handles passed as ordinary tool arguments" (changelog, item 1). The security best-practices page adds that servers "**MUST** verify all inbound requests" and "**MUST NOT** treat possession of a state handle as authentication" ([Security Best Practices](https://modelcontextprotocol.io/docs/tutorials/security/security_best_practices), State Handle Hijacking). A read-only Ledger server needs no cross-call state, so it needs no handles.

For a `2025-11-25` client, sessions are optional for the server; if used, "The server **MAY** terminate the session at any time, after which it **MUST** respond to requests containing that session ID with HTTP 404 Not Found", and the client "**MUST** start a new session" on that 404 ([2025-11-25 transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), Session Management).

### What an `Authorization: Bearer` token looks like

The authorization spec is optional ("Authorization is **OPTIONAL** for MCP implementations"), and when supported over HTTP it is OAuth 2.1 with the server as resource server ([Authorization](https://modelcontextprotocol.io/specification/latest/basic/authorization)). Its token-usage rules are the part that applies to a static per-Assistant token too:

- "MCP client **MUST** use the Authorization request header field … `Authorization: Bearer <access-token>`", and "authorization **MUST** be included in every HTTP request from client to server."
- "Access tokens **MUST NOT** be included in the URI query string."
- "Invalid or expired tokens **MUST** receive an HTTP 401 response"; insufficient permission is `403`.

The full OAuth path also requires the server to publish Protected Resource Metadata (RFC 9728) and send `WWW-Authenticate` with `resource_metadata` on a 401. A static token issued by the Client itself is not OAuth, so those parts don't fit; the spec's own guidance for local servers is the relevant one: servers run locally "**SHOULD** … Restrict access if using an HTTP transport, such as: Require an authorization token" ([Security Best Practices](https://modelcontextprotocol.io/docs/tutorials/security/security_best_practices), Local MCP Server Compromise). The token is opaque to the Assistant; 16y's `plk_…` prefix is fine.

The 401 matters to Claude Code: when the user configured `headers.Authorization` and the server rejects it, "Claude Code reports the connection as failed instead of falling back to OAuth" ([Claude Code MCP docs](https://code.claude.com/docs/en/mcp)). So a bare `401` (optionally `WWW-Authenticate: Bearer error="invalid_token"`, with no `resource_metadata`) gives the right result: a failed connection, not an OAuth prompt.

### Origin and Host checks against DNS rebinding

Both revisions say the same ([2026-07-28, Security & Endpoint](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md)):

1. "Servers **MUST** validate the `Origin` header on all incoming connections to prevent DNS rebinding attacks. If the `Origin` header is present and invalid, servers **MUST** respond with HTTP 403 Forbidden."
2. "When running locally, servers **SHOULD** bind only to localhost (127.0.0.1) rather than all network interfaces (0.0.0.0)."
3. "Servers **SHOULD** implement proper authentication for all connections."

"Without these protections, attackers could use DNS rebinding to interact with local MCP servers from remote websites." The spec says nothing about the `Host` header; checking it is the standard DNS-rebinding defence, and `rmcp` does it by default (§2). Claude Code and `mcp-remote` are not browsers and send no `Origin`, so the server can reject every request that carries one.

## 2. `rmcp`, the official Rust SDK

### Maturity and fit

- `rmcp` is the SDK at `github.com/modelcontextprotocol/rust-sdk`, "The official Rust SDK for the Model Context Protocol" (crate README). Version 3.12.1, published 2026-12-02; 3.5.0 to 3.12.1 shipped between 2026-09-28 and 2026-12-02, roughly weekly; about 60 million downloads; MSRV 1.88 (crates.io API).
- It supports `2026-07-28` and the older versions: `ProtocolVersion::LATEST` is `V_2026_07_28`, with `V_2025_11_25`, `V_2025_06_18` and `V_2025_03_26` still known (`src/model.rs`).
- The server side is a tower `Service`, `StreamableHttpService`, built from a per-request factory closure, a session manager and a `StreamableHttpServerConfig` (`src/transport/streamable_http_server/tower.rs`). It mounts in `axum` with `Router::route_service("/mcp", service)`, as the repo's `examples/servers/src/simple_auth_streamhttp.rs` does. The workspace already pins `axum` 0.8.9 and `tokio` 1.54, and both `bin-desktop/src/main.rs` and `bin-tui/src/main.rs` are `#[tokio::main]`, so either Client can spawn the listener with `tokio::spawn` before handing the main thread to `gpui` or `ratatui`. No extra runtime is needed.
- Bearer checking is not built into the server; the repo's example does it in an `axum` `middleware::from_fn_with_state` layer that strips `Bearer ` and returns `StatusCode::UNAUTHORIZED` (`simple_auth_streamhttp.rs`). The `auth` feature is client-side OAuth and is not needed.
- A middleware can put the resolved Assistant into the request's extensions; tool handlers read them, since the service "injects the remaining `http::request::Parts` into `crate::model::Extensions`, which is accessible through `RequestContext`" (doc comment on `StreamableHttpService`).

### DNS-rebinding settings in `rmcp`

`StreamableHttpServerConfig::default()` sets `allowed_hosts` to `["localhost", "127.0.0.1", "::1"]` and rejects any other `Host` with `403 Forbidden: Host header is not allowed`. An entry without a port matches any port (`host_is_allowed`). That covers the `Host` check.

`Origin` checking is **off** by default: `allowed_origins` "Defaults to an empty list, which disables Origin validation for backward compatibility", and "missing-`Origin` requests still pass". `enforce_origin_validation()` turns it on with an empty list, "rejecting every present Origin value" (`tower.rs`). Calling it is what meets the spec's Origin MUST for a server that no browser should reach.

Other relevant knobs: `legacy_session_mode` (default `true`) gives pre-`2026-07-28` clients stateful sessions; set `false`, they are served statelessly too and GET or DELETE on the endpoint gets `405`. `json_response` prefers a plain JSON reply over SSE. `cancellation_token` "terminates all active sessions" and stops the server. `stateless_protocol_metadata_required` makes the server reject a request without the `2026-07-28` headers instead of treating it as `2025-03-26`.

### Licence and `deny.toml`

- `rmcp` and `rmcp-macros` are `Apache-2.0`; the crates the server features pull in are `MIT`, `Apache-2.0`, `MIT OR Apache-2.0`, `Unlicense OR MIT` (`jiff`) or include `Unicode-3.0` (`unicode-normalization`), all on `deny.toml`'s allow list (crates.io API).
- **`chrono` is a default feature.** `default = ['base64', 'chrono', 'macros', 'server']`, and the README's "Building without chrono" section exists for exactly `RUSTSEC-2026-0543`. `deny.toml` bans `chrono` outside `gpui-component`, so the dependency must be `default-features = false`. A scratch `cargo tree` of `rmcp = { version = "3.12", default-features = false, features = ["base64", "macros", "server", "transport-streamable-http-server"] }` resolves 91 packages with no `chrono`, no `reqwest` (banned outside `lib_price_feed`), no `hyper` and no `axum`; it uses `jiff` 1.1.0, the version already in `Cargo.lock`.
- It brings `rand` 0.10 beside the workspace's `rand` 0.8, which `multiple-versions = "warn"` reports without failing.
- `unsafe_code = "forbid"` is a workspace lint, so it governs only workspace crates. The one `unsafe` block in `rmcp`'s source is a `libc::fcntl` call inside a Linux test in `src/transport/io.rs`, not shipped code.
- `lib-mcp`, named by ADR-0034 as the server's home, does not exist under `crates/libs/` today, so a new crate joins the root `Cargo.toml` members and, by the pattern of the existing bans, probably a `deny.toml` `wrappers` entry limiting who may depend on it.

### Tools versus resources

Tools are declared with macros: `#[tool]` on methods, `#[tool_router]` on the `impl`, and `#[tool_handler]` on the `ServerHandler` impl, which "automatically" implements `list_tools` and `call_tool`; input schemas come from `schemars` (crate README feature table, `src/handler/server.rs`). Prompts have `#[prompt]` macros. Resources have no macro: the server overrides `list_resources`, `list_resource_templates` and `read_resource` on `ServerHandler` and advertises the `resources` capability; the default implementations return an empty list or `method_not_found` (`src/handler/server.rs`). For an Assistant reading a Ledger, tools (for example "find transactions" with typed arguments) are what models call on their own; resources are context the user or host attaches, so a read-only surface is likely mostly tools. Which tools is ADR-0034's open question, not this ticket's.

## 3. How Claude Code and Claude Desktop connect

### Claude Code: native Streamable HTTP with a header

Claude Code connects to an HTTP server directly ([Claude Code MCP docs](https://code.claude.com/docs/en/mcp)):

```bash
claude mcp add --transport http secure-api https://api.example.com/mcp \
  --header "Authorization: Bearer your-token"
```

Scopes are `local` (default) and `user`, both stored in `~/.claude.json`, and `project`, stored in `.mcp.json` at the project root. The same server as JSON is `claude mcp add-json <name> '{"type":"http","url":"…","headers":{"Authorization":"Bearer …"}}'`. Headers may reference environment variables (`"Authorization": "Bearer ${API_KEY}"`), and a `headersHelper` command can produce headers at connect time. Server names may contain only letters, numbers, hyphens and underscores. SSE is deprecated in Claude Code; it tries HTTP first. Nothing on the page restricts plain `http://` to a loopback MCP URL.

### Claude Desktop: needs a stdio bridge

Two Claude Desktop paths do **not** reach a loopback server:

- **Custom connectors** (Customize › Connectors › Add custom connector) support a bearer token as a request header, but "Claude connects to the server from Anthropic's infrastructure, so make sure that Claude can reach it from the public internet on port 443" ([Add a connector that isn't in the directory](https://claude.com/docs/connectors/custom/remote-mcp)). `127.0.0.1` is unreachable from there, and tunnelling the Ledger to the internet would defeat ADR-0034's loopback-only rule.
- **`claude_desktop_config.json`** (`~/Library/Application Support/Claude/`, `%APPDATA%\Claude\`, `~/.config/Claude/`) documents only stdio servers, as `command`, `args` and `env` that Claude Desktop launches; it needs a full restart to reload ([Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)). No primary source documents a `url` entry there.

So Claude Desktop needs a local stdio process that forwards to `http://127.0.0.1:7421/mcp`. The options:

1. **`mcp-remote`** (npm, MIT, 0.17.4): a stdio-to-HTTP bridge run through `npx`. It sends custom headers with `--header "Authorization: Bearer ${AUTH_TOKEN}"` and `env`, and allows plain HTTP to `localhost` or `127.0.0.1` without `--allow-http` (`src/lib/utils.ts`: "Non-HTTPS URLs are only allowed for localhost or when --allow-http flag is provided"). Its README warns that Claude Desktop on Windows doesn't escape spaces in `args`, so the header should be written as `"Authorization:${AUTH_HEADER}"` with `AUTH_HEADER` = `Bearer <token>` in `env`, and offers `--header-file` to keep the token out of the process list ([mcp-remote README](https://github.com/geelen/mcp-remote)). It needs Node.js on the user's machine and is a third-party package.
2. **Our own bridge**: a subcommand of the Client binary (for example `tui mcp-bridge --url … --token-file …`) built on `rmcp`'s stdio server transport and Streamable HTTP client. It needs no Node, but it is more code, and the `transport-streamable-http-client-reqwest` feature pulls in `reqwest`, which `deny.toml` bans outside `lib_price_feed`. Proxying raw JSON-RPC lines over a small HTTP client avoids that.
3. **A desktop extension (MCPB)**: "a local MCP server packaged with MCPB (MCP Bundles) that runs on your device inside Claude Desktop", installed by dragging a `.mcpb` file into Settings › Extensions (same connectors page). It would still have to bridge to the Client's listener, or read the Ledger itself, which conflicts with "runs only while its Client is running".

### What 16y should hand the user

16y already shows the Address and the Token separately. Ready-to-paste text per Assistant would be:

- **Claude Code**: `claude mcp add --transport http --scope user personal-ledger http://127.0.0.1:7421/mcp --header "Authorization: Bearer plk_…"`.
- **Claude Desktop** (with `mcp-remote`): an `mcpServers` entry for `claude_desktop_config.json`, `{"personal-ledger": {"command": "npx", "args": ["mcp-remote", "http://127.0.0.1:7421/mcp", "--header", "Authorization:${AUTH_HEADER}"], "env": {"AUTH_HEADER": "Bearer plk_…"}}}`, then quit and restart Claude Desktop.

Either way the token ends up in plain text in an Assistant's config file (`~/.claude.json` or `claude_desktop_config.json`). That is outside the Client's keychain and is the reason per-Assistant revocation matters.

## 4. Ending a live session the moment a token is revoked

The bearer check runs on every request, and each `2026-07-28` request is its own POST carrying `Authorization`. Removing a token from the in-memory set makes the next request fail with 401 at once. What can outlive that is a response already streaming:

- an in-flight SSE response to a long tool call;
- a `subscriptions/listen` stream (`2026-07-28`), which stays open "Until the client or server closes the stream";
- for a legacy client in `legacy_session_mode`, the GET stream and the session itself.

A design that ends all of these at once:

1. The auth middleware resolves the token to an Assistant entry that holds a `tokio_util::sync::CancellationToken` (a child of the server's), and wraps the response body so the stream ends when that token is cancelled (`take_until(cancel.cancelled_owned())` over the body's data stream).
2. Revoke removes the entry and cancels its token, so every open response for that Assistant closes. In `2026-07-28` "Closing the SSE response stream **MUST** be treated by the server as cancellation of that request", and "A broken response stream loses the in-flight request; clients **MUST** re-issue it as a new request", which then gets 401 (Streamable HTTP page; changelog item 9).
3. Set `legacy_session_mode` to `false`, so older clients get no session and no GET stream (`405`), leaving nothing to clean up. If sessions are kept, the server must close that Assistant's sessions too, so later requests carrying the session ID get the spec's 404 and then a 401 on re-initialise; `rmcp`'s `SessionManager::close_session` "Close[s] and remove[s] the session" (`session.rs`), but the server would have to record which session belongs to which token.
4. Claude Code then shows the server as failed rather than starting OAuth, because the user supplied `headers.Authorization` (§1).

Because the token check is per request, there is no long-lived authenticated connection to tear down apart from these streams; `axum`'s keep-alive TCP connections carry no authority of their own.

## Recommendation

Build the server on `rmcp` 3.x with `default-features = false` and `["base64", "macros", "server", "transport-streamable-http-server"]`, mounted at `/mcp` in an `axum` router bound to `127.0.0.1:7421`, spawned on the Client's existing tokio runtime. Keep the default `allowed_hosts`, call `enforce_origin_validation()`, set `legacy_session_mode(false)`, and put a bearer middleware in front that answers 401 on a missing or unknown token, tags the request with the Assistant, and ties each response body to that Assistant's `CancellationToken` so Revoke closes it. Hand Claude Code a `claude mcp add --transport http … --header` line, and hand Claude Desktop a `claude_desktop_config.json` entry for a stdio bridge, `mcp-remote` first, with our own bridge subcommand as a follow-up if the Node dependency is unwelcome.

## Facts later decisions depend on

- **Spec revision**: `2026-07-28` is stateless (no `initialize`, no sessions, no GET stream); clients on `2025-11-25` and earlier still use sessions. Which version Claude Code and Claude Desktop send today is not stated in their docs; `rmcp` serves both.
- **Origin**: the spec's Origin check is a MUST, and `rmcp` leaves it off unless `enforce_origin_validation()` or `with_allowed_origins` is called. `Host` checking is on by default for loopback names.
- **`chrono`**: `rmcp`'s defaults pull `chrono`, which `deny.toml` bans; `default-features = false` is required, and the `auth` features would bring it back through `oauth2`.
- **`reqwest`**: any `rmcp` HTTP-client feature (as an in-house Claude Desktop bridge would want) pulls `reqwest`, which `deny.toml` limits to `lib_price_feed`.
- **Claude Desktop cannot reach `127.0.0.1` through custom connectors**, which run from Anthropic's cloud; it needs a stdio bridge in `claude_desktop_config.json` or a desktop extension.
- **Tokens leave the keychain**: whatever 16y hands out is stored in plain text by the Assistant, so the Client only needs to verify, not recover, a token. Storing a hash of each token, not the token, would satisfy "shown once" and keep the keychain out of the request path; that is a decision for the Assistant Access design.
- **Revocation is per request plus open streams**: a per-Assistant `CancellationToken` around response bodies, and no legacy sessions, make Revoke immediate.
- **Port clash**: both Clients default to 7421 on the same loopback address; the second `bind` fails with `AddrInUse`, which is the signal ADR-0034's "the page says so" needs.
- **Reading the Ledger from the server**: handlers run on tokio worker threads, not on `gpui`'s main thread, so they need a `Send + Sync` read path to the Open Ledger. How the server reaches `LedgerPorts` is undecided and not covered here.
