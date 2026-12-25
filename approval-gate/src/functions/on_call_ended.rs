//! `approval::on-call-ended` — the harness tells the gate that a held call
//! ended without a decision while its turn goes on, as after a crash. Purges
//! the call's pending record, so its card goes. Calls that end with their turn
//! or session are purged there (`on_turn_completed`, `on_session_deleted`).
//!
//! Only the hold that ended: a model can use a call id again, and the record
//! of a later hold under the same key stays. The removal is therefore one
//! compare-and-set from the value read to `null`, as for the leftover of a
//! settled refusal (`resolve::settle_leftover`), and the `null` stays as there.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::Deps;
use crate::error::ApprovalError;
use crate::pending;
use crate::types::{EventAck, PendingResolvedEvent, ResolvedOutcome, now_ms, validate_id};

/// The held call that ended.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct CallEndedRequest {
    pub session_id: String,
    pub turn_id: String,
    pub function_call_id: String,
    /// When the call ended (ms epoch). A record written after that is a later
    /// hold's and stays.
    pub ended_at: i64,
}

/// `ok` only when the record is gone or was never this hold's: the harness
/// tries again after an error.
pub async fn handle(deps: &Deps, req: CallEndedRequest) -> Result<EventAck, ApprovalError> {
    validate_id("session_id", &req.session_id)?;
    validate_id("function_call_id", &req.function_call_id)?;
    let iii = deps.iii.as_ref();
    let unavailable = |what: &str, error: String| {
        ApprovalError::StateUnavailable(format!("pending record {what} failed: {error}"))
    };
    let read = pending::read(iii, &req.session_id, &req.function_call_id)
        .await
        .map_err(|e| unavailable("read", e.to_string()))?;
    let Some((record, stored)) = read
        .filter(|(record, _)| record.turn_id == req.turn_id && record.pending_at <= req.ended_at)
    else {
        return Ok(EventAck { ok: true });
    };
    let swapped = pending::swap(
        iii,
        &req.session_id,
        &req.function_call_id,
        &stored,
        Value::Null,
    )
    .await
    .map_err(|e| unavailable("removal", e.to_string()))?;
    if !swapped {
        return Err(unavailable("removal", "the record changed".into()));
    }
    tracing::info!(
        session_id = %record.session_id,
        function_call_id = %record.function_call_id,
        "held call ended without a decision: pending approval purged"
    );
    deps.sink
        .pending_resolved(&PendingResolvedEvent {
            session_id: record.session_id,
            turn_id: record.turn_id,
            function_call_id: record.function_call_id,
            function_id: record.function_id,
            outcome: ResolvedOutcome::Aborted,
            reason: None,
            session_metadata: record.session_metadata,
            resolved_at: now_ms(),
        })
        .await;
    Ok(EventAck { ok: true })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::pending::PENDING_SCOPE;
    use crate::testkit::{
        BootOpts, log_snapshot, settle, state_get, state_set, wait_for, with_stack,
    };

    /// Only the card of the call that ended goes, one whose approval was cut
    /// short (`approved`) too, and those who watch hear of it once.
    #[tokio::test(flavor = "multi_thread")]
    async fn purges_only_the_call_that_ended_and_emits_aborted() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            for (cid, approved) in [("c_1", true), ("c_2", false)] {
                state_set(
                    &stack.iii,
                    PENDING_SCOPE,
                    &format!("s_1/{cid}"),
                    json!({
                        "session_id": "s_1",
                        "turn_id": "t_1",
                        "function_call_id": cid,
                        "function_id": "shell::run",
                        "kind": "function",
                        "pending_at": 100,
                        "approved": approved,
                    }),
                )
                .await;
            }

            let ended = CallEndedRequest {
                session_id: "s_1".into(),
                turn_id: "t_1".into(),
                function_call_id: "c_1".into(),
                ended_at: 105,
            };
            // The same id held again later is another hold.
            let earlier = CallEndedRequest {
                ended_at: 99,
                ..ended.clone()
            };
            handle(&stack.deps, earlier).await.unwrap();
            assert!(
                !state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_null()
            );
            handle(&stack.deps, ended.clone()).await.unwrap();
            handle(&stack.deps, ended).await.unwrap();

            assert!(
                state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_null()
            );
            assert!(
                !state_get(&stack.iii, PENDING_SCOPE, "s_1/c_2")
                    .await
                    .is_null()
            );
            assert!(
                wait_for(3_000, || !log_snapshot(&stack.resolved).is_empty()).await,
                "pending_resolved should reach the recorder"
            );
            settle().await;
            let events = log_snapshot(&stack.resolved);
            assert_eq!(events.len(), 1);
            assert_eq!(events[0]["outcome"], json!("aborted"));
            assert_eq!(events[0]["function_call_id"], json!("c_1"));
        })
        .await;
    }

    /// The harness must hear that the card may still be there.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_read_is_an_error() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            stack.iii.shutdown();
            let ended = CallEndedRequest {
                session_id: "s_1".into(),
                turn_id: "t_1".into(),
                function_call_id: "c_1".into(),
                ended_at: 105,
            };
            assert!(matches!(
                handle(&stack.deps, ended).await,
                Err(ApprovalError::StateUnavailable(_))
            ));
        })
        .await;
    }
}
