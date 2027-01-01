//! What the harness can tell about the folder a chat works in: which git
//! checkout it is in, whether the chat is archived or still works there, and
//! which chats are at work now.
//! The disk is the IDE worker's, so the calls to that worker are here too.

use std::collections::{HashMap, HashSet};

use futures_util::future::BoxFuture;
use futures_util::{FutureExt, StreamExt, TryStreamExt, stream};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use iii_sdk::errors::Error;
use iii_sdk::protocol::CallRequest;

use crate::clients::session::SessionSummary;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::ext_turn;
use crate::functions::projects::session_root;
use crate::types::turn::{TurnRecord, TurnStatus};

pub(crate) const EXEC_FN: &str = "shell::exec";
pub(crate) const REMOVE_FN: &str = "shell::worktree::remove";
/// For a call that is answered at once.
pub(crate) const CALL_TIMEOUT_MS: u64 = 30_000;
const ARCHIVED_AT_KEY: &str = "archived_at";
const TURNS_AT_ONCE: usize = 8;

/// A function of the IDE worker, called by the harness itself.
pub(crate) async fn call(
    deps: &Deps,
    function_id: &str,
    payload: Value,
    timeout_ms: u64,
) -> Result<Value, Error> {
    deps.iii
        .call(CallRequest {
            function_id: function_id.into(),
            payload,
            action: None,
            timeout_ms: Some(timeout_ms),
        })
        .await
}

/// Whether nobody here has the function that was called.
pub(crate) fn absent(error: &Error) -> bool {
    matches!(error, Error::Remote { code, .. }
        if code == "function_not_found" || code == "NOT_FOUND")
}

/// Why the IDE worker did not do it, for a person.
pub(crate) fn reason(error: &Error) -> String {
    match error {
        error if absent(error) => {
            "the IDE worker (`ide`) is not running here, or is older than this harness".into()
        }
        Error::Remote { message, .. } => message.clone(),
        Error::Timeout => "the IDE worker did not answer in time".into(),
        other => other.to_string(),
    }
}

/// Four lines of git's about the checkout `folder` is in: its top, the folder
/// all worktrees share (`.git`), its own one, and `folder` below the top.
/// `None` where there is no checkout. When git took too long, or did not say why
/// in those words, that is an error.
pub(crate) async fn rev_parse(deps: &Deps, folder: &str) -> Result<Option<String>, Error> {
    let git = json!({
        "command": "git",
        "args": ["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir",
            "--git-dir", "--show-prefix"],
        "cwd": folder,
        "timeout_ms": CALL_TIMEOUT_MS / 2,
        // What it says is read below.
        "env": { "LC_ALL": "C" },
    });
    let read = call(deps, EXEC_FN, git, CALL_TIMEOUT_MS).await?;
    if read["exit_code"] == json!(0) {
        return Ok(read["stdout"].as_str().map(str::to_string));
    }
    let said = read["stderr"].as_str().unwrap_or_default();
    let no_checkout = ["not a git repository", "must be run in a work tree"];
    if no_checkout.iter().any(|words| said.contains(words)) {
        return Ok(None);
    }
    let why = match said.lines().next() {
        _ if read["timed_out"] == json!(true) => "it took too long",
        Some(line) => line,
        None => "it ended without a word",
    };
    Err(Error::Remote {
        code: "git_failed".into(),
        message: format!("git could not look at {folder}: {why}"),
        stacktrace: None,
    })
}

/// When a session was archived, by its metadata (epoch ms).
pub(crate) fn archived_at(metadata: Option<&Map<String, Value>>) -> Option<i64> {
    metadata?.get(ARCHIVED_AT_KEY)?.as_i64()
}

/// Whether the stored turn of another harness runs. A status this harness does
/// not know may.
pub(crate) fn foreign_runs(row: &Value) -> bool {
    let status = row["status"].as_str().unwrap_or_default();
    !["completed", "cancelled", "failed"].contains(&status)
}

/// The last turn of a session, whichever harness ran it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LastTurn {
    pub(crate) session_id: String,
    pub(crate) running: bool,
    pub(crate) folder: Option<String>,
}

impl From<TurnRecord> for LastTurn {
    fn from(turn: TurnRecord) -> Self {
        Self {
            running: !turn.status.is_terminal() || turn.continues,
            folder: turn.options.filesystem_root().map(str::to_string),
            session_id: turn.session_id,
        }
    }
}

impl LastTurn {
    /// The stored turn of another harness. Read field by field: a row this
    /// harness can't parse whole still names its folder.
    pub(crate) fn of_other_harness(row: &Value) -> Self {
        Self {
            session_id: row["session_id"].as_str().unwrap_or_default().to_string(),
            running: foreign_runs(row),
            folder: row["cwd"].as_str().map(str::to_string),
        }
    }
}

/// The last turn of a session in this harness. One another version wrote is
/// read field by field. An error when that names no folder: it may run, and
/// nobody can tell where.
pub(crate) async fn local_turn(
    deps: &Deps,
    session_id: &str,
    timeout_ms: u64,
) -> Result<Option<LastTurn>, HarnessError> {
    match stored_turn(deps, session_id, timeout_ms).await? {
        Some(Stored::Unread(turn)) if turn.folder.is_none() => Err(HarnessError::State(format!(
            "the turn of {session_id} can't be read, so where it works is not known"
        ))),
        stored => Ok(stored.map(Stored::turn)),
    }
}

