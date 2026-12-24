//! iii's functions as MCP tools in Claude Code
//! (tech-specs/2026-12-chat-tools): the server `iii-chat`, given
//! with `--mcp-config <file>` beside the person's own servers.
//!
//! The chat's key is in that file, in the worker's folder and readable by its
//! owner only. `${NAME}` in it would be no safer: a background session has its
//! daemon's environment, so the key would come through the settings file, just
//! as readable, and be in the environment of every command Claude Code runs.
//!
//! Checked on Claude Code 2.1.357:
//!
//! - The daemon saves the file's path, not what it says, and a session it
//!   starts again reads the file anew. So each start has a new key, and a
//!   running session keeps its own, through a restart of the worker too.
//! - A session whose file is not there does not start. The file stays, with no
//!   server in it, until its settings file goes (`settings.rs`).
//! - A server from this file stands in for one of the same name in a project's
//!   `.mcp.json` or among the person's servers, so [`ALLOW`] can only be about
//!   this one.
//!
//! An organization can keep other MCP servers out, with `managed-mcp.json` or
//! with the managed setting `disableSideloadFlags`. A session that brings one
//! then ends at once, and `--bg` says nothing of it: it prints its id and exits
//! 0 (measured with the setting; `managed-mcp.json` from its documentation). So
//! Claude Code is asked before a start ([`refuses_servers`]).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use iii_chat_tools::{CALL_TIMEOUT_MS, ChatTools, SERVER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cli::bg;
use crate::cli::config::Config;
use crate::cli::hooks;
use crate::cli::skip::managed_folder;
use crate::cli::worker::Worker;

pub(crate) const FLAG: &str = "--mcp-config";
/// Claude Code's rule for every tool of the server.
const ALLOW: &str = "mcp__iii-chat";

const SHELL_FALLBACK: &str =
    " If you don't have these tools, run `iii call <function::id> --json '{…}'` in your shell.";

/// What Claude Code says where only the organization brings MCP servers.
const REFUSALS: [&str; 2] = [
    "disableSideloadFlags",
    "cannot dynamically configure MCP servers when an enterprise MCP config",
];

fn is_refusal(said: &str) -> bool {
    REFUSALS.iter().any(|words| said.contains(words))
}

/// Asks Claude Code whether it starts with an MCP server of ours: a run in
/// print mode that goes on with a session that does not exist. It says no to
/// the server first, else that there is no such session, in a fraction of a
/// second. Checked on Claude Code 2.1.357: it sends no request, writes no
/// session and, told so, runs no hook. Any other answer, or none, is no refusal.
async fn refuses_servers(target: &Config) -> bool {
    // Neither the real address nor the key: the arguments are for all to read.
    let server = json!({ "type": "http", "url": "http://127.0.0.1:9/" });
    let args = [
        "-p".to_string(),
        "x".to_string(),
        "--resume".to_string(),
        "00000000-0000-4000-8000-000000000000".to_string(),
        "--settings".to_string(),
        json!({ "disableAllHooks": true }).to_string(),
        FLAG.to_string(),
        json!({ "mcpServers": { SERVER: server } }).to_string(),
    ];
    // In the worker's folder: a project's settings don't matter here.
    match bg::claude(target, Some(&target.state_dir), &args, ASK_TIMEOUT).await {
        Ok((_, said)) => is_refusal(&said),
        Err(error) => {
            tracing::debug!(%error, "Claude Code did not say whether it takes an MCP server");
            false
        }
    }
}

/// Claude Code may wait 5 s for the settings its organization's server has.
const ASK_TIMEOUT: Duration = Duration::from_secs(10);

/// A session starts with the tools: what holds for the key in its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    /// The harness runs its calls only where the approval gate decides, so
    /// Claude Code need not ask.
    pub gated: bool,
}

