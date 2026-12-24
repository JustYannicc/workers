//! One row per call of a foreign chat's agent, by session and call id. It
//! outlives a restart, so a held call can still be allowed after one, and a
//! repeated call id finds the first call. Answers stay in this process, for as
//! long as the turn runs: they can be long, and every row is read at once.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{OnceCell, watch};

use super::{Answer, CallRequest, MAX_DESCRIPTION};
use crate::chat_key::Proven;
use crate::clients::engine::resolve_namespace;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::ext_turn;
use crate::state;
use crate::types::content::ContentBlock;
use crate::types::message::AgentMessage;

pub const SCOPE: &str = "harness_chat_call";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Row {
    pub session_id: String,
    pub call_id: String,
    pub turn_id: String,
    pub function_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    /// Of the function and the arguments as they came: the same call id with
    /// others is another call.
    pub digest: String,
    pub description: String,
    /// It was made with a key whose agent may rely on the approval gate.
    pub gated: bool,
    pub step: Step,
    /// When it was called (epoch ms).
    pub called_at: i64,
    /// The request that works on the call: the one that made it, then each that
    /// releases it.
    pub request: String,
    /// New with every write, so that a writer knows its own.
    pub mark: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub(super) enum Step {
    /// The policy and the pre-call chain decide. `ran`: again, as a hook
    /// held the answer of a first run.
    Checking { ran: bool },
    /// A hook holds it, usually the approval gate for a person.
    /// `ran`: the hold came after the function, for its answer.
    /// `arguments` are JSON text: a number can change a little each time it is
    /// parsed, and the compare-and-set would miss the row.
    Held {
        by: String,
        arguments: String,
        ran: bool,
    },
    /// The function was called. Written once per release, and only by the one
    /// who then calls it.
    Running,
    /// Answered, or withdrawn with its turn. `ran`: the function was called,
    /// so it may have had its effect.
    Over { ran: bool },
}

impl Row {
    pub fn new(chat: &Proven, req: &CallRequest) -> Self {
        let turn = &chat.turn;
        let namespace = resolve_namespace(&req.function_id, req.namespace.as_deref());
        Self {
            session_id: turn.session_id.clone(),
            call_id: req.call_id.clone(),
            turn_id: turn.turn_id.clone(),
            function_id: req.function_id.clone(),
            namespace: req.namespace.clone(),
            digest: crate::call::call_digest(&namespace, &req.function_id, &req.arguments)
                .unwrap_or_default(),
            description: req.description.chars().take(MAX_DESCRIPTION).collect(),
            gated: chat.gated,
            step: Step::Checking { ran: false },
            called_at: AgentMessage::now_ms(),
            request: uuid::Uuid::new_v4().to_string(),
            mark: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub fn at(&self, step: Step) -> Self {
        Self {
            step,
            mark: uuid::Uuid::new_v4().to_string(),
            ..self.clone()
        }
    }

    /// Released from its hold, by a request of its own.
    pub fn released(&self, ran: bool) -> Self {
        Self {
            request: uuid::Uuid::new_v4().to_string(),
            ..self.at(Step::Checking { ran })
        }
    }

    /// The end of it. Nothing of the call is left in it but that it was made.
    fn over(&self) -> Self {
        let ran = match self.step {
            Step::Running => true,
            Step::Checking { ran } | Step::Held { ran, .. } | Step::Over { ran } => ran,
        };
        Self {
            description: String::new(),
            ..self.at(Step::Over { ran })
        }
    }

    fn is_over(&self) -> bool {
        matches!(self.step, Step::Over { .. })
    }

    fn key(&self) -> String {
        key(&self.session_id, &self.call_id)
    }

    /// What an ended call answers when its own answer is gone.
    fn without_answer(&self) -> Option<Answer> {
        match self.step {
            Step::Over { ran: false } => Some(Answer::Denied {
                reason: "This call did not run: its turn ended or was stopped before, or the \
                         harness restarted. If it is still needed, call again with a new call_id."
                    .into(),
            }),
            Step::Over { ran: true } => Some(failed(
                "The answer of this call is gone: its turn ended or was stopped, or the harness \
                 restarted. The function was called once and may have had its effect; it is not \
                 called again. Check before you repeat it with a new call_id.",
            )),
            _ => None,
        }
    }
}

fn key(session_id: &str, call_id: &str) -> String {
    format!("{session_id}/{call_id}")
}

/// A call of a running turn, in this process.
#[derive(Default)]
struct LiveCall {
    /// With the request it is of.
    answer: Option<(String, Answer)>,
    /// Told of every step.
    changes: watch::Sender<()>,
}

/// The calls of the running turns by session and call id. The rows decide;
/// this knows which there are, who waits for one, and what it answered.
#[derive(Clone, Default)]
pub struct Calls {
    live: Arc<Mutex<HashMap<String, BTreeMap<String, LiveCall>>>>,
    loaded: Arc<OnceCell<()>>,
}

impl Calls {
    fn add(&self, session_id: &str, call_id: &str) {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let calls = live.entry(session_id.to_string()).or_default();
        calls.entry(call_id.to_string()).or_default();
    }

    fn with<T>(&self, row: &Row, f: impl FnOnce(&mut LiveCall) -> T) -> Option<T> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        Some(f(live.get_mut(&row.session_id)?.get_mut(&row.call_id)?))
    }

    fn remove(&self, session_id: &str, call_id: &str) {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(calls) = live.get_mut(session_id) {
            calls.remove(call_id);
            if calls.is_empty() {
                live.remove(session_id);
            }
        }
    }

    fn of(&self, session_id: &str) -> Vec<String> {
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let calls = live.get(session_id);
        calls
            .map(|calls| calls.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn watch(&self, session_id: &str, call_id: &str) -> Option<watch::Receiver<()>> {
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        Some(live.get(session_id)?.get(call_id)?.changes.subscribe())
    }
}

pub(super) async fn get(
    deps: &Deps,
    session_id: &str,
    call_id: &str,
) -> Result<Option<Row>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let key = key(session_id, call_id);
    let row = state::state_get(&deps.iii, SCOPE, &key, timeout).await?;
    if row.is_null() {
        return Ok(None);
    }
    serde_json::from_value(row)
        .map(Some)
        .map_err(|_| HarnessError::State(format!("malformed {SCOPE} row {key}")))
}

async fn cas(
    deps: &Deps,
    before: Option<&Row>,
    after: &Row,
) -> Result<Option<Value>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let expected = before.map(|row| json!(row));
    state::cas_value(
        &deps.iii,
        SCOPE,
        &after.key(),
        expected,
        json!(after),
        timeout,
    )
    .await
}

/// Write `row` if its call id is new; else the call that has it.
pub(super) async fn create(deps: &Deps, row: &Row) -> Result<Option<Row>, HarnessError> {
    load(deps).await?;
    // Listed before the turn is looked at again ([`super::run`]): a turn that
    // ends now finds this call, or this call finds the turn ended.
    deps.chat_calls.add(&row.session_id, &row.call_id);
    let Some(current) = landed(deps, row, cas(deps, None, row).await).await? else {
        return Ok(None);
    };
    serde_json::from_value(current)
        .map(Some)
        .map_err(|_| HarnessError::State(format!("malformed {SCOPE} row {}", row.key())))
}

/// Move a call from `before` to `after`; `false` when it is no longer there.
pub(super) async fn swap(deps: &Deps, before: &Row, after: &Row) -> Result<bool, HarnessError> {
    let written = landed(deps, after, cas(deps, Some(before), after).await).await;
    // After an error too: it may be written, and who waits reads it again.
    if !matches!(written, Ok(Some(_))) {
        deps.chat_calls
            .with(after, |call| call.changes.send_replace(()));
    }
    Ok(written?.is_none())
}

/// Whether a write was made, when its answer was lost: the row then carries
/// its mark.
async fn landed(
    deps: &Deps,
    row: &Row,
    written: Result<Option<Value>, HarnessError>,
) -> Result<Option<Value>, HarnessError> {
    let Err(error) = written else { return written };
    match get(deps, &row.session_id, &row.call_id).await {
        Ok(Some(now)) if now == *row => Ok(None),
        _ => Err(error),
    }
}

/// End a call with its answer; `false` when it was withdrawn meanwhile.
pub(super) async fn settle(deps: &Deps, row: &Row, answer: Answer) -> Result<bool, HarnessError> {
    // Before the row says so: who reads it then finds the answer.
    let answer = (row.request.clone(), answer);
    deps.chat_calls.with(row, |call| call.answer = Some(answer));
    swap(deps, row, &row.over()).await
}

/// What the request that works on `row` answered, whether the row says so yet
/// or not.
pub(super) fn answer_of(deps: &Deps, row: &Row) -> Option<Answer> {
    let answer = deps.chat_calls.with(row, |call| call.answer.clone());
    let (request, answer) = answer.flatten()?;
    (request == row.request).then_some(answer)
}

/// The answer of a call, once it is there within `wait`.
pub(super) async fn wait(
    deps: &Deps,
    session_id: &str,
    call_id: &str,
    wait: Duration,
) -> Result<Answer, HarnessError> {
    load(deps).await?;
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        // Before the read, so no change between the two is missed.
        let changes = deps.chat_calls.watch(session_id, call_id);
        let Some(row) = get(deps, session_id, call_id).await? else {
            return Err(HarnessError::rejected(
                "tools.unknown_call",
                "This chat made no call with this call_id.",
                json!({ "call_id": call_id }),
            ));
        };
        if let Some(gone) = row.without_answer() {
            return Ok(answer_of(deps, &row).unwrap_or(gone));
        }
        let changed = async {
            match changes {
                Some(mut changes) => drop(changes.changed().await),
                None => std::future::pending().await,
            }
        };
        if tokio::time::timeout_at(deadline, changed).await.is_err() {
            let call_id = call_id.to_string();
            return Ok(Answer::Waiting { call_id });
        }
    }
}

/// How long a call id is known after its call, unless the chat goes first.
const REMEMBERED_MS: i64 = 7 * 24 * 3_600_000;

/// Every row but the ones that are due to be forgotten, which it deletes.
async fn list(deps: &Deps) -> Result<Vec<Row>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let rows = state::state_list(&deps.iii, SCOPE, timeout).await?;
    let since = AgentMessage::now_ms() - REMEMBERED_MS;
    let (old, rows): (Vec<Row>, Vec<Row>) = state::parse_list::<Row>(&rows)
        .into_iter()
        .partition(|row| row.is_over() && row.called_at < since);
    for row in old {
        state::state_delete(&deps.iii, SCOPE, &row.key(), timeout).await?;
    }
    Ok(rows)
}

