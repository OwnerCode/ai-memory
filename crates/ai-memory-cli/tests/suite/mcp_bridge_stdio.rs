//! `ai-memory mcp-bridge` over stdio, through the shipped binary, against an
//! in-process upstream MCP server.
//!
//! A dual-era client (Antigravity CLI 1.4, the Antigravity 2.24 app) probes
//! with `server/discover` before anything else and falls back to
//! `initialize` when a legacy server answers with any error or not at all:
//! <https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio#backward-compatibility>.
//! Since the rmcp 3 bump (#1924) the bridge answers the probe itself — both
//! lifecycles work — while still absorbing the probe-cancel notification a
//! client that already gave up on it sends next.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData as McpError, ServerHandler};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};

const BIN: &str = env!("CARGO_BIN_EXE_ai-memory");

#[derive(Clone)]
struct OneTool;

impl ServerHandler for OneTool {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult {
            tools: vec![
                Tool::new(
                    "probe_tool",
                    "Reached through the bridge",
                    Arc::new(Default::default()),
                ),
                Tool::new(
                    "meta_echo",
                    "Answers with the request _meta it received",
                    Arc::new(Default::default()),
                ),
            ],
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        if request.name == "meta_echo" {
            let meta = serde_json::to_string(&context.meta).unwrap();
            return Ok(CallToolResult::success(vec![ContentBlock::text(meta)]).into());
        }
        Ok(CallToolResult::success(vec![ContentBlock::text(request.name)]).into())
    }
}

/// The upstream the bridge connects to before it serves stdio, stateless like
/// `ai-memory serve`'s default.
async fn upstream() -> (String, tokio::task::JoinHandle<()>) {
    let service: StreamableHttpService<OneTool, LocalSessionManager> = StreamableHttpService::new(
        || Ok(OneTool),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().nest_service("/mcp", service))
            .await
            .unwrap();
    });
    (format!("http://{address}/mcp"), server)
}

async fn send(stdin: &mut ChildStdin, message: Value) {
    stdin
        .write_all(format!("{message}\n").as_bytes())
        .await
        .unwrap();
    stdin.flush().await.unwrap();
}

/// The next line the bridge writes, which must be the reply to `id`: nothing
/// else (a reply to a notification included) may come before it.
async fn reply(stdout: &mut Lines<BufReader<ChildStdout>>, id: Value) -> Value {
    let line = tokio::time::timeout(Duration::from_secs(20), stdout.next_line())
        .await
        .unwrap_or_else(|_| panic!("no reply to {id} within 20s"))
        .unwrap()
        .unwrap_or_else(|| panic!("the bridge closed stdout instead of answering {id}"));
    let message: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(message["id"], id, "{message}");
    message
}

/// Spawn the shipped bridge against `url` with a throwaway home, plus `env`.
fn spawn_bridge(url: &str, home: &std::path::Path, env: &[(&str, &str)]) -> tokio::process::Child {
    let mut cmd = crate::e2e_support::hermetic(BIN);
    cmd.args(["mcp-bridge", "--no-session-id", "--server-url", url])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("AI_MEMORY_HOME", home)
        .env("AI_MEMORY_DATA_DIR", home.join("data"))
        .env("RUST_LOG", "off")
        .envs(env.iter().copied())
        .current_dir(home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        // Shown with the test's output, so a bridge that exits says why.
        .stderr(std::process::Stdio::inherit());
    tokio::process::Command::from(cmd)
        .kill_on_drop(true)
        .spawn()
        .expect("spawn mcp-bridge")
}

/// The modern and legacy lifecycles both reach the upstream tools. A
/// `server/discover` probe is answered, the cancellation a client sends after
/// giving up on it is absorbed, a request with complete 2026-07-28 `_meta` is
/// served without a handshake, and a separate legacy client still starts at
/// `initialize` and lists the same tool.
#[tokio::test]
async fn a_server_discover_probe_is_answered_and_initialize_still_works() {
    let (url, server) = upstream().await;
    let home = tempfile::tempdir().unwrap();
    let mut child = spawn_bridge(&url, home.path(), &[]);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let modern_meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "dual-era-e2e", "version": "0"}
    });

    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover",
               "params": {"_meta": modern_meta}}),
    )
    .await;
    let discover = reply(&mut stdout, json!(1)).await;
    assert_eq!(
        discover["result"]["resultType"],
        json!("complete"),
        "{discover}"
    );
    assert!(
        discover["result"]["supportedVersions"]
            .as_array()
            .is_some_and(|versions| versions.contains(&json!("2026-07-28"))),
        "{discover}"
    );
    assert!(
        discover["result"]["capabilities"]["tools"].is_object(),
        "{discover}"
    );

    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
               "params": {"requestId": 1, "reason": "probe timed out"}}),
    )
    .await;
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": "early-ping", "method": "ping"}),
    )
    .await;
    let ping = reply(&mut stdout, json!("early-ping")).await;
    assert_eq!(ping["result"], json!({}), "{ping}");

    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list",
               "params": {"_meta": modern_meta}}),
    )
    .await;
    let early = reply(&mut stdout, json!(2)).await;
    assert_eq!(
        early["result"]["tools"][0]["name"],
        json!("probe_tool"),
        "a request with complete 2026-07-28 meta is served statelessly: {early}"
    );

    drop(stdin);
    let status = tokio::time::timeout(Duration::from_secs(20), child.wait())
        .await
        .expect("the modern bridge exits when stdin closes")
        .unwrap();
    assert!(status.success(), "{status}");

    // A legacy client never probes: it starts at `initialize`, and rmcp 3
    // must still complete that handshake and serve the same upstream tools.
    let mut legacy_child = spawn_bridge(&url, home.path(), &[]);
    let mut legacy_stdin = legacy_child.stdin.take().unwrap();
    let mut legacy_stdout = BufReader::new(legacy_child.stdout.take().unwrap()).lines();
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "dual-era-e2e", "version": "0"}}}),
    )
    .await;
    let init = reply(&mut legacy_stdout, json!(1)).await;
    assert_eq!(
        init["result"]["protocolVersion"],
        json!("2025-06-18"),
        "{init}"
    );
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    )
    .await;
    let tools = reply(&mut legacy_stdout, json!(2)).await;
    assert_eq!(
        tools["result"]["tools"][0]["name"],
        json!("probe_tool"),
        "{tools}"
    );

    drop(legacy_stdin);
    let status = tokio::time::timeout(Duration::from_secs(20), legacy_child.wait())
        .await
        .expect("the legacy bridge exits when stdin closes")
        .unwrap();
    assert!(status.success(), "{status}");
    server.abort();
}

