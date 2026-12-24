//! iii's functions as MCP tools for the agent of a chat
//! (tech-specs/2026-12-chat-tools): the server its session is opened with, and
//! what the agent is told ([`Note`]). The server is an address of this worker's
//! own ([`Door`]), without a key: only the processes the agent had before it
//! opened its session get in there.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use iii_chat_tools::door::{self, Call, Door, Expected, Listen, Place};
use iii_chat_tools::{CALL_TIMEOUT_MS, SERVER};
use iii_connection_owner::Process;
use serde_json::{Value, json};

use crate::cache::AgentCaps;
use crate::handoff::Omitted;
use crate::manager::Manager;
use crate::process::AgentProcess;
use crate::turn::{NOTE_HEAD, NOTE_TAIL, NOTE_TAIL_BEFORE_CONTEXT};

const RULE: &str =
    "Use these only when the person's request is about iii or needs one of its functions.";

/// For every reply, so it comes after the sentence that limits the rest to iii.
pub(crate) const FILES: &str = "In every reply, link each file you name by its absolute path, with the line if you know it, so the person can open it: [retry.ts:47](/abs/path/retry.ts:47), a range as :47-51, a space as %20.";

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

impl Manager {
    /// Where agents reach iii's tools, opened when the first one needs it.
    fn door(&self) -> Option<&Door> {
        if !self.gives_tools() {
            return None;
        }
        let open = || {
            if let Err(why) = door::supported() {
                tracing::warn!("{why}");
                return None;
            }
            let given = &self.options.listen;
            let given = given.lock().unwrap_or_else(PoisonError::into_inner).take();
            let host = self.host().clone();
            let call: Call = Arc::new(move |function, payload| {
                let host = host.clone();
                Box::pin(async move { host.call(function, payload, CALL_TIMEOUT_MS).await })
            });
            // Its own port needs no memory: no agent outlives this worker.
            Door::open(given.unwrap_or(Listen::Own(None)), call)
                .inspect_err(|why| tracing::error!(%why, "agents start without iii's tools"))
                .ok()
        };
        self.door.get_or_init(open).as_ref()
    }
}

/// The chat's own address of iii's tools; `None` when they are off, the agent
/// `key` takes no HTTP server or there are none to have, and the agent starts
/// without. Called once `process` answered `initialize` and before it opens a
/// session: until then nothing of the project's runs in it.
pub(crate) async fn offer(
    manager: &Manager,
    key: &str,
    session_id: &str,
    process: &AgentProcess,
    caps: &AgentCaps,
) -> Option<Arc<Place>> {
    let door = manager.door()?;
    if !caps.mcp_http {
        tracing::info!(agent = %key, "the agent takes no MCP servers over HTTP, so it starts without iii's tools");
        return None;
    }
    let agent = process.pid().and_then(Process::now)?;
    let place = Arc::new(door.place(session_id, None, only_these(family(agent).await), None));
    match place.renew().await {
        Ok(_) => Some(place),
        Err(why) => {
            tracing::info!(agent = %key, %why, "the agent starts without iii's tools");
            None
        }
    }
}

/// The agent as it is now: a command such as `npx` starts the real program as
/// its child, and that one may start another.
async fn family(agent: Process) -> Vec<Process> {
    let family = tokio::task::spawn_blocking(move || agent.family());
    family.await.unwrap_or_default()
}

/// Exactly these processes, and never what they start later: a server from the
/// project's settings, or a command the agent runs, descends from the agent too.
fn only_these(processes: Vec<Process>) -> Expected {
    Arc::new(move || {
        let running = processes.iter().filter(|process| process.is_running());
        let running: Vec<Process> = running.cloned().collect();
        Box::pin(async move { running })
    })
}

/// The entry of `mcpServers`, the same in ACP versions 1 and 2.
pub(crate) fn server(place: &Arc<Place>) -> Value {
    json!({"type": "http", "name": SERVER, "url": place.url(), "headers": []})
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
            "content": [{"type": "text", "text": self.text("", "")}],
        })
    }

    /// In place of [`crate::turn::iii_cli_note`].
    pub fn first(&self) -> String {
        self.text("", &format!("\n{NOTE_TAIL}"))
    }

    /// In place of [`crate::turn::iii_cli_note_before_context`].
    pub fn before_context(&self, omitted: Option<&Omitted>) -> String {
        let hint = omitted.map(range_hint).unwrap_or_default();
        self.text(&hint, &format!("\n{NOTE_TAIL_BEFORE_CONTEXT}"))
    }

    fn text(&self, hint: &str, tail: &str) -> String {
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
{hint}{RULE}
{FILES}{tail}"#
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_are_shorter_and_can_be_taken_off_again() {
        let id = "s_0123456789abcdef0123456789abcdef";
        let turn_idle = Duration::from_secs(900);
        let told = Note {
            session_id: id,
            turn_idle,
            shell: true,
        };
        let note = told.first();
        assert!(
            note.len() * 3 < crate::turn::iii_cli_note(turn_idle).len() * 2,
            "{}",
            note.len()
        );
        assert!(note.starts_with(NOTE_HEAD) && note.ends_with(NOTE_TAIL));
        let omitted = Omitted {
            count: 7,
            from_entry_id: "e_a".into(),
            to_entry_id: "e_b".into(),
        };
        let before = told.before_context(Some(&omitted));
        assert!(before.ends_with(NOTE_TAIL_BEFORE_CONTEXT));
        assert!(before.contains("leaves out 7 items") && before.contains("`e_b`"));
        for note in [note, before] {
            let left = crate::history::strip_iii(&format!("{note}\nhi"));
            assert_eq!(left, "hi");
            assert!(!note.contains("$III_SESSION_ID"));
        }
    }
}
