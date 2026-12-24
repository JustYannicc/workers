//! iii's functions as MCP tools for the agent of a chat
//! (tech-specs/2026-12-chat-tools): the server its session is opened with, and
//! what the agent is told ([`Note`]). The key is made each time the agent
//! session is opened or reopened, and after that turn only the agent has it.

use std::time::Duration;

use iii_chat_tools::{CALL_TIMEOUT_MS, ChatTools, SERVER};
use serde_json::{Value, json};

use crate::cache::AgentCaps;
use crate::handoff::Omitted;
use crate::host::Host;
use crate::turn::{NOTE_HEAD, NOTE_TAIL, NOTE_TAIL_BEFORE_CONTEXT};

const RULE: &str =
    "Use these only when the person's request is about iii or needs one of its functions.";

/// The first note stays in the conversation when the agent is reopened
/// without the tools.
const SHELL_FALLBACK: &str =
    " If you don't have these tools, run `iii call <function::id> --json '{…}'` in your shell.";

fn wait_in_shell(turn_idle: Duration) -> String {
    let limit = turn_idle.as_millis();
    let bound = limit / 2;
    format!(
        "- Wait for the next call of a function in your shell, in the same turn: `iii observe <function::id> --once --timeout-ms <ms>`. This turn ends when you send nothing for {limit} ms, so keep `--timeout-ms` at most {bound} and run it again when it times out.\n"
    )
}

/// The chat's tools, its new key registered; `None` when the agent `key` takes
/// no HTTP server or there are none to have, and the agent starts without.
pub(crate) async fn offer(
    host: &dyn Host,
    key: &str,
    session_id: &str,
    caps: &AgentCaps,
) -> Option<ChatTools> {
    if !caps.mcp_http {
        tracing::info!(agent = %key, "the agent takes no MCP servers over HTTP, so it starts without iii's tools");
        return None;
    }
    let call = |function, payload| host.call(function, payload, CALL_TIMEOUT_MS);
    iii_chat_tools::offer(session_id, call)
        .await
        .inspect_err(
            |why| tracing::info!(agent = %key, %why, "the agent starts without iii's tools"),
        )
        .ok()
}

/// The entry of `mcpServers`, the same in ACP versions 1 and 2.
pub(crate) fn server(tools: &ChatTools) -> Value {
    json!({
        "type": "http",
        "name": SERVER,
        "url": tools.url,
        "headers": [{"name": "Authorization", "value": tools.key.bearer()}],
    })
}

/// No agent has the chat's key: it ends. Waited for, so that it cannot end a
/// later one. The harness itself ends the key of a chat that moves or goes.
pub(crate) async fn end(host: &dyn Host, session_id: &str) {
    let call = |function, payload| host.call(function, payload, CALL_TIMEOUT_MS);
    if let Err(error) = iii_chat_tools::revoke(session_id, call).await {
        tracing::debug!(%session_id, %error, "the chat's key was not ended");
    }
}

/// What an agent that has the tools is told about iii.
pub struct Note<'a> {
    pub session_id: &'a str,
    /// How long a silent agent keeps its turn.
    pub turn_idle: Duration,
    /// The agent's shell reaches this engine with `iii`. Without, nothing
    /// sends the agent there: `iii` could find another engine.
    pub shell: bool,
}

impl Note<'_> {
    /// In place of [`crate::turn::iii_cli_system_prompt`].
    pub fn system_prompt(&self) -> Value {
        json!({
            "mode": "append",
            "content": [{"type": "text", "text": self.with_tail(RULE)}],
        })
    }

    /// In place of [`crate::turn::iii_cli_note`].
    pub fn first(&self) -> String {
        self.with_tail(&format!("{RULE} {NOTE_TAIL}"))
    }

    /// In place of [`crate::turn::iii_cli_note_before_context`].
    pub fn before_context(&self, omitted: Option<&Omitted>) -> String {
        let hint = omitted.map(range_hint).unwrap_or_default();
        self.with_tail(&format!("{hint}{RULE} {NOTE_TAIL_BEFORE_CONTEXT}"))
    }

    fn with_tail(&self, tail: &str) -> String {
        let id = self.session_id;
        let (fallback, wait) = match self.shell {
            true => (SHELL_FALLBACK, wait_in_shell(self.turn_idle)),
            false => ("", String::new()),
        };
        format!(
            r#"{NOTE_HEAD}
The MCP server `{SERVER}` has this workspace's functions: `iii_search` finds them, `iii_describe` says what they take, `iii_call` runs one. When an answer says that a call is waiting, ask `iii_result` for it and never send the call again.{fallback}
- This conversation's iii session id is `{id}`: pass it as `session_id` where a function asks for this conversation.
- Run a sub-agent on iii's own harness: `harness::spawn` with `task`, `model`, `parent_session_id` `{id}` and `display` `{{"name": "<two or three words>"}}`. When its `report` is `all`, its final reply comes to you as a new message. Otherwise observe its end as below.
- To be notified when another session's turn ends, call `harness::observe` with `session_id` `{id}`, `function_id` `session::on-status-changed` and `filters` `{{"input.session_id": {{"$eq": "<that session>"}}, "input.previous_status": {{"$eq": "working"}}, "input.status": {{"$in": ["done", "error"]}}}}`, before you send to it. Then read `harness::status` with `verbose` true: `result` is final only when `status` is `completed`, `failed` or `cancelled` and `observing` is false; otherwise observe again. End an observer you no longer need with `harness::unobserve`.
{wait}- The full guide to iii: `directory::skills::get` with `id` `iii`.
- `compose::status`, `compose::add`, `compose::remove` and `compose::restart` manage the workers that provide these functions. Say what you are about to change first, and always name one `container` to restart. Never restart `acp-client`, nor call `compose::update`, `compose::down` or `compose::stop`: that can end this conversation.
{tail}"#
        )
    }
}

fn range_hint(omitted: &Omitted) -> String {
    let Omitted {
        count,
        from_entry_id: from,
        to_entry_id: to,
    } = omitted;
    format!(
        "- The earlier part below leaves out {count} items. Read them whole with `session::messages-range`: `from_entry_id` `{from}`, `to_entry_id` `{to}`, `include_image_data` false (it answers in pages: pass its `next_cursor` as `cursor`).\n"
    )
}
