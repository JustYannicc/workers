//! Where the turns meet a chat's wait for its usage limit: a turn starts, a
//! turn ends, a chat goes. None of it fails a turn.

use serde_json::{Map, Value, json};

use super::{Ended, How, Limit, Trier, WaitState, decide, store};
use crate::child_report::ChildTurn;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::ext_turn::ExtTurnRecord;
use crate::types::message::AgentMessage;
use crate::types::turn::{TurnFailure, TurnRecord, TurnStatus};

/// Read which chats have a record, before turns are recovered. A failed read
/// is only logged: the loop reads them again.
pub async fn recover(deps: &Deps) {
    if let Err(error) = store::all(deps).await {
        tracing::warn!(%error, "could not read the chats that wait for a usage limit");
    }
}

/// A turn is about to start on the chat. Says so on its record, if it has one.
/// An error only for [`Trier::Harness`], whose turn must not start then: the
/// chat stopped waiting at this very moment, or nobody can tell.
pub(crate) async fn starting(deps: &Deps, session_id: &str, by: Trier) -> Result<(), HarnessError> {
    if by == Trier::Person && !deps.limit_waits.has(session_id) {
        return Ok(());
    }
    let now = AgentMessage::now_ms();
    let marked = store::update(deps, session_id, |wait| {
        let due = wait.is_some_and(|wait| decide::is_due(wait, now));
        if by == Trier::Harness && !due {
            return Err(HarnessError::rejected(
                "limit_changed",
                "The conversation no longer waits for its usage limit.",
                json!({ "session_id": session_id }),
            ));
        }
        Ok(wait.cloned().map(|mut wait| {
            wait.shown.trying = Some(by);
            wait.shown.last_tried_at_ms = Some(now);
            wait
        }))
    })
    .await;
    match marked {
        Err(error) if by == Trier::Person => {
            tracing::warn!(session_id, %error, "could not note a try of a usage limit");
            Ok(())
        }
        marked => marked.map(|_| ()),
    }
}

/// A turn of iii's own loop ended, and no message follows it into the same
/// limit. Before its cancel signal is cleared: a stop the record does not
/// carry yet counts.
pub(crate) async fn turn_ended(deps: &Deps, record: &TurnRecord) {
    let stopped =
        record.abort || record.stopped_at.is_some() || deps.cancels.is_fired(&record.turn_id);
    settle(
        deps,
        Ended {
            session_id: record.session_id.clone(),
            turn_id: record.turn_id.clone(),
            harness: None,
            provider: record.options.provider.clone(),
            model: Some(record.options.model.clone()),
            account: record.account.as_ref().map(|account| account.id.clone()),
            can_carry_on: true,
            how: how(record.status, stopped, record.failure.as_ref(), false),
        },
    )
    .await;
}

/// [`turn_ended`] for a turn another harness ran. `notice`: the code of the
/// error the harness ended it with, when its worker did not.
pub(crate) async fn foreign_turn_ended(deps: &Deps, record: &ExtTurnRecord, notice: Option<&str>) {
    let session_id = record.session_id.as_str();
    let not_started = notice == Some("harness_start_failed");
    let failure = record.failure.as_ref();
    let mut how = how(record.status, record.stopping, failure, not_started);
    let known = deps.limit_waits.has(session_id);
    if !known && !matches!(how, How::Limit(_)) {
        return;
    }
    if record.status == TurnStatus::Failed
        && !record.stopping
        && compacted(deps, record).await
        && !tried_by_harness(deps, session_id).await
    {
        how = How::Compact;
    }
    settle(
        deps,
        Ended {
            session_id: record.session_id.clone(),
            turn_id: record.turn_id.clone(),
            harness: Some(record.harness.clone()),
            provider: record.provider.clone(),
            model: record.model.clone(),
            account: record.account.as_ref().map(|account| account.id.clone()),
            can_carry_on: record.retry,
            how,
        },
    )
    .await;
}