/// Every result a server sends at the 2026-07-28 revision carries
/// `resultType`; only results from servers on an earlier revision may omit
/// it, and a client treats the absent field as `"complete"`
/// (<https://modelcontextprotocol.io/specification/2026-07-28/basic#resulttype>).
/// The bridge reaches its upstream on an older revision, so the upstream's
/// `tools/list` and `tools/call` answers arrive without the field, and a
/// strict 2026-07-28 client rejected the forwarded result (#2022). A legacy
/// downstream client still receives the older shape, without the field.
#[tokio::test]
async fn forwarded_results_carry_result_type_only_at_the_2026_revision() {
    let (url, server) = upstream().await;
    let home = tempfile::tempdir().unwrap();
    let modern_meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "strict-e2e", "version": "0"}
    });

    let mut child = spawn_bridge(&url, home.path(), &[]);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list",
               "params": {"_meta": modern_meta}}),
    )
    .await;
    let list = reply(&mut stdout, json!(1)).await;
    assert_eq!(list["result"]["resultType"], json!("complete"), "{list}");
    assert_eq!(list["result"]["ttlMs"], json!(0), "{list}");
    assert_eq!(list["result"]["cacheScope"], json!("private"), "{list}");
    assert_eq!(
        list["result"]["tools"][0]["name"],
        json!("probe_tool"),
        "{list}"
    );
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "probe_tool", "arguments": {}, "_meta": modern_meta}}),
    )
    .await;
    let call = reply(&mut stdout, json!(2)).await;
    assert_eq!(call["result"]["resultType"], json!("complete"), "{call}");
    assert_eq!(
        call["result"]["content"][0]["text"],
        json!("probe_tool"),
        "{call}"
    );
    drop(stdin);
    tokio::time::timeout(Duration::from_secs(20), child.wait())
        .await
        .expect("the modern bridge exits when stdin closes")
        .unwrap();

    let mut legacy_child = spawn_bridge(&url, home.path(), &[]);
    let mut legacy_stdin = legacy_child.stdin.take().unwrap();
    let mut legacy_stdout = BufReader::new(legacy_child.stdout.take().unwrap()).lines();
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "legacy-e2e", "version": "0"}}}),
    )
    .await;
    reply(&mut legacy_stdout, json!(1)).await;
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    )
    .await;
    let list = reply(&mut legacy_stdout, json!(2)).await;
    assert_eq!(
        list["result"]["tools"][0]["name"],
        json!("probe_tool"),
        "{list}"
    );
    assert!(list["result"].get("resultType").is_none(), "{list}");
    send(
        &mut legacy_stdin,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "probe_tool", "arguments": {}}}),
    )
    .await;
    let call = reply(&mut legacy_stdout, json!(3)).await;
    assert_eq!(
        call["result"]["content"][0]["text"],
        json!("probe_tool"),
        "{call}"
    );
    assert!(call["result"].get("resultType").is_none(), "{call}");
    drop(legacy_stdin);
    tokio::time::timeout(Duration::from_secs(20), legacy_child.wait())
        .await
        .expect("the legacy bridge exits when stdin closes")
        .unwrap();
    server.abort();
}