/// The calls an earlier process left, once and before this one adds any. Only
/// a held one goes on: whatever that process was doing with the others, none
/// of them is run again.
pub(super) async fn load(deps: &Deps) -> Result<(), HarnessError> {
    let load = || async {
        for row in list(deps).await?.into_iter().filter(|row| !row.is_over()) {
            let turn = ext_turn::get_record(deps, &row.session_id).await?;
            let runs = turn.is_some_and(|turn| turn.takes_calls_of(&row.turn_id));
            if runs && matches!(row.step, Step::Held { .. }) {
                deps.chat_calls.add(&row.session_id, &row.call_id);
            } else {
                swap(deps, &row, &row.over()).await?;
            }
        }
        Ok(())
    };
    deps.chat_calls.loaded.get_or_try_init(load).await.copied()
}

/// An error the harness answers for a function.
pub(super) fn failed(message: &str) -> Answer {
    Answer::Done {
        content: vec![ContentBlock::text(message)],
        is_error: true,
        details: json!({ "error": "answer_lost", "message": message }),
    }
}

/// How many rows of a turn are written at once when it ends.
const WITHDRAW_AT_ONCE: usize = 16;

/// The turn is over or being stopped: none of its waiting calls runs any
/// more, and who waits for one hears so. A running function goes on, as
/// nothing can stop it, and its answer is dropped.
pub(crate) async fn withdraw(deps: &Deps, session_id: &str, turn_id: &str) {
    if let Err(error) = load(deps).await {
        // Whatever is left: no call is released without its running turn.
        tracing::warn!(session_id, %error, "could not read the calls of an ended turn");
        return;
    }
    let calls = deps.chat_calls.of(session_id);
    futures_util::stream::iter(calls)
        .for_each_concurrent(WITHDRAW_AT_ONCE, |call_id| async move {
            if let Err(error) = withdraw_one(deps, session_id, &call_id, turn_id).await {
                tracing::warn!(session_id, call_id, %error, "could not withdraw a call of an ended turn");
            }
        })
        .await;
}

async fn withdraw_one(
    deps: &Deps,
    session_id: &str,
    call_id: &str,
    turn_id: &str,
) -> Result<(), HarnessError> {
    // Another step may be written in between, a few at most.
    for _ in 0..8 {
        let Some(row) = get(deps, session_id, call_id).await? else {
            // Not written yet: its call finds the turn ended.
            return Ok(());
        };
        if row.turn_id != turn_id && !row.is_over() {
            return Ok(());
        }
        if row.is_over() || swap(deps, &row, &row.over()).await? {
            deps.chat_calls.remove(session_id, call_id);
            return Ok(());
        }
    }
    Err(HarnessError::State("the call kept changing".into()))
}

/// Forget every call of a deleted chat, and what it could call.
pub(crate) async fn purge(deps: &Deps, session_id: &str) -> Result<(), HarnessError> {
    super::kept::purge(deps, session_id).await?;
    let timeout = deps.cfg().await.session_timeout_ms;
    for row in list(deps).await? {
        if row.session_id == session_id {
            state::state_delete(&deps.iii, SCOPE, &row.key(), timeout).await?;
            deps.chat_calls.remove(session_id, &row.call_id);
        }
    }
    Ok(())
}
