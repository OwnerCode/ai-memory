//! The live Claude Code session behind each ai-memory MCP call.
//!
//! A stdio MCP server keeps the `CLAUDE_CODE_SESSION_ID` it was launched with
//! (<https://code.claude.com/docs/en/env-vars>), so after a `/clear` or
//! `/resume` the bridge cannot tell the session from its environment. The
//! `pre-tool-use` hook can, but it must not write the id into the call as it
//! does for Grok: auto mode refuses a call whose input a hook changed after
//! reviewing it.
//!
//! Both sides see the same call id instead: the hook as `tool_use_id`
//! (<https://code.claude.com/docs/en/hooks>), the bridge as
//! `claudecode/toolUseId` in the request `_meta` (sent by 2.1.353; not a
//! documented key). Claude Code waits for the hook before it sends the call, so
//! the hook leaves `call id -> session` in the data dir and the bridge takes it.
//! With no record the call names no session; nothing is guessed.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_memory_core::AgentKind;
use ai_memory_hooks::HookEvent;

const TOOL_PREFIX: &str = "mcp__ai-memory__";
/// Records of calls that never ran (denied, interrupted) are dropped after
/// this, which still covers a permission prompt left open for hours.
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// One ai-memory call and the session that makes it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClaudeCall {
    call_id: String,
    session_id: String,
}

impl ClaudeCall {
    /// The call a hook payload announces, or `None` when it is not Claude Code
    /// about to call an ai-memory tool.
    pub(crate) fn from_hook(agent: AgentKind, event: HookEvent, payload: &str) -> Option<Self> {
        if agent != AgentKind::ClaudeCode || event != HookEvent::PreToolUse {
            return None;
        }
        let json: serde_json::Value =
            serde_json::from_str(payload.trim_start_matches('\u{feff}')).ok()?;
        let text = |key: &str| json.get(key)?.as_str().map(str::trim);
        if !text("tool_name")?.starts_with(TOOL_PREFIX) {
            return None;
        }
        let call_id = text("tool_use_id").filter(|id| is_file_name(id))?;
        let session_id = text("session_id").filter(|id| !id.is_empty())?;
        Some(Self {
            call_id: call_id.to_owned(),
            session_id: session_id.to_owned(),
        })
    }

    /// Leave the record for the bridge. Best effort: without it the call still
    /// runs, only unnamed.
    pub(crate) fn store(&self, data_dir: &Path) {
        let dir = records_dir(data_dir);
        if let Err(error) = super::path_util::create_private_dir(&dir) {
            tracing::debug!(%error, "creating the Claude call record directory failed");
            return;
        }
        drop_stale(&dir, MAX_AGE);
        let path = dir.join(&self.call_id);
        if let Err(error) = ai_memory_wiki::write_atomic(&path, self.session_id.as_bytes()) {
            tracing::debug!(%error, "recording the Claude call's session failed");
        }
    }
}

/// The session recorded for `call_id`, removing the record.
pub(crate) fn take(data_dir: &Path, call_id: &str) -> Option<String> {
    if !is_file_name(call_id) {
        return None;
    }
    let path = records_dir(data_dir).join(call_id);
    let session = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let session = session.trim();
    (!session.is_empty()).then(|| session.to_owned())
}

fn records_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("hook-state").join("claude-calls")
}

/// The id comes from outside and names a file, so only Claude's own alphabet
/// passes: no separator, dot, drive or stream.
fn is_file_name(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn drop_stale(dir: &Path, max_age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > max_age));
        if stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(tool: &str, call: &str, session: &str) -> String {
        serde_json::json!({"tool_name": tool, "tool_use_id": call, "session_id": session})
            .to_string()
    }

    #[test]
    fn only_a_claude_ai_memory_call_is_recorded() {
        let tool = "mcp__ai-memory__memory_query";
        let (claude, pre) = (AgentKind::ClaudeCode, HookEvent::PreToolUse);
        assert_eq!(
            ClaudeCall::from_hook(claude, pre, &payload(tool, "toolu_1", "live")),
            Some(ClaudeCall {
                call_id: "toolu_1".into(),
                session_id: "live".into(),
            })
        );
        for (agent, event, body) in [
            (AgentKind::Grok, pre, payload(tool, "toolu_1", "live")),
            (
                claude,
                HookEvent::PostToolUse,
                payload(tool, "toolu_1", "live"),
            ),
            (claude, pre, payload("Bash", "toolu_1", "live")),
            (
                claude,
                pre,
                payload("mcp__other__memory_query", "toolu_1", "live"),
            ),
            (claude, pre, payload(tool, "toolu_1", " ")),
            (claude, pre, payload(tool, "", "live")),
            (claude, pre, payload(tool, "../toolu_1", "live")),
            (claude, pre, "not json".to_owned()),
        ] {
            assert_eq!(ClaudeCall::from_hook(agent, event, &body), None, "{body}");
        }
    }

    #[test]
    fn a_record_is_taken_once_and_only_by_its_own_call() {
        let tmp = tempfile::tempdir().unwrap();
        for (call_id, session_id) in [("toolu_a", "one"), ("toolu_b", "two")] {
            ClaudeCall {
                call_id: call_id.into(),
                session_id: session_id.into(),
            }
            .store(tmp.path());
        }
        assert_eq!(take(tmp.path(), "toolu_c"), None);
        assert_eq!(take(tmp.path(), "toolu_b").as_deref(), Some("two"));
        assert_eq!(take(tmp.path(), "toolu_b"), None);
        assert_eq!(take(tmp.path(), "toolu_a").as_deref(), Some("one"));
    }

    #[test]
    fn a_call_id_never_reaches_another_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = records_dir(tmp.path());
        fs::create_dir_all(&dir).unwrap();
        let outside = dir.parent().unwrap().join("secret");
        fs::write(&outside, "kept").unwrap();
        for id in ["../secret", "..\\secret", ".", "", "a:b", "a/b"] {
            assert_eq!(take(tmp.path(), id), None, "{id}");
        }
        assert_eq!(fs::read_to_string(&outside).unwrap(), "kept");
    }

    #[test]
    fn records_of_calls_that_never_ran_are_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("toolu_old"), "gone").unwrap();
        drop_stale(tmp.path(), MAX_AGE);
        assert!(tmp.path().join("toolu_old").exists());
        std::thread::sleep(Duration::from_millis(20));
        drop_stale(tmp.path(), Duration::ZERO);
        assert!(!tmp.path().join("toolu_old").exists());
    }
}