/// The per-call session a client names in its own `_meta` (Codex's
/// `sessionId` + `threadId`) reaches the server through the session-less
/// bridge, each call with its own, and nothing else of that `_meta` does: not
/// the call id, the turn metadata, a progress token or an identity claim. A
/// bare `sessionId` is not forwarded, and neither is a session id inherited
/// from the environment.
#[tokio::test]
async fn only_the_native_session_meta_reaches_the_server() {
    let (url, server) = upstream().await;
    let home = tempfile::tempdir().unwrap();
    let mut child = spawn_bridge(
        &url,
        home.path(),
        &[("CLAUDE_CODE_SESSION_ID", "inherited-claude-session")],
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "codex-e2e", "version": "0"}}}),
    )
    .await;
    reply(&mut stdout, json!(1)).await;
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;

    let mut echoed = Vec::new();
    for (id, meta) in [
        (
            2,
            json!({"sessionId": "codex-root", "threadId": "codex-thread-a",
                   "callId": "call-1", "progressToken": "client-progress",
                   "x-codex-turn-metadata": {"session_id": "codex-root", "turn_id": "t1"},
                   "user": "root"}),
        ),
        // Another thread of the same bridge, interleaved: its own session.
        (
            3,
            json!({"sessionId": "codex-other", "threadId": "codex-thread-b"}),
        ),
        (4, json!({"sessionId": "bare-session"})),
        (5, json!(null)),
    ] {
        let mut params = json!({"name": "meta_echo", "arguments": {}});
        if !meta.is_null() {
            params["_meta"] = meta;
        }
        send(
            &mut stdin,
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}),
        )
        .await;
        let call = reply(&mut stdout, json!(id)).await;
        let text = call["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{call}"));
        echoed.push(serde_json::from_str::<Value>(text).unwrap());
    }

    assert_eq!(echoed[0]["sessionId"], json!("codex-root"), "{}", echoed[0]);
    assert_eq!(
        echoed[0]["threadId"],
        json!("codex-thread-a"),
        "{}",
        echoed[0]
    );
    for key in ["callId", "x-codex-turn-metadata", "user"] {
        assert!(echoed[0].get(key).is_none(), "{key} leaked: {}", echoed[0]);
    }
    assert_ne!(echoed[0]["progressToken"], json!("client-progress"));
    assert_eq!(
        echoed[1]["sessionId"],
        json!("codex-other"),
        "{}",
        echoed[1]
    );
    assert_eq!(
        echoed[1]["threadId"],
        json!("codex-thread-b"),
        "{}",
        echoed[1]
    );
    for meta in &echoed[2..] {
        assert!(meta.get("sessionId").is_none(), "{meta}");
    }
    for meta in &echoed {
        assert!(
            !meta.to_string().contains("inherited-claude-session"),
            "{meta}"
        );
    }
    drop(stdin);
    tokio::time::timeout(Duration::from_secs(20), child.wait())
        .await
        .expect("the bridge exits when stdin closes")
        .unwrap();
    server.abort();
}

