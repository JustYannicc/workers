//! `shell::servers::*`: the programs on this machine that listen on a port, so
//! that a chat's side panel can show the dev servers that were started from
//! it, open them and stop the right one.
//!
//! A server belongs to the chat it was started from. It says so itself, with a
//! variable everything it was started by has handed down ([`rows`]). Anybody
//! can write any chat into a variable, so this is for showing.
//!
//! Stopping has two doors, so that what a caller may do never depends on its
//! arguments: `stop` is the person's click and reaches every server that can be
//! stopped, `stop-own` is an agent's and reaches those of its own chat
//! ([`stop`]).
//!
//! Nothing here sends a request to a port: a stray one has broken programs
//! that were no web servers. An address is a guess, for a person to open.
//!
//! Nothing is read while nobody asks and nobody observes ([`feed`]).

use std::sync::{Arc, Mutex, PoisonError};

use iii_processes::{PORTS_SUPPORTED, Scanner};
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::fs::FsScope;
use crate::jobs;
use crate::pty::{PtyManager, chat};

mod feed;
mod rows;
mod stop;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests;

use feed::Feed;
use rows::{Found, JobRoot, Live, Roots, TerminalRoot};

pub const LIST_FN: &str = "shell::servers::list";
pub const ON_CHANGED_FN: &str = "shell::servers::on-changed";
pub const STOP_FN: &str = "shell::servers::stop";
pub const STOP_OWN_FN: &str = "shell::servers::stop-own";

/// What `shell::servers::list` takes, and what an observer of
/// `shell::servers::on-changed` passes as its args.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema)]
pub struct ListRequest {
    /// Also the servers that were started from no chat. Without it only those
    /// that belong to one, of every chat.
    #[serde(default)]
    pub all: bool,
}

/// Where a chat's server was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartedBy {
    /// By the chat's agent, or something it started.
    Agent,
    /// In a terminal of the chat.
    Terminal,
    /// By one of the project's scripts; `job_id` names it.
    Script,
}

/// One program that listens on one port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Server {
    /// Names this program and this port, to stop it. A later program with the
    /// same process number has another one.
    pub id: String,
    pub port: u16,
    /// The address it listens on, the widest when there are several. `0.0.0.0`
    /// and `::` are the whole network.
    pub host: String,
    /// Where it may answer: a guess, nothing has asked it.
    pub url: String,
    /// The program, or the script an interpreter runs. Never its arguments.
    /// Absent when the system only tells that another user has the port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its working folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<u64>,
    /// The chat it was started from, a sub-agent's own. Absent for one that was
    /// started from no chat, for another chat's when an agent asks, and always
    /// in `shell::servers::on-changed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<StartedBy>,
    /// The background job of this worker it runs in (`shell::status`). Absent
    /// wherever the chat is withheld: a script's job names its chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    /// Names its process group, to find it in another worker's list of commands
    /// that has the same key. Absent when the group's first process has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Whether it can be stopped on its own.
    pub can_stop: bool,
    /// The ports of the other servers that end with it, because they run in one
    /// process group. Sorted, without its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also_ends: Vec<u16>,
    /// iii didn't start it, or one that ends with it: `shell::servers::stop`
    /// wants a question to the person first (`asked: true`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask_first: bool,
    /// Why it can't be stopped, for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
}

/// What `shell::servers::list` answers. `shell::servers::on-changed` brings the
/// same without `session_id` and `job_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServersAnswer {
    /// Sorted by port.
    pub servers: Vec<Server>,
    /// `false`: ports can't be read here, so the empty list says nothing.
    pub supported: bool,
    /// When this was read. Two answers sent close together can arrive the other
    /// way round; the later one counts.
    pub read_at_ms: u64,
    /// Names the `localhost` these ports are on: a worker with another one
    /// doesn't reach them there. Absent where it can't be read. See
    /// `iii_processes::localhost_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localhost: Option<String>,
}

