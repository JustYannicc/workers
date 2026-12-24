//! `harness::withdraw` — take a message back for good, by its transcript entry
//! id: it is not sent any more, also when its send arrives only later.
//! `harness::message_states` says where a message is.
//!
//! What was taken back is noted in `harness_withdrawn/<session_id>:<entry_id>`
//! ([`Note`]). The note stays as long as the chat; the words in it go after
//! `idem_ttl_secs` ([`forget_words`]).
//!
//! An answer has to stay true, so a send and a withdraw exclude each other. In
//! iii's loop a send queues or appends under `deps.topology` and looks for the
//! note there. In a session another harness runs the agent can have a message
//! before the transcript does: there both take the session lock.

use std::time::Duration;

use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::deps::Deps;
use crate::error::HarnessError;
use crate::state::{QueuedMessage, claim_queued, list_stored};
use crate::types::content::ContentBlock;
use crate::types::message::AgentMessage;
use crate::types::turn::IdemRecord;

pub const WITHDRAW_ID: &str = "harness::withdraw";
pub const WITHDRAW_DESC: &str = "Internal control-plane: take a message back for good by entry_id. A send of it that arrives later is refused (message_withdrawn). The same taker asking again gets the same answer. An error means nobody can tell yet: ask again.";
pub const STATES_ID: &str = "harness::message_states";
pub const STATES_DESC: &str =
    "Internal control-plane: where each message is, by entry_id, and what it says now.";

/// Private: one note per message taken back.
pub const SCOPE: &str = "harness_withdrawn";

/// How long an answer waits for a send that is being handed to an agent.
const LOCK_WAIT: Duration = Duration::from_secs(5);
const MAX_IDS: usize = 50;

/// A message as the person wrote it, before the client read files, mentions
/// and skills into what it sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Written {
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<WrittenAttachment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WrittenAttachment {
    /// Absent for a file that was never stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// Where in `text` it stood, in the client's own count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Note {
    session_id: String,
    entry_id: String,
    withdrawn: Withdrawal,
}

