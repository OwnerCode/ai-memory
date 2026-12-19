//! Native session ids an MCP client sends in a request's `_meta`.
//!
//! Some clients name the lifecycle session a tool call belongs to in the
//! request `_meta` of every `tools/call`, with the same id their hooks report.
//! The server reads it as a routing-only coordinate (never an identity), and
//! the stdio bridge forwards exactly these keys upstream: rmcp moves a received
//! `_meta` out of the request, so without this the bridge drops it.
//!
//! - OpenCode 2 (2.0.4+): `ai.opencode/sessionID`.
//! - Codex (0.177+): `sessionId`, always sent together with `threadId` by
//!   `with_mcp_tool_call_ids_meta`
//!   (<https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/core/src/mcp_tool_call.rs>).
//!   `sessionId` is the root thread's id, the `session_id` Codex's hooks
//!   report, so a subagent's calls land in its parent's session. `sessionId`
//!   alone is too generic a key to read as Codex's, so both must be strings.
//! - Claude Code (2.1.353): `claudecode/toolUseId`, which names the call and not
//!   the session. The bridge looks the session up in what the hook recorded for
//!   that call and sends it as `ai-memory/sessionID`.
//!
//! Both sides use the rules here, so the bridge forwards what the server reads.
//!
//! A client that sends neither a header nor `_meta` can still name its session
//! in the call's own arguments, under [`SESSION_ARGUMENT`]: the native
//! `pre-tool-use` hook adds it for harnesses that let a hook rewrite a tool's
//! input. A model can write that argument too, so the server reads it last.

use rmcp::model::{JsonObject, RequestMetaObject};

/// Reserved tool argument naming the caller's lifecycle session. No tool
/// declares it; the server removes it before dispatch.
pub const SESSION_ARGUMENT: &str = "_ai_memory_session_id";

const OPENCODE_SESSION_KEY: &str = "ai.opencode/sessionID";
const CODEX_SESSION_KEY: &str = "sessionId";
const CODEX_THREAD_KEY: &str = "threadId";
const CLAUDE_CALL_KEY: &str = "claudecode/toolUseId";
const BRIDGE_SESSION_KEY: &str = "ai-memory/sessionID";

fn non_blank<'a>(meta: &'a RequestMetaObject, key: &str) -> Option<&'a str> {
    meta.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

/// The session `meta` names, trimmed: OpenCode's key first, then Codex's
/// `sessionId` when a `threadId` accompanies it, then the bridge's own.
#[must_use]
pub fn session_id(meta: &RequestMetaObject) -> Option<&str> {
    non_blank(meta, OPENCODE_SESSION_KEY)
        .or_else(|| {
            non_blank(meta, CODEX_THREAD_KEY)?;
            non_blank(meta, CODEX_SESSION_KEY)
        })
        .or_else(|| non_blank(meta, BRIDGE_SESSION_KEY))
}

/// The id Claude Code gives this call, the `tool_use_id` its hooks report.
#[must_use]
pub fn claude_call_id(meta: &RequestMetaObject) -> Option<&str> {
    non_blank(meta, CLAUDE_CALL_KEY)
}

/// A `_meta` naming `session`, for a bridge that looked it up itself.
#[must_use]
pub fn naming(session: String) -> RequestMetaObject {
    let mut meta = RequestMetaObject::new();
    meta.insert(BRIDGE_SESSION_KEY.to_owned(), session.into());
    meta
}

/// Remove [`SESSION_ARGUMENT`] from a call's arguments and return the session
/// it names, trimmed. Anything but a non-blank string names none.
pub fn take_argument(arguments: Option<&mut JsonObject>) -> Option<String> {
    let value = arguments?.remove(SESSION_ARGUMENT)?;
    let session = value.as_str()?.trim();
    (!session.is_empty()).then(|| session.to_owned())
}

/// Only the keys of `meta` that [`session_id`] reads, for a bridge to forward
/// upstream; `None` when `meta` names no session. Everything else stays
/// behind: protocol-revision fields belong to the downstream leg, and progress
/// tokens, call ids and turn metadata mean nothing to the server.
#[must_use]
pub fn forwardable(meta: &RequestMetaObject) -> Option<RequestMetaObject> {
    session_id(meta)?;
    let mut forwarded = RequestMetaObject::new();
    for key in [
        OPENCODE_SESSION_KEY,
        CODEX_SESSION_KEY,
        CODEX_THREAD_KEY,
        BRIDGE_SESSION_KEY,
    ] {
        if let Some(value) = meta.get(key).filter(|value| value.is_string()) {
            forwarded.insert(key.to_owned(), value.clone());
        }
    }
    Some(forwarded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(value: serde_json::Value) -> RequestMetaObject {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn reads_opencode_and_the_codex_pair_only() {
        for (value, expected) in [
            (
                serde_json::json!({"ai.opencode/sessionID": " ses_1 "}),
                Some("ses_1"),
            ),
            (
                serde_json::json!({"sessionId": " root ", "threadId": "child"}),
                Some("root"),
            ),
            // OpenCode's key outranks a Codex pair in the same `_meta`.
            (
                serde_json::json!({"ai.opencode/sessionID": "ses_1",
                                   "sessionId": "root", "threadId": "child"}),
                Some("ses_1"),
            ),
            // A bare `sessionId`, without Codex's `threadId`, is not Codex's.
            (serde_json::json!({"sessionId": "root"}), None),
            (
                serde_json::json!({"sessionId": "root", "threadId": " "}),
                None,
            ),
            (
                serde_json::json!({"sessionId": "root", "threadId": 7}),
                None,
            ),
            (
                serde_json::json!({"sessionId": 7, "threadId": "child"}),
                None,
            ),
            (
                serde_json::json!({"sessionId": "  ", "threadId": "child"}),
                None,
            ),
            (
                serde_json::json!({"sessionID": "root", "threadId": "child"}),
                None,
            ),
            (serde_json::json!({}), None),
        ] {
            assert_eq!(session_id(&meta(value.clone())), expected, "{value}");
        }
    }

    #[test]
    fn a_claude_call_id_is_not_a_session() {
        let call = meta(serde_json::json!({"claudecode/toolUseId": "toolu_1"}));
        assert_eq!(claude_call_id(&call), Some("toolu_1"));
        assert_eq!(session_id(&call), None);
        assert!(forwardable(&call).is_none());
        assert_eq!(session_id(&naming("live".to_owned())), Some("live"));
    }

    #[test]
    fn forwards_only_the_session_keys() {
        let received = meta(serde_json::json!({
            "sessionId": "root",
            "threadId": "child",
            "callId": "call-1",
            "x-codex-turn-metadata": {"session_id": "root", "turn_id": "turn-1"},
            "progressToken": "p-1",
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "user": "root",
        }));
        let forwarded = forwardable(&received).unwrap();
        assert_eq!(
            serde_json::to_value(&forwarded).unwrap(),
            serde_json::json!({"sessionId": "root", "threadId": "child"})
        );
        assert_eq!(session_id(&forwarded), Some("root"));

        // Nothing is forwarded for a `_meta` that names no session, so a
        // generic `sessionId` cannot ride along on its own.
        for value in [
            serde_json::json!({"sessionId": "root", "callId": "call-1"}),
            serde_json::json!({"progressToken": "p-1"}),
        ] {
            assert!(forwardable(&meta(value.clone())).is_none(), "{value}");
        }
    }
}