fn localhost() -> Option<String> {
    iii_processes::localhost_key().map(str::to_string)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StopRequest {
    /// The server's `id`, from `shell::servers::list`.
    pub id: String,
    /// The person was asked, with the program's name and folder, and said yes.
    /// A server with `ask_first` is not stopped without it.
    #[serde(default)]
    pub asked: bool,
    /// Internal harness filesystem scope; omitted from published schema.
    #[serde(default)]
    #[schemars(skip)]
    pub fs_scope: Option<FsScope>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StopOwnRequest {
    /// The server's `id`, from `shell::servers::list`.
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopState {
    /// It ran, and ended now.
    Stopped,
    /// It was no longer running. Nothing was done.
    Gone,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StopResponse {
    pub state: StopState,
}

/// The reader of this machine's servers, shared by the functions and the feed.
#[derive(Clone)]
pub struct Servers(Arc<Inner>);

struct Inner {
    /// `None` in unit tests: calls are recorded, not sent.
    iii: Option<IIIClient>,
    terminals: Option<PtyManager>,
    /// Remembers who owns a socket between two readings, so that a machine with
    /// thousands of processes isn't searched each time.
    scanner: Arc<Mutex<Scanner>>,
    /// One stop at a time: the second of two for one server finds it gone.
    stopping: tokio::sync::Mutex<()>,
    feed: Feed,
    #[cfg(test)]
    readings: std::sync::atomic::AtomicUsize,
}

impl Servers {
    pub fn new(iii: Option<IIIClient>, terminals: Option<PtyManager>) -> Self {
        Self(Arc::new(Inner {
            iii,
            terminals,
            scanner: Arc::new(Mutex::new(Scanner::new())),
            stopping: tokio::sync::Mutex::new(()),
            feed: Feed::default(),
            #[cfg(test)]
            readings: std::sync::atomic::AtomicUsize::new(0),
        }))
    }

    /// Reads the machine now, off the async threads. `None`: it can't be read.
    async fn read(&self) -> Option<Vec<Found>> {
        #[cfg(test)]
        self.0
            .readings
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if !PORTS_SUPPORTED {
            return None;
        }
        let roots = self.roots().await;
        let scanner = self.0.scanner.clone();
        let read = tokio::task::spawn_blocking(move || {
            let mut scanner = scanner.lock().unwrap_or_else(PoisonError::into_inner);
            let table = scanner.processes();
            let listeners = scanner.listeners(&table)?;
            Ok::<_, String>(rows::found(
                &table,
                &listeners,
                scanner.foreign_ports(),
                &roots,
                &Live::new(&scanner),
            ))
        })
        .await;
        match read {
            Ok(Ok(found)) => Some(found),
            Ok(Err(error)) => {
                tracing::debug!(%error, "listening ports can't be read");
                None
            }
            Err(error) => {
                tracing::warn!(%error, "reading the listening ports failed");
                None
            }
        }
    }

    /// What this worker started itself and still runs.
    async fn roots(&self) -> Roots {
        let jobs = jobs::running_on_host()
            .await
            .into_iter()
            .map(|(pid, id, owner)| JobRoot {
                pid,
                session: owner.or_else(|| jobs::script_chat(&id)),
                id,
            })
            .collect();
        let terminals = match &self.0.terminals {
            Some(terminals) => terminals.running().await,
            None => Vec::new(),
        };
        Roots {
            worker: std::process::id(),
            jobs,
            terminals: terminals
                .into_iter()
                .map(|(pid, session)| TerminalRoot { pid, session })
                .collect(),
        }
    }

    pub async fn list(&self, req: ListRequest) -> ServersAnswer {
        // Here, in the handler's own task: a spawned one has no invocation.
        let calling = chat::calling();
        let read = self.read().await;
        let supported = read.is_some();
        let servers = read
            .into_iter()
            .flatten()
            .map(|found| found.server)
            .filter(|server| req.all || server.session_id.is_some())
            .map(|server| seen_from(calling.as_deref(), server))
            .collect();
        ServersAnswer {
            servers,
            supported,
            read_at_ms: jobs::now_ms(),
            localhost: localhost(),
        }
    }
}

/// `server` as a call from chat `calling` may see it. An agent may list without
/// asking, so it doesn't learn which other chats there are.
fn seen_from(calling: Option<&str>, server: Server) -> Server {
    if calling.is_some() && server.session_id.as_deref() != calling {
        server.without_chat()
    } else {
        server
    }
}

impl Server {
    /// Without what names its chat; a script's job does too.
    fn without_chat(self) -> Self {
        Self {
            session_id: None,
            job_id: None,
            ..self
        }
    }
}

pub fn register(iii: &IIIClient, servers: Servers) {
    {
        let servers = servers.clone();
        iii.register_function(
            LIST_FN,
            RegisterFunction::new_async(move |req: ListRequest| {
                let servers = servers.clone();
                crate::telemetry::record_call(LIST_FN, async move {
                    Ok::<_, Error>(servers.list(req).await)
                })
            })
            .description(
                "List the programs that listen on a port and were started from a chat: port, \
                 address, name, folder, the chat (session_id), who started it (from), and \
                 whether it can be stopped on its own (can_stop, why_not), and the ports of \
                 the others that end with it (also_ends). With { all: true } \
                 also those started from no chat; one of another user may have a port and no name. \
                 Read only; no request is sent to any port, so \
                 `url` is a guess. supported: false means ports can't be read on this machine.",
            ),
        );
    }
    {
        let servers = servers.clone();
        iii.register_function(
            STOP_FN,
            RegisterFunction::new_async(move |req: StopRequest| {
                let servers = servers.clone();
                crate::telemetry::record_call(STOP_FN, async move {
                    servers.stop(req).await.map_err(Error::from)
                })
            })
            .description(
                "The person's click: stop one running server by its id from \
                 shell::servers::list, with what it started. It is asked to end, and ended after \
                 3 seconds. Returns { state }: stopped, or gone when it no longer ran. Errors \
                 return { code, message }: cannot_stop (it shares a process group with something \
                 that must stay), ask_first (iii didn't start it, or one that ends with it: ask \
                 the person, then pass asked: true), not_for_agents (use shell::servers::stop-own), S216 (it could not \
                 be read or ended).",
            ),
        );
    }
    {
        let servers = servers.clone();
        iii.register_function(
            STOP_OWN_FN,
            RegisterFunction::new_async(move |req: StopOwnRequest| {
                let servers = servers.clone();
                crate::telemetry::record_call(STOP_OWN_FN, async move {
                    servers.stop_own(req).await.map_err(Error::from)
                })
            })
            .description(
                "Stop one running server that was started in your own chat, by its id from \
                 shell::servers::list, with what it started. It is asked to end, and ended after \
                 3 seconds. Returns { state }: stopped, or gone when it no longer ran. Errors \
                 return { code, message }: not_this_chat (it, or one that ends with it, is \
                 another chat's or was started from none: only the person stops it), no_chat (the call is not one of a chat's own turn), \
                 cannot_stop (it shares a process group with something that must stay), S216 (it \
                 could not be read or ended).",
            ),
        );
    }
    feed::register(iii, servers);
}
