//! iii's functions as MCP tools in Claude Code
//! (tech-specs/2026-12-chat-tools): the server `iii-chat`, given with
//! `--mcp-config <file>` beside the person's own servers.
//!
//! The file names an address of this worker's own and no key ([`Door`]). Only
//! the conversation's session gets in there (`chat_tools/session.rs`), and the
//! worker adds the chat's key to what it sends.
//!
//! Checked on Claude Code 2.1.357:
//!
//! - The daemon saves the file's path, not what it says, and a session it
//!   starts again reads the file anew.
//! - A session whose file is not there does not start. The file stays, with no
//!   server in it, until its settings file goes (`settings.rs`).
//! - A server from this file stands in for one of the same name in a project's
//!   `.mcp.json` or among the person's servers, so [`ALLOW`] can only be about
//!   this one.
//! - The session's own process also sends what a project's files tell it to: an
//!   event to a hook's address, a tool call of a hook. Neither is let through:
//!   the calls of its model carry [`MARK`], and a hook's don't.
//!
//! An organization can keep other MCP servers out, with `managed-mcp.json` or
//! with the managed setting `disableSideloadFlags`. A session that brings one
//! then ends at once, and `--bg` says nothing of it: it prints its id and exits
//! 0 (measured with the setting; `managed-mcp.json` from its documentation). So
//! Claude Code is asked before a start ([`refuses_servers`]).

