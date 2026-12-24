//! What the program on the other end does with a tool list and a long call.
//!
//! Looked up in December 2026:
//!
//! - Claude Code 2.1.357 (its documentation): re-reads the list on
//!   `notifications/tools/list_changed`, also with `-p`. An answer has to start
//!   within 60 s, and after two minutes a call moves to the background.
//! - Codex 0.179.0 (its source): keeps the list it has, because its feature
//!   `mcp_tool_list_changed` is off by default. A call may take 300 s, in
//!   versions up to 0.100 only 60 s, and progress does not extend it.
//! - The MCP TypeScript SDK, and with it many other clients: 60 s for a call.

use serde_json::Value;

/// How long one request waits for the harness. With what comes on top it stays
/// under a minute, and the harness itself waits no longer than 50 s.
pub(super) const WAIT_MS: u64 = 45_000;

/// Whether described functions can become tools during a chat, by the name the
/// client gives itself in `initialize`.
pub(super) fn reloads_tools(params: &Value) -> bool {
    params["clientInfo"]["name"] == "claude-code"
}