/// What a session that has the tools is told about iii, in place of
/// `turns::III_NOTE`. Claude Code keeps the prompt a conversation began with,
/// also when it later starts without the tools. `shell`: its shell reaches
/// this engine with `iii`; without, nothing sends it there, as `iii` could
/// find another engine.
pub(crate) fn note(session_id: &str, shell: bool) -> String {
    let fallback = match shell {
        true => SHELL_FALLBACK,
        false => "",
    };
    format!(
        r#"[Note from iii, the workspace this conversation runs in. The person did not write this note.]
The MCP server `{SERVER}` has this workspace's functions: `iii_search` finds them, `iii_describe` says what they take, `iii_call` runs one. When an answer says that a call is waiting, ask `iii_result` for it and never send the call again.{fallback}
- This conversation's iii session id is `{session_id}`: pass it as `session_id` where a function asks for this conversation.
- Never restart `provider-claude-code` or the whole project, nor call `compose::update`, `compose::down` or `compose::stop`: that can end this conversation.
- Use this engine unless the person asks for another, and never start one on your own.
Use these only when the person's request is about iii or needs one of its functions."#
    )
}

/// Whether `harness.claude_args` bring MCP servers of the person's own: one
/// of the same name there could stand in for ours, and the rule would be about it.
pub(crate) fn brings_servers(claude_args: &[String]) -> bool {
    (claude_args.iter()).any(|arg| arg == FLAG || arg.starts_with("--mcp-config="))
}

/// Claude Code need not ask about the tools as well: only where the approval
/// gate does, and never in an agent's sub-agent (`delegated.rs`).
pub(crate) fn allow(settings: &mut Value) {
    settings["permissions"]["allow"] = json!([ALLOW]);
}

fn config(tools: Option<&ChatTools>) -> Value {
    let servers = match tools {
        Some(tools) => json!({ SERVER: {
            "type": "http",
            "url": tools.url,
            "headers": { "Authorization": tools.key.bearer() },
        }}),
        None => json!({}),
    };
    json!({ "mcpServers": servers })
}

impl Worker {
    /// Before Claude Code starts for the conversation `id` on `target`: a new
    /// key in its file, or none there when there are no tools to have.
    pub(crate) async fn give_chat_tools(
        self: &Arc<Self>,
        id: &str,
        target: &Config,
    ) -> Option<Given> {
        let mut offered = self.offer_chat_tools(id).await;
        let had = self.with(id, |s| s.launch.as_ref().is_some_and(|l| l.tools.is_some()));
        if (offered.is_some() || had == Some(true))
            && !self.mcp_is_managed()
            && refuses_servers(target).await
        {
            tracing::warn!(session = %id, "Claude Code takes no MCP servers but its organization's: it starts without iii's tools, and so do later ones");
            self.mcp_refused.store(true, Ordering::SeqCst);
            if offered.take().is_some() {
                self.end_chat_key(id).await;
            }
        }
        let asks = self.ask_again(id);
        let Some(tools) = offered else {
            self.take_chat_tools(id, had == Some(true)).await;
            return None;
        };
        if let Err(error) = asks.and_then(|()| self.write_mcp_config(id, Some(&tools))) {
            tracing::warn!(session = %id, error = format!("{error:#}"), "writing Claude Code's MCP configuration failed: it starts without iii's tools");
            self.end_chat_tools(id).await;
            return None;
        }
        let given = Given { gated: tools.gated };
        if self.record_gated(id, given.gated).is_none() {
            // Deleted meanwhile, before its key was there to end.
            self.end_chat_tools(id).await;
            return None;
        }
        self.save_state();
        Some(given)
    }

    /// Notes what holds for the key in the file, for a conversation that
    /// started with one. `None`: it was deleted.
    fn record_gated(&self, id: &str, gated: bool) -> Option<()> {
        self.with(id, |s| {
            if let Some(had) = s.launch.as_mut().and_then(|l| l.tools.as_mut()) {
                had.gated = gated;
            }
        })
    }