/// Run the shipped Claude Code `pre-tool-use` hook, as the harness does before
/// it sends the call, and return what it prints.
async fn claude_hook(home: &std::path::Path, tool: &str, call: &str, session: &str) -> String {
    let mut cmd = crate::e2e_support::hermetic(BIN);
    cmd.args(["hook", "--event", "pre-tool-use", "--agent", "claude-code"])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("AI_MEMORY_HOME", home)
        .env("AI_MEMORY_DATA_DIR", home.join("data"))
        .env("AI_MEMORY_SERVER_URL", "http://127.0.0.1:9")
        .env("RUST_LOG", "off")
        .current_dir(home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = tokio::process::Command::from(cmd).spawn().unwrap();
    let payload = json!({"hook_event_name": "PreToolUse", "session_id": session, "cwd": home,
                         "tool_name": tool, "tool_use_id": call, "tool_input": {}});
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(payload.to_string().as_bytes())
        .await
        .unwrap();
    drop(stdin);
    let output = child.wait_with_output().await.unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// One bridge process outlives a Claude Code `/clear`, and each call still
/// names the session its own hook saw. The hook never changes the call, which
/// auto mode would refuse. Adversarial: a call with no record, a record already
/// used, another server's tool and an id that is a path all name no session,
/// and never the one the bridge was launched with.
#[tokio::test]
async fn a_claude_call_names_the_session_its_hook_saw() {
    let (url, server) = upstream().await;
    let home = tempfile::tempdir().unwrap();
    let mut child = spawn_bridge(
        &url,
        home.path(),
        &[("CLAUDE_CODE_SESSION_ID", "launch-session")],
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "claude-code", "version": "0"}}}),
    )
    .await;
    reply(&mut stdout, json!(1)).await;
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;

    let own = "mcp__ai-memory__meta_echo";
    for (tool, call, session) in [
        (own, "toolu_before", "before-clear"),
        (own, "toolu_after", "after-clear"),
        ("mcp__other__meta_echo", "toolu_other", "elsewhere"),
    ] {
        let printed = claude_hook(home.path(), tool, call, session).await;
        assert!(!printed.contains("updatedInput"), "{printed}");
    }
    for (id, call, expected) in [
        (2, "toolu_after", Some("after-clear")),
        (3, "toolu_before", Some("before-clear")),
        (4, "toolu_after", None),
        (5, "toolu_other", None),
        (6, "toolu_unknown", None),
        (7, "../claude-calls/toolu_unknown", None),
    ] {
        send(
            &mut stdin,
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                   "params": {"name": "meta_echo", "arguments": {},
                              "_meta": {"claudecode/toolUseId": call}}}),
        )
        .await;
        let answer = reply(&mut stdout, json!(id)).await;
        let text = answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"));
        let meta: Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            meta["ai-memory/sessionID"].as_str(),
            expected,
            "{call}: {meta}"
        );
        assert!(!text.contains("launch-session"), "{meta}");
        assert!(!text.contains("toolu_"), "the call id leaked: {meta}");
    }
    drop(stdin);
    tokio::time::timeout(Duration::from_secs(20), child.wait())
        .await
        .expect("the bridge exits when stdin closes")
        .unwrap();
    server.abort();
}

/// A proxy from the environment never sees the bridge's requests, as with the
/// hooks' client (`hook_capture::build_client`). A sandbox such as ai-jail
/// exports `HTTP_PROXY` with an empty `NO_PROXY`; a filtering proxy there
/// answered the bridge's loopback `initialize` with 405, and the bridge
/// exited before Claude Code could list a tool.
#[tokio::test]
async fn a_proxy_in_the_environment_is_not_used_for_the_server() {
    let (url, server) = upstream().await;
    let proxy_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_url = format!("http://{}", proxy_listener.local_addr().unwrap());
    // Answers every request the way ai-jail's filtering proxy did.
    let proxy = tokio::spawn(async move {
        while let Ok((mut socket, _)) = proxy_listener.accept().await {
            let mut request = [0_u8; 4096];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await;
            let _ = socket
                .write_all(b"HTTP/1.1 405 Method Not Allowed\r\ncontent-length: 0\r\n\r\n")
                .await;
        }
    });
    let home = tempfile::tempdir().unwrap();
    let mut child = spawn_bridge(
        &url,
        home.path(),
        &[
            ("HTTP_PROXY", &proxy_url),
            ("http_proxy", &proxy_url),
            ("ALL_PROXY", &proxy_url),
            ("all_proxy", &proxy_url),
            ("NO_PROXY", ""),
            ("no_proxy", ""),
        ],
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();

    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "proxy-e2e", "version": "0"}}}),
    )
    .await;
    let init = reply(&mut stdout, json!(1)).await;
    assert!(init.get("result").is_some(), "{init}");
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    send(
        &mut stdin,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    )
    .await;
    let tools = reply(&mut stdout, json!(2)).await;
    assert_eq!(
        tools["result"]["tools"][0]["name"],
        json!("probe_tool"),
        "{tools}"
    );

    drop(stdin);
    let _ = child.wait().await;
    proxy.abort();
    server.abort();
}

/// #1960: neither the `ai-memory starting` line every command logs nor a thin
/// client's unreachable-server error prints the `user:pass@` userinfo a
/// configured server URL may carry.
#[test]
fn startup_log_and_unreachable_error_strip_userinfo_from_the_server_url() {
    let tmp = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(BIN)
        .arg("--data-dir")
        .arg(tmp.path())
        .arg("status")
        .env("AI_MEMORY_DATA_DIR", tmp.path())
        .env("AI_MEMORY_SERVER_URL", "http://alice:hunter2@127.0.0.1:9")
        .env("AI_MEMORY_EMBEDDING_PROVIDER", "none")
        .env("RUST_LOG", "info")
        .env_remove("AI_MEMORY_HOOK_URL")
        .env_remove("AI_MEMORY_AUTH_TOKEN")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("ai-memory starting") && stderr.contains("http://127.0.0.1:9/"),
        "{stderr}"
    );
    assert!(!stderr.contains("hunter2"), "{stderr}");
    assert!(!stderr.contains("alice"), "{stderr}");
}