/// How a message was taken back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Withdrawal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taker: Option<String>,
    pub at: i64,
    /// It waited in the queue; false when it had not arrived.
    pub seen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<Written>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct WithdrawRequest {
    pub session_id: String,
    pub entry_id: String,
    /// The client's own mark, the same after a reload: it gets the words again
    /// when an answer was lost. Without one, a second call is another client.
    #[serde(default)]
    pub taker: Option<String>,
    /// Remove it: no words are kept or answered.
    #[serde(default)]
    pub discard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NeverSeen,
    Queued,
    Held,
    Withdrawn,
    InChat,
    TakenByAnother,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WithdrawResponse {
    pub state: State,
    /// As the person wrote it, when the send said so and nobody edited it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<Written>,
    /// Else the text the queue had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct MessageStatesRequest {
    pub session_id: String,
    /// At most 50.
    pub entry_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MessageStatesResponse {
    /// In the order asked.
    pub messages: Vec<MessageState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MessageState {
    pub entry_id: String,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl From<State> for WithdrawResponse {
    fn from(state: State) -> Self {
        Self {
            state,
            written: None,
            text: None,
        }
    }
}

impl Withdrawal {
    fn state(&self) -> State {
        if self.seen {
            State::Withdrawn
        } else {
            State::NeverSeen
        }
    }

    fn has_words(&self) -> bool {
        self.written.is_some() || self.text.is_some()
    }

    fn without_words(self) -> Self {
        Self {
            written: None,
            text: None,
            ..self
        }
    }
}

fn note_key(session_id: &str, entry_id: &str) -> String {
    format!("{session_id}:{entry_id}")
}

fn text_of(message: &AgentMessage) -> String {
    match message {
        AgentMessage::User(user) => ContentBlock::join_text(&user.content),
        _ => String::new(),
    }
}

fn not_sure() -> HarnessError {
    HarnessError::Dependency("nobody can tell yet what becomes of this message: ask again".into())
}

pub async fn handle(deps: &Deps, req: WithdrawRequest) -> Result<WithdrawResponse, HarnessError> {
    let (session_id, entry_id) = (req.session_id.as_str(), req.entry_id.as_str());
    let cfg = deps.cfg().await;
    let session = deps.session().await;
    // Not in iii's loop: a step holds this lock as long as its functions run.
    let is_foreign = runs_elsewhere(deps, session_id).await?;
    let _guard = if is_foreign {
        let guard = tokio::time::timeout(LOCK_WAIT, deps.locks.guard(session_id));
        Some(guard.await.map_err(|_| not_sure())?)
    } else {
        None
    };
    let _topology = tokio::time::timeout(LOCK_WAIT, deps.topology.lock())
        .await
        .map_err(|_| not_sure())?;
    if runs_elsewhere(deps, session_id).await? != is_foreign {
        return Err(not_sure());
    }
    if let Some(note) = noted(deps, session_id, entry_id).await? {
        return answer_again(deps, &req, note).await;
    }
    // A drain can take the row between the reads: look again.
    for _ in 0..3 {
        // The queue first: a message only ever moves from there to the chat.
        // A row that is claimed stays as it is, so the transcript is read
        // while no drain can append it.
        let row = stored_row(deps, session_id, entry_id).await?;
        let claim = match &row {
            Some(row) => {
                let claim = claim_queued(&deps.iii, row, cfg.session_timeout_ms).await?;
                if claim.is_none() {
                    continue;
                }
                claim
            }
            None => None,
        };
        if session.entry(session_id, entry_id).await?.is_some() {
            return Ok(State::InChat.into());
        }
        let note = Withdrawal {
            taker: req.taker.clone(),
            at: AgentMessage::now_ms(),
            seen: row.is_some(),
            written: None,
            text: None,
        };
        let Some(row) = row else {
            put_note(deps, session_id, entry_id, &note).await?;
            return Ok(State::NeverSeen.into());
        };
        let note = match req.discard {
            true => note,
            false => Withdrawal {
                text: row.written.is_none().then(|| text_of(&row.message)),
                written: row.written.clone(),
                ..note
            },
        };
        // This write takes it back, words included: from here on nobody reads
        // the row, and whoever asks next finishes what is left to do.
        let marked = QueuedMessage {
            message: AgentMessage::user_text(""),
            written: None,
            withdrawn: Some(note.clone()),
            ..row.clone()
        };
        crate::state::enqueue_message(&deps.iii, &marked, cfg.session_timeout_ms).await?;
        drop(claim);
        settle(deps, &marked, &note).await?;
        return Ok(WithdrawResponse {
            state: State::Withdrawn,
            written: note.written,
            text: note.text,
        });
    }
    Err(not_sure())
}

/// Whether another harness runs the session, or nobody knows it yet.
async fn runs_elsewhere(deps: &Deps, session_id: &str) -> Result<bool, HarnessError> {
    let stored = deps.session().await.stored(session_id).await?;
    Ok(stored.is_none_or(|stored| {
        stored
            .harness
            .is_some_and(|id| !id.is_empty() && id != super::harnesses::III)
    }))
}

/// The answer to a call for a message that was taken back before.
async fn answer_again(
    deps: &Deps,
    req: &WithdrawRequest,
    note: Withdrawal,
) -> Result<WithdrawResponse, HarnessError> {
    if note.taker.is_none() || note.taker != req.taker {
        return Ok(State::TakenByAnother.into());
    }
    let ttl = deps.cfg().await.idem_ttl_secs;
    let is_over = is_over(&note, AgentMessage::now_ms(), ttl);
    let state = note.state();
    if req.discard {
        if note.has_words() {
            let note = note.without_words();
            put_note(deps, &req.session_id, &req.entry_id, &note).await?;
        }
        // Its row has the words too, when it could not be deleted then.
        if let Some(row) = stored_row(deps, &req.session_id, &req.entry_id).await? {
            let timeout = deps.cfg().await.session_timeout_ms;
            crate::state::delete_queued(&deps.iii, &row.session_id, &row.id, timeout).await?;
        }
        return Ok(state.into());
    }
    let note = if is_over { note.without_words() } else { note };
    Ok(WithdrawResponse {
        state,
        written: note.written,
        text: note.text,
    })
}

fn is_over(note: &Withdrawal, now: i64, ttl_secs: u64) -> bool {
    let ttl_ms = i64::try_from(ttl_secs.saturating_mul(1000)).unwrap_or(i64::MAX);
    now.saturating_sub(note.at) >= ttl_ms
}

/// The row of a message as it is stored, one taken back included.
async fn stored_row(
    deps: &Deps,
    session_id: &str,
    entry_id: &str,
) -> Result<Option<QueuedMessage>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let rows = list_stored(&deps.iii, session_id, timeout).await?;
    Ok(rows.into_iter().find(|row| row.entry_id == entry_id))
}

async fn read_note(
    deps: &Deps,
    session_id: &str,
    entry_id: &str,
) -> Result<Option<Withdrawal>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let key = note_key(session_id, entry_id);
    let stored = crate::state::state_get(&deps.iii, SCOPE, &key, timeout).await?;
    if stored.is_null() {
        return Ok(None);
    }
    let note: Note = serde_json::from_value(stored)
        .map_err(|e| HarnessError::State(format!("withdrawn note parse: {e}")))?;
    Ok(Some(note.withdrawn))
}

/// The note of a message taken back, `None` when nobody did. One whose row is
/// marked and not noted yet is finished here.
async fn noted(
    deps: &Deps,
    session_id: &str,
    entry_id: &str,
) -> Result<Option<Withdrawal>, HarnessError> {
    if let Some(note) = read_note(deps, session_id, entry_id).await? {
        return Ok(Some(note));
    }
    let Some(row) = stored_row(deps, session_id, entry_id).await? else {
        return Ok(None);
    };
    if let Some(note) = &row.withdrawn {
        settle(deps, &row, note).await?;
    }
    Ok(row.withdrawn)
}

/// Finish a message whose row is marked: note it, then let the row go. A note
/// that is there already may have lost its words since, and stays.
async fn settle(deps: &Deps, row: &QueuedMessage, note: &Withdrawal) -> Result<(), HarnessError> {
    if read_note(deps, &row.session_id, &row.entry_id)
        .await?
        .is_none()
    {
        put_note(deps, &row.session_id, &row.entry_id, note).await?;
    }
    let timeout = deps.cfg().await.session_timeout_ms;
    if let Err(error) =
        crate::state::delete_queued(&deps.iii, &row.session_id, &row.id, timeout).await
    {
        // Nobody reads it, and the next `forget_words` finds it.
        tracing::warn!(session_id = %row.session_id, %error, "could not delete the row of a message taken back");
    }
    Ok(())
}

async fn put_note(
    deps: &Deps,
    session_id: &str,
    entry_id: &str,
    note: &Withdrawal,
) -> Result<(), HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let key = note_key(session_id, entry_id);
    let note = Note {
        session_id: session_id.to_string(),
        entry_id: entry_id.to_string(),
        withdrawn: note.clone(),
    };
    let note = serde_json::to_value(note)
        .map_err(|e| HarnessError::State(format!("withdrawn note serialize: {e}")))?;
    crate::state::state_set(&deps.iii, SCOPE, &key, note, timeout).await
}

async fn list_notes(deps: &Deps) -> Result<Vec<Note>, HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let stored = crate::state::state_list(&deps.iii, SCOPE, timeout).await?;
    Ok(crate::state::parse_list(&stored))
}

