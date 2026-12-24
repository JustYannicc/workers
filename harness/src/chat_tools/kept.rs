//! What a foreign chat's agent may do through iii, where its turn record does
//! not hold it: what each queued message named, and the chat's own over a
//! switch to another harness, which drops the record.
//!
//! The queue's rows are public state, which an agent may be allowed to write.
//! So nothing here is ever taken from a row. Every caller holds the session
//! lock.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::ext_turn::{self, ExtTurnRecord, TurnOpts};
use crate::policy;
use crate::state::{self, QueuedMessage};
use crate::types::turn::{FunctionPolicy, Hold};

/// One row per chat.
pub const SCOPE: &str = "harness_chat_rights";

/// What a turn's agent may call of iii, and the folder of its shell and file
/// calls.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rights {
    /// None: the turn before's, else `default_functions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub functions: Option<FunctionPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Held to `cwd` and to `functions`, as an iii chat is
    /// (`TurnOptions::keeps_to_folder`): no message undoes it.
    #[serde(default)]
    pub held: bool,
}

impl Rights {
    pub fn of(opts: &TurnOpts) -> Self {
        Self {
            functions: opts.functions.clone(),
            cwd: opts.cwd.clone(),
            held: opts.held,
        }
    }

    pub fn give(self, opts: &mut TurnOpts) {
        opts.functions = self.functions;
        opts.cwd = self.cwd;
        opts.held = self.held;
    }

    /// What holds the chat, when something does.
    pub fn hold(&self) -> Option<Hold> {
        self.held.then(|| Hold {
            root: self.cwd.clone(),
            functions: self.functions.clone(),
        })
    }

    /// The rights of a turn that names these, after one that had `prior`.
    pub fn after(mut self, prior: Option<Rights>, default: Option<&FunctionPolicy>) -> Self {
        if self.functions.is_none() {
            self.functions = prior.as_ref().and_then(|prior| prior.functions.clone());
        }
        if let Some(hold) = prior.and_then(|prior| prior.hold()) {
            self.held = true;
            policy::keep_within(&mut self.functions, hold.functions.as_ref());
            let nothing = FunctionPolicy::default();
            self.functions = self.functions.or(Some(nothing));
            if !self.cwd.as_ref().is_some_and(|cwd| hold.may_move_to(cwd)) {
                self.cwd = hold.root;
            }
        }
        // Held to what it can call now, not to what the default may become.
        if self.held && self.functions.is_none() {
            self.functions = Some(default.cloned().unwrap_or_default());
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// The chat's own, while it has no turn record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chat: Option<Rights>,
    /// By message id.
    #[serde(default)]
    queued: BTreeMap<String, Rights>,
}

async fn read(deps: &Deps, session_id: &str) -> Result<Kept, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let row = state::state_get(&deps.iii, SCOPE, session_id, timeout).await?;
    if row.is_null() {
        return Ok(Kept::default());
    }
    // One that can't be read must not hold the queue up: its messages run with
    // the rights of the turn before them. A chat without a turn has nothing
    // else to go by, so it may call nothing until a send names its functions.
    Ok(serde_json::from_value(row).unwrap_or_else(|_| {
        tracing::warn!(session_id, scope = SCOPE, "malformed row");
        Kept {
            chat: Some(Rights {
                functions: Some(FunctionPolicy::default()),
                ..Rights::default()
            }),
            ..Kept::default()
        }
    }))
}

async fn write(
    deps: &Deps,
    session_id: &str,
    before: &Kept,
    kept: &Kept,
) -> Result<(), HarnessError> {
    if before == kept {
        return Ok(());
    }
    let timeout = deps.cfg().await.session_timeout_ms;
    if *kept == Kept::default() {
        return state::state_delete(&deps.iii, SCOPE, session_id, timeout).await;
    }
    state::state_set(&deps.iii, SCOPE, session_id, json!(kept), timeout).await
}

/// Keep what message `id` named, before its row is written: a message without
/// it runs with the rights of the turn before it.
pub(crate) async fn keep_queued(
    deps: &Deps,
    session_id: &str,
    id: &str,
    opts: &TurnOpts,
) -> Result<(), HarnessError> {
    let before = read(deps, session_id).await?;
    let mut kept = before.clone();
    // An id can come again: a message taken back and sent once more.
    kept.queued.insert(id.to_string(), Rights::of(opts));
    write(deps, session_id, &before, &kept).await
}

pub(crate) async fn queued(
    deps: &Deps,
    session_id: &str,
    id: &str,
) -> Result<Option<Rights>, HarnessError> {
    Ok(read(deps, session_id).await?.queued.remove(id))
}

/// Drop what no message in `waiting` named. What stays behind is never read,
/// so a failure is only logged.
pub(crate) async fn retain_queued(deps: &Deps, session_id: &str, waiting: &[QueuedMessage]) {
    let dropped = async {
        let before = read(deps, session_id).await?;
        let mut kept = before.clone();
        kept.queued
            .retain(|id, _| waiting.iter().any(|row| row.id == *id));
        write(deps, session_id, &before, &kept).await
    };
    if let Err(error) = dropped.await {
        tracing::warn!(session_id, %error, "could not drop the rights of a message that left the queue");
    }
}

/// Keep the rights of the chat's last turn, before a switch drops its record.
/// Without a record there is nothing new to keep: a switch that did not finish
/// dropped it, and what that one kept stays.
pub(crate) async fn keep_chat(deps: &Deps, session_id: &str) -> Result<(), HarnessError> {
    let Some(turn) = ext_turn::get_record(deps, session_id).await? else {
        return Ok(());
    };
    let before = read(deps, session_id).await?;
    let kept = Kept {
        chat: Some(turn.rights()),
        ..before.clone()
    };
    write(deps, session_id, &before, &kept).await
}

/// What the chat's next turn comes after: its last turn's rights, those kept
/// over a switch, or what held the chat it is a copy of.
pub(crate) async fn prior(
    deps: &Deps,
    session_id: &str,
    last: Option<&ExtTurnRecord>,
) -> Result<Option<Rights>, HarnessError> {
    if let Some(last) = last {
        return Ok(Some(last.rights()));
    }
    if let Some(chat) = read(deps, session_id).await?.chat {
        return Ok(Some(chat));
    }
    let cfg = deps.cfg().await;
    let hold = crate::functions::send::hold_of_a_copy(deps, &cfg, session_id).await?;
    Ok(hold.map(|hold| Rights {
        // A hold without any lets the chat call nothing.
        functions: Some(hold.functions.unwrap_or_default()),
        cwd: hold.root,
        held: true,
    }))
}

/// Forget all of a deleted chat's.
pub(super) async fn purge(deps: &Deps, session_id: &str) -> Result<(), HarnessError> {
    let before = read(deps, session_id).await?;
    write(deps, session_id, &before, &Kept::default()).await
}