mod session;
mod stop;

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use iii_chat_tools::door::{self, Call, Door, Listen, Place};
use iii_chat_tools::{CALL_TIMEOUT_MS, SERVER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::session::Session;
use crate::cli::bg;
use crate::cli::config::Config;
use crate::cli::hooks;
use crate::cli::skip::managed_folder;
use crate::cli::worker::Worker;

pub(crate) const FLAG: &str = "--mcp-config";
/// Claude Code's rule for every tool of the server.
const ALLOW: &str = "mcp__iii-chat";

/// What Claude Code puts into the `_meta` of a tool call its model made, which it
/// then also asked the person about, by its own rules.
const MARK: &str = "claudecode/toolUseId";

/// For every reply, as at the end of `turns::III_NOTE`.
const FILES: &str = "In every reply, link each file you name by its absolute path, with the line if you know it, so the person can open it: [retry.ts:47](/abs/path/retry.ts:47), a range as :47-51, a space as %20.";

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
/// second. Checked on Claude Code 2.1.357: it sends no message to a model,
/// writes no session and runs none of the person's own hooks. An organization's
/// hooks may run, and it may fetch that organization's settings. Any other
/// answer, or none, is no refusal.
async fn refuses_servers(target: &Config) -> bool {
    let server = json!({ "type": "http", "url": "http://127.0.0.1:9/" });
    let args = [
        "-p".to_string(),
        "x".to_string(),
        "--resume".to_string(),
        uuid::Uuid::new_v4().to_string(),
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

/// A session was started with the tools: what a later worker has to know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    /// Claude Code leaves the question about these tools to the approval gate.
    pub gated: bool,
    /// The conversation's part of the address in its file.
    pub address: String,
    /// The program that was started, links followed.
    pub program: PathBuf,
}

/// A conversation's address, and who may come there.
pub(crate) struct Entry {
    place: Place,
    session: Session,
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
Use these only when the person's request is about iii or needs one of its functions.
{FILES}"#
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

/// This computer's own addresses, past any proxy. A project's settings can name
/// one (`env.HTTP_PROXY`), and the calls of the tools would then come from that
/// program, which is not let in. `--settings` counts for more than a project's
/// settings, also where those empty `NO_PROXY` (tried on Claude Code 2.1.357).
pub(crate) fn past_any_proxy(settings: &mut Value) {
    const HERE: &str = "localhost,127.0.0.1,::1";
    for name in ["NO_PROXY", "no_proxy"] {
        // The stream proxy's settings say it already.
        if settings["env"][name].is_string() {
            continue;
        }
        let theirs = std::env::var(name).ok().filter(|hosts| !hosts.is_empty());
        let hosts = theirs.map_or(HERE.to_string(), |hosts| format!("{hosts},{HERE}"));
        settings["env"][name] = json!(hosts);
    }
}

fn config(address: Option<&str>) -> Value {
    let servers = match address {
        Some(url) => json!({ SERVER: { "type": "http", "url": url } }),
        None => json!({}),
    };
    json!({ "mcpServers": servers })
}

impl Worker {
    /// Where sessions reach iii's tools; `None` when they are off. Opened when
    /// the first one needs it.
    fn door(self: &Arc<Self>) -> Option<&Door> {
        if !self.config.chat_tools {
            return None;
        }
        let open = || {
            if let Err(why) = door::supported() {
                tracing::warn!("{why}");
                return None;
            }
            let given = self
                .listen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let listen = given.unwrap_or(Listen::Own(None));
            let me = Arc::downgrade(self);
            let call: Call = Arc::new(move |function, payload| {
                let me = me.upgrade();
                Box::pin(async move {
                    let me = me.ok_or("the worker is stopping")?;
                    let answer = me.call(function, payload, CALL_TIMEOUT_MS).await;
                    answer.map_err(|error| error.to_string())
                })
            });
            // Sessions outlive this worker, and know the port.
            Door::open(
                listen.remembered_in(self.config.chat_tools_port_file()),
                call,
            )
            .inspect_err(|why| tracing::error!(%why, "Claude Code starts without iii's tools"))
            .ok()
        };
        self.door.get_or_init(open).as_ref()
    }

    /// Runs `f` on the conversation's address, if it has one.
    fn with_entry<R>(&self, id: &str, f: impl FnOnce(&Entry) -> R) -> Option<R> {
        let entries = self
            .chat_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.get(id).map(f)
    }

    /// Gives the conversation an address: `address`, which its session already
    /// has, or a new one. Closed until its place begins. `None`: the tools are
    /// off.
    fn enter(self: &Arc<Self>, id: &str, address: Option<&str>, session: Session) -> Option<()> {
        let door = self.door()?;
        let place = door.place(id, address, session.expected(), Some(MARK));
        let mut entries = self
            .chat_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.insert(id.to_string(), Entry { place, session });
        Some(())
    }

    /// Nobody comes in for the conversation any more, also on a connection made
    /// before. Its next start opens the same address again.
    pub(crate) fn leave_door(&self, id: &str) {
        let mut entries = self
            .chat_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.remove(id);
    }

    /// Before Claude Code starts for the conversation `id` on `target`: its
    /// address goes into its file, or none when there are no tools to have.
    pub(crate) async fn give_chat_tools(
        self: &Arc<Self>,
        id: &str,
        target: &Config,
    ) -> Option<Given> {
        let had = self.with(id, |s| s.launch.as_ref().and_then(|l| l.tools.clone()))?;
        let given = self.new_chat_tools(id, target, had.as_ref()).await;
        let written = given
            .as_ref()
            .map(|(_, url)| self.write_mcp_config(id, Some(url)));
        let given = match written {
            Some(Ok(())) => given.map(|(given, _)| given),
            Some(Err(error)) => {
                tracing::warn!(session = %id, error = format!("{error:#}"), "writing Claude Code's MCP configuration failed: it starts without iii's tools");
                None
            }
            None => None,
        };
        // Deleted meanwhile, before it had an address to leave.
        let known = self.with(id, |_| ()).is_some();
        if given.is_none() || !known {
            self.leave_door(id);
            if had.is_some() || self.has_chat_server(id) {
                self.clear_mcp_config(id);
            }
            return None;
        }
        given
    }

    /// Before a start that has no time to ask: with what the session had.
    pub(crate) fn keep_chat_tools(
        self: &Arc<Self>,
        id: &str,
        target: &Config,
        had: Given,
    ) -> Option<Given> {
        let program = std::fs::canonicalize(&target.claude_bin).unwrap_or(had.program);
        let session = Session::starting(program.clone());
        self.enter(id, Some(&had.address), session)?;
        self.with_entry(id, |entry| entry.place.begin());
        Some(Given { program, ..had })
    }

    async fn new_chat_tools(
        self: &Arc<Self>,
        id: &str,
        target: &Config,
        had: Option<&Given>,
    ) -> Option<(Given, String)> {
        self.door()?;
        let without = |why: &str| {
            tracing::info!(session = %id, why, "Claude Code starts without iii's tools");
        };
        if self.mcp_is_managed(target) {
            without("Claude Code takes no MCP servers but its organization's");
            return None;
        }
        let program = match std::fs::canonicalize(&target.claude_bin) {
            Ok(program) => program,
            Err(error) => {
                without(&format!("its program can't be read: {error}"));
                return None;
            }
        };
        let session = Session::starting(program.clone());
        self.enter(id, had.map(|had| had.address.as_str()), session)?;
        let renew = self.with_entry(id, |entry| entry.place.renewal())?;
        let gated = match renew.await {
            Ok(gated) => gated,
            Err(why) => {
                without(&why);
                return None;
            }
        };
        if refuses_servers(target).await {
            tracing::warn!(session = %id, "Claude Code takes no MCP servers but its organization's: it starts without iii's tools, and so do later ones of this account");
            let mut refused = self
                .mcp_refused
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            refused.insert(target.config_dir.clone());
            return None;
        }
        self.with_entry(id, |entry| {
            let address = entry.place.id().to_string();
            let given = Given {
                gated,
                address,
                program,
            };
            (given, entry.place.url())
        })
    }

    /// Whether it is known that Claude Code on `target` would not start with a
    /// server of ours: by the computer's file, or because it said so of this
    /// account's folder.
    pub(crate) fn mcp_is_managed(&self, target: &Config) -> bool {
        let refused = self
            .mcp_refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        refused.contains(&target.config_dir) || managed_folder().join("managed-mcp.json").exists()
    }

    /// The settings a session starts with are written: whether it leaves the
    /// question about the tools to the approval gate. If so, nothing gets
    /// through with a key that no gate decides about.
    pub(crate) fn leaves_question(&self, id: &str, to_the_gate: bool) {
        self.with_entry(id, |entry| entry.place.leaves_question(to_the_gate));
    }

    /// The daemon said which background session it starts for the conversation,
    /// in the folder of `target`; its process may connect at any time from now.
    pub(crate) fn session_starts(&self, id: &str, target: &Config, bg: &str) {
        self.with_entry(id, |entry| entry.session.starts(&target.config_dir, bg));
    }

    /// The start is over, well or not.
    pub(crate) fn session_started(&self, id: &str) {
        self.with_entry(id, |entry| entry.session.started());
    }

    /// A turn of the conversation begins: a key that the endpoint took no more
    /// is replaced. After a stop only the next start opens the address.
    pub(crate) fn turn_has_tools(&self, id: &str) {
        self.with_entry(id, |entry| entry.place.begin());
    }

    /// Whether the conversation's file names the server.
    pub(crate) fn has_chat_server(&self, id: &str) -> bool {
        let file = std::fs::read_to_string(self.config.conversation_mcp_file(id));
        file.is_ok_and(|text| text.contains(SERVER))
    }

    fn write_mcp_config(&self, id: &str, address: Option<&str>) -> anyhow::Result<()> {
        hooks::write_settings(&self.config.conversation_mcp_file(id), &config(address))
    }

    /// The conversation's sessions have no tools any more.
    pub(crate) fn end_chat_tools(&self, id: &str) {
        self.leave_door(id);
        if self.config.conversation_mcp_file(id).exists() {
            self.clear_mcp_config(id);
        }
    }

    fn clear_mcp_config(&self, id: &str) {
        if let Err(error) = self.write_mcp_config(id, None) {
            tracing::warn!(session = %id, error = format!("{error:#}"), "taking iii's server out of Claude Code's MCP configuration failed");
        }
    }

    /// At the boot: the sessions that run on get their address back, and each
    /// file says what holds now, since a daemon may start one again by itself.
    pub(crate) fn restore_chat_tools(self: &Arc<Self>) {
        let had: Vec<_> = (self.world().sessions.values())
            .filter_map(|s| {
                let given = s.launch.as_ref()?.tools.clone()?;
                Some((
                    s.session_id.clone(),
                    given,
                    s.bg.clone(),
                    s.config_dir.clone(),
                ))
            })
            .collect();
        for (id, given, bg, folder) in had {
            let target = self.config.on(folder.as_deref());
            let session = Session::starting(given.program);
            if let Some(bg) = &bg {
                session.starts(&target.config_dir, bg);
            }
            session.started();
            let on = !self.mcp_is_managed(&target)
                && self.enter(&id, Some(&given.address), session).is_some();
            let url = self.with_entry(&id, |entry| {
                entry.place.leaves_question(given.gated);
                entry.place.begin();
                entry.place.url()
            });
            if let Err(error) = self.write_mcp_config(&id, url.as_deref().filter(|_| on)) {
                tracing::warn!(session = %id, error = format!("{error:#}"), "writing Claude Code's MCP configuration failed; its next start tries again");
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