/// A turn of this harness, as far as it could be read.
enum Stored {
    Read(LastTurn),
    /// Another version wrote it. One with no status it knows may run.
    Unread(LastTurn),
}

impl Stored {
    fn turn(self) -> LastTurn {
        match self {
            Self::Read(turn) | Self::Unread(turn) => turn,
        }
    }
}

async fn stored_turn(
    deps: &Deps,
    session_id: &str,
    timeout_ms: u64,
) -> Result<Option<Stored>, HarnessError> {
    let read = crate::state::get_turn_unhydrated(&deps.iii, session_id, timeout_ms).await;
    if let Ok(turn) = read {
        return Ok(turn.map(|turn| Stored::Read(turn.into())));
    }
    let scope = crate::state::TURN_SCOPE;
    let row = crate::state::state_get(&deps.iii, scope, session_id, timeout_ms).await?;
    let folder = row.pointer("/options/metadata/fs_scope/root");
    let status = serde_json::from_value::<TurnStatus>(row["status"].clone());
    Ok(Some(Stored::Unread(LastTurn {
        session_id: session_id.to_string(),
        running: !status.is_ok_and(|status| status.is_terminal())
            || row["continues"] == json!(true),
        folder: folder.and_then(Value::as_str).map(str::to_string),
    })))
}

/// The turns other harnesses run. Read field by field: a row this harness
/// can't parse whole still names its folder.
pub(crate) async fn foreign_turns(
    deps: &Deps,
    timeout_ms: u64,
) -> Result<Vec<LastTurn>, HarnessError> {
    let rows: Vec<Value> =
        crate::state::list_values(&deps.iii, ext_turn::SCOPE, timeout_ms).await?;
    Ok(rows.iter().map(LastTurn::of_other_harness).collect())
}

/// A chat at work: a conversation, a sub-agent or a side chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkingChat {
    pub session_id: String,
    /// Empty when it has none yet.
    pub title: String,
    /// Where its running turn works, else the folder the chat has. As it was
    /// given: links are not followed. Null when neither names one, or the turn
    /// can't be read: it may work anywhere.
    pub folder: Option<String>,
    /// The chat it works for: a sub-agent's, a side chat's.
    pub parent_session_id: Option<String>,
}

/// Every chat that is at work now, whichever harness runs it. A turn that can't
/// be read costs its chat the folder at most, not everybody the answer. An error
/// when the chats or the turns can't be reached. One of this harness that could
/// not write that it works is missing, as nobody reads every stored turn here.
pub(crate) async fn working(deps: &Deps) -> Result<Vec<WorkingChat>, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    let client = deps.session().await;
    let mut sessions = client.working_summaries().await?;
    let turns = foreign_turns(deps, timeout_ms).await?;
    let mut turns: HashMap<String, LastTurn> = turns
        .into_iter()
        .filter(|turn| turn.running)
        .map(|turn| (turn.session_id.clone(), turn))
        .collect();
    // One runs, and its chat doesn't say so: that was not written.
    let listed: HashSet<&str> = sessions.iter().map(|s| s.session_id.as_str()).collect();
    let silent = turns.keys().filter(|id| !listed.contains(id.as_str()));
    let mut silent: Vec<String> = silent.cloned().collect();
    silent.sort();
    for id in &silent {
        // None: the chat is deleted.
        sessions.extend(client.summary(id).await?);
    }
    // Boxed, as the reads of `functions/session_tree.rs` are.
    let reads: Vec<BoxFuture<'_, Result<WorkingChat, HarnessError>>> = sessions
        .into_iter()
        .map(|session| {
            let turn = turns.remove(&session.session_id);
            working_chat(deps, session, turn, timeout_ms).boxed()
        })
        .collect();
    stream::iter(reads)
        .buffered(TURNS_AT_ONCE)
        .try_collect()
        .await
}

/// `foreign` is the turn another harness runs in it.
async fn working_chat(
    deps: &Deps,
    session: SessionSummary,
    foreign: Option<LastTurn>,
    timeout_ms: u64,
) -> Result<WorkingChat, HarnessError> {
    let turn = match foreign {
        Some(turn) => Some(Stored::Read(turn)),
        None => stored_turn(deps, &session.session_id, timeout_ms).await?,
    };
    let stored_folder = || session_root(&session).map(str::to_string);
    let folder = match turn {
        // Not where the chat is stored: it can have moved on from there.
        Some(Stored::Unread(turn)) if turn.running => turn.folder,
        Some(Stored::Read(turn)) if turn.running => turn.folder.or_else(stored_folder),
        _ => stored_folder(),
    };
    let parent = session
        .meta_str("parent_session_id")
        .or_else(|| session.meta_str("side_chat_of"));
    Ok(WorkingChat {
        folder,
        parent_session_id: parent.map(str::to_string),
        session_id: session.session_id,
        title: session.title,
    })
}

#[cfg(test)]
#[path = "chat_folders_tests.rs"]
mod tests;