fn refused(entry_id: &str) -> HarnessError {
    HarnessError::rejected(
        "message_withdrawn",
        "This message was taken back before it arrived, so it is not sent.",
        serde_json::json!({ "entry_id": entry_id }),
    )
}

/// Refuse a send whose message was taken back. The caller holds what keeps a
/// withdraw out until the message is queued or appended.
pub(crate) fn refuse_withdrawn<'a>(
    deps: &'a Deps,
    session_id: &'a str,
    entry_id: &'a str,
) -> BoxFuture<'a, Result<(), HarnessError>> {
    Box::pin(async move {
        match noted(deps, session_id, entry_id).await? {
            Some(_) => Err(refused(entry_id)),
            None => Ok(()),
        }
    })
}

pub(crate) fn is_withdrawn<'a>(
    deps: &'a Deps,
    session_id: &'a str,
    entry_id: &'a str,
) -> BoxFuture<'a, Result<bool, HarnessError>> {
    Box::pin(async move { Ok(read_note(deps, session_id, entry_id).await?.is_some()) })
}

/// Before `row` goes to the transcript: one that was taken back is dropped
/// instead. Its write can land after its send had failed, and after the
/// answer that it never came.
pub(crate) fn drop_withdrawn<'a>(
    deps: &'a Deps,
    row: &'a QueuedMessage,
) -> BoxFuture<'a, Result<bool, HarnessError>> {
    Box::pin(async move {
        if !is_withdrawn(deps, &row.session_id, &row.entry_id).await? {
            return Ok(false);
        }
        let timeout = deps.cfg().await.session_timeout_ms;
        crate::state::delete_queued(&deps.iii, &row.session_id, &row.id, timeout).await?;
        Ok(true)
    })
}