    /// The settings stop allowing the tools before their file changes: the
    /// rule was for the key before, and the start that writes the settings
    /// anew may not come that far. By the settings themselves: the start that
    /// wrote the rule may have left no record.
    fn ask_again(&self, id: &str) -> anyhow::Result<()> {
        self.record_gated(id, false);
        let file = self.config.conversation_settings_file(id);
        let settings = std::fs::read(&file).ok();
        let settings = settings.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
        let Some(mut settings) = settings else {
            return Ok(());
        };
        let permissions = settings
            .get_mut("permissions")
            .and_then(Value::as_object_mut);
        match permissions.and_then(|permissions| permissions.remove("allow")) {
            Some(_) => hooks::write_settings(&file, &settings),
            None => Ok(()),
        }
    }

    async fn offer_chat_tools(&self, id: &str) -> Option<ChatTools> {
        if !self.config.iii_cli {
            return None;
        }
        let offered = if self.mcp_is_managed() {
            Err("Claude Code takes no MCP servers but its organization's".to_string())
        } else {
            let call = |function, payload| self.call(function, payload, CALL_TIMEOUT_MS);
            iii_chat_tools::offer(id, call).await
        };
        offered
            .inspect_err(
                |why| tracing::info!(session = %id, %why, "Claude Code starts without iii's tools"),
            )
            .ok()
    }

    /// Whether it is known that Claude Code would not start with a server of
    /// ours.
    pub(crate) fn mcp_is_managed(&self) -> bool {
        self.mcp_refused.load(Ordering::SeqCst)
            || managed_folder().join("managed-mcp.json").exists()
    }

    /// There are no tools to have. A key may still be in the file, also from a
    /// start that did not come to its end; and the file must be there for a
    /// session that started with it.
    async fn take_chat_tools(&self, id: &str, had: bool) {
        let file = std::fs::read_to_string(self.config.conversation_mcp_file(id));
        if file.is_ok_and(|text| text.contains("Authorization")) {
            self.end_chat_tools(id).await;
        } else if had {
            self.clear_mcp_config(id);
        }
    }

    fn write_mcp_config(&self, id: &str, tools: Option<&ChatTools>) -> anyhow::Result<()> {
        hooks::write_settings(&self.config.conversation_mcp_file(id), &config(tools))
    }

    /// The conversation's sessions have no tools any more, while it goes on:
    /// its key ends, and leaves the file.
    pub(crate) async fn end_chat_tools(&self, id: &str) {
        self.clear_mcp_config(id);
        self.end_chat_key(id).await;
    }

    /// Takes the key out of the conversation's file. All there is to do for a
    /// deleted conversation: the harness ends its key.
    pub(crate) fn clear_mcp_config(&self, id: &str) {
        if let Err(error) = self.write_mcp_config(id, None) {
            tracing::warn!(session = %id, error = format!("{error:#}"), "taking the chat's key out of Claude Code's MCP configuration failed");
        }
    }

    async fn end_chat_key(&self, id: &str) {
        let call = |function, payload| self.call(function, payload, CALL_TIMEOUT_MS);
        if let Err(error) = iii_chat_tools::revoke(id, call).await {
            tracing::debug!(session = %id, %error, "the chat's key was not ended");
        }
    }

    /// At the boot: a conversation whose file went (the folder was cleaned)
    /// could not start again.
    pub(crate) fn restore_mcp_configs(&self) {
        let missing: Vec<String> = (self.world().sessions.values())
            .filter(|s| s.launch.as_ref().is_some_and(|l| l.tools.is_some()))
            .map(|s| s.session_id.clone())
            .filter(|id| !self.config.conversation_mcp_file(id).exists())
            .collect();
        for id in missing {
            if let Err(error) = self.write_mcp_config(&id, None) {
                tracing::warn!(session = %id, error = format!("{error:#}"), "writing Claude Code's MCP configuration failed; its next start tries again");
            }
        }
    }
}

#[cfg(test)]
mod tests;