fn how(status: TurnStatus, stopped: bool, failure: Option<&TurnFailure>, not_started: bool) -> How {
    if status != TurnStatus::Failed || stopped {
        return How::Over;
    }
    match failure {
        Some(failure) if failure.code == crate::accounts::USAGE_LIMIT_CODE => {
            let details = failure.details.as_ref();
            How::Limit(Limit {
                window: details.and_then(|details| details.window.clone()),
                resets_at_ms: details
                    .and_then(|details| details.resets_at_ms)
                    .and_then(|at| i64::try_from(at).ok()),
                picked: Value::Null,
            })
        }
        // The router is gone: the engine's own answer, which nobody marks as
        // passing.
        Some(failure)
            if failure.retryable || failure.code.eq_ignore_ascii_case("function_not_found") =>
        {
            How::Unreached
        }
        None if not_started => How::Unreached,
        _ => How::Over,
    }
}

/// Whether the turn's message was `/compact`. Unreadable, it counts as one:
/// then nothing starts by itself.
async fn compacted(deps: &Deps, record: &ExtTurnRecord) -> bool {
    let Some(entry_id) = record.user_entry_id.as_deref() else {
        return false;
    };
    let session = deps.session().await;
    match session.message(&record.session_id, entry_id).await {
        Ok(message) => message
            .as_ref()
            .is_some_and(|message| crate::compaction::parse_message(message).is_some()),
        Err(error) => {
            tracing::warn!(session_id = %record.session_id, %error, "could not read the message a failed turn started with");
            true
        }
    }
}

/// A turn the harness started runs the answer again, whatever message the
/// turn before it had.
async fn tried_by_harness(deps: &Deps, session_id: &str) -> bool {
    let wait = store::get(deps, session_id).await.ok().flatten();
    wait.is_some_and(|wait| wait.shown.trying == Some(Trier::Harness))
}

async fn settle(deps: &Deps, mut ended: Ended) {
    let session_id = ended.session_id.clone();
    if let How::Limit(limit) = &mut ended.how {
        limit.picked = picks(deps, &session_id).await;
    } else if !deps.limit_waits.has(&session_id) {
        return;
    }
    let carry_on = deps.cfg().await.limits.carry_on;
    let now = AgentMessage::now_ms();
    let settled = store::update(deps, &session_id, |wait| {
        Ok(decide::next(wait, &ended, carry_on, now))
    })
    .await;
    if let Err(error) = settled {
        tracing::warn!(%session_id, %error, "could not keep what a chat does at its usage limit");
    }
}

/// The end of the chat's last turn, for a harness that died before it noted it.
pub(super) async fn missed_end(deps: &Deps, last: &ChildTurn) {
    match last {
        ChildTurn::Iii(record) => turn_ended(deps, record).await,
        ChildTurn::Foreign(record) => foreign_turn_ended(deps, record, None).await,
    }
}

/// The accounts a conversation is set to, in every family.
pub(super) fn picks_in(metadata: &Map<String, Value>) -> Value {
    json!([
        metadata.get(crate::accounts::SESSION_KEY),
        metadata.get(crate::accounts::SESSION_ACCOUNTS_KEY)
    ])
}

/// [`picks_in`] now; null, which no conversation's equal, when it can't be read.
pub(super) async fn picks(deps: &Deps, session_id: &str) -> Value {
    match deps.session().await.metadata_of(session_id).await {
        Ok(metadata) => metadata.as_ref().map_or(Value::Null, picks_in),
        Err(error) => {
            tracing::warn!(session_id, %error, "could not read the accounts of a chat at its usage limit");
            Value::Null
        }
    }
}

/// Whether the chat still waits, so its failure is not told to the
/// conversation that started it as a sub-agent: it hears the end, or that the
/// chat no longer waits ([`crate::child_report::tell_held_end`]).
pub(crate) async fn holds_report(deps: &Deps, session_id: &str) -> bool {
    if !deps.limit_waits.has(session_id) {
        return false;
    }
    let wait = store::get(deps, session_id).await.ok().flatten();
    wait.is_some_and(|wait| wait.shown.state == WaitState::Waiting)
}

/// The chat is deleted, or its last turn's record is: nothing of it may start.
pub(crate) async fn forget(deps: &Deps, session_id: &str) {
    if !deps.limit_waits.has(session_id) {
        return;
    }
    if let Err(error) = store::update(deps, session_id, |_| Ok(None)).await {
        tracing::warn!(session_id, %error, "could not drop a chat's wait for its usage limit");
    }
}