/// The earlier send of a message that waits in the queue, when the harness
/// died before it noted the key: a repeat of it changes nothing. `None` when
/// nothing would ever read the row, neither a turn that `goes_on` nor a person
/// who sees it held: then the repeat is what gets it an answer.
pub(crate) fn waiting_send<'a>(
    deps: &'a Deps,
    session_id: &'a str,
    entry_id: &'a str,
    turn_id: &'a str,
    goes_on: bool,
) -> BoxFuture<'a, Result<Option<IdemRecord>, HarnessError>> {
    Box::pin(async move {
        let row = stored_row(deps, session_id, entry_id).await?;
        let Some(row) = row.filter(|row| row.held || goes_on) else {
            return Ok(None);
        };
        let person = row.written_at.is_some() && row.voice.is_none();
        Ok(Some(IdemRecord::of(
            session_id,
            turn_id,
            entry_id,
            &row.message,
            person,
        )))
    })
}

pub async fn states(
    deps: &Deps,
    req: MessageStatesRequest,
) -> Result<MessageStatesResponse, HarnessError> {
    if req.entry_ids.len() > MAX_IDS {
        return Err(HarnessError::InvalidRequest(format!(
            "at most {MAX_IDS} entry_ids at once, got {}",
            req.entry_ids.len()
        )));
    }
    let timeout = deps.cfg().await.session_timeout_ms;
    let session = deps.session().await;
    // Before the transcript: a message only ever moves from here to there.
    let rows = list_stored(&deps.iii, &req.session_id, timeout).await?;
    let mut messages = Vec::with_capacity(req.entry_ids.len());
    for entry_id in req.entry_ids {
        let row = rows.iter().find(|row| row.entry_id == entry_id);
        let is_withdrawn = match row {
            Some(row) => row.withdrawn.is_some(),
            None => is_withdrawn(deps, &req.session_id, &entry_id).await?,
        };
        let (state, text) = if is_withdrawn {
            (State::Withdrawn, None)
        } else if let Some(message) = session.message(&req.session_id, &entry_id).await? {
            (State::InChat, Some(text_of(&message)))
        } else if let Some(row) = row {
            let state = if row.held { State::Held } else { State::Queued };
            (state, Some(text_of(&row.message)))
        } else {
            (State::NeverSeen, None)
        };
        messages.push(MessageState {
            entry_id,
            state,
            text,
        });
    }
    Ok(MessageStatesResponse { messages })
}

/// Drop the words of messages taken back longer than `idem_ttl_secs` before
/// `now`; that they were taken back stays. Runs with the pending sweep.
pub async fn forget_words(deps: &Deps, now: i64) -> Result<u64, HarnessError> {
    let cfg = deps.cfg().await;
    let timeout = cfg.session_timeout_ms;
    for row in crate::state::list_all_stored(&deps.iii, timeout).await? {
        if let Some(note) = &row.withdrawn {
            settle(deps, &row, note).await?;
        }
    }
    let mut forgotten = 0;
    for note in list_notes(deps).await? {
        let withdrawn = note.withdrawn;
        if withdrawn.has_words() && is_over(&withdrawn, now, cfg.idem_ttl_secs) {
            let withdrawn = withdrawn.without_words();
            put_note(deps, &note.session_id, &note.entry_id, &withdrawn).await?;
            forgotten += 1;
        }
    }
    Ok(forgotten)
}

/// The chat is deleted, and what was taken back in it goes along.
pub(crate) async fn purge(deps: &Deps, session_id: &str) -> Result<(), HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    for note in list_notes(deps).await? {
        if note.session_id == session_id {
            let key = note_key(session_id, &note.entry_id);
            crate::state::state_delete(&deps.iii, SCOPE, &key, timeout).await?;
        }
    }
    Ok(())
}
