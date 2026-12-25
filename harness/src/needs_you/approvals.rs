//! The Needs-you index's approval items: calls approval-gate holds for a
//! person. Its events are fire-and-forget, at-most-once and unordered, so
//! the live events keep the items current and `approval::list-pending` (the
//! gate's reconciliation read) corrects them at boot, on every engine worker
//! change (the gate restarting, or coming up after the harness) and every
//! [`RECONCILE_EVERY`]. A gate that is gone holds nothing: its items clear.

use std::collections::BTreeMap;
use std::sync::Arc;

use iii_sdk::errors::Error;
use iii_sdk::{Capture, RegisterFunction, Source};
use serde_json::{Value, json};

use super::{Item, approval_draft, approval_item_id, place};
use crate::deps::Deps;
use crate::observed::Delivered;
use crate::types::message::AgentMessage;

pub const CREATED_FN: &str = "approval::on-pending-created";
pub const RESOLVED_FN: &str = "approval::on-pending-resolved";
pub const LIST_PENDING_FN: &str = "approval::list-pending";
pub const RESOLVE_FN: &str = "approval::resolve";
/// Told of a held call that ended without a decision ([`spawn_calls_ended`]).
pub const CALL_ENDED_FN: &str = "approval::on-call-ended";
/// The observer target of both approval events.
pub const ON_APPROVAL_ID: &str = "harness::needs-you::on-approval";
/// `approval::list-pending`'s largest page.
const PAGE: u64 = 500;
/// The most pages a reconcile reads.
const MAX_PAGES: usize = 20;
/// How often the approval items are reconciled with the gate when no
/// engine worker change asks for it sooner.
pub const RECONCILE_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Apply one approval event the gate called: `created` sets the held
/// call's item, `resolved` clears it.
pub async fn on_event(deps: &Deps, function_id: &str, event: &Value) {
    match function_id {
        CREATED_FN => {
            let Some(draft) = approval_draft(event) else {
                return;
            };
            let item = place(deps, draft).await;
            let change = deps
                .needs_you
                .approval_created(item, AgentMessage::now_ms());
            super::announce(deps, change).await;
        }
        RESOLVED_FN => {
            let (Some(session_id), Some(function_call_id)) = (
                event.get("session_id").and_then(Value::as_str),
                event.get("function_call_id").and_then(Value::as_str),
            ) else {
                return;
            };
            let id = approval_item_id(session_id, function_call_id);
            let change = deps
                .needs_you
                .approval_resolved(&id, AgentMessage::now_ms());
            super::announce(deps, change).await;
        }
        _ => {}
    }
}

/// How often, and how far apart, [`spawn_calls_ended`] tries: for 25 s.
const ENDED_ATTEMPTS: u32 = 6;
#[cfg(not(test))]
const ENDED_RETRY: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(test)]
const ENDED_RETRY: std::time::Duration = std::time::Duration::from_millis(100);

/// Tell the gate that `calls` of a turn end now without its decision while the
/// turn goes on, so that their cards go. In the background: a card that stays
/// can no longer run anything, and it goes with the turn at the latest. So it
/// does with a gate too old to have the function. Any call can have one: the
/// gate also asks about a folder after a call ran.
pub fn spawn_calls_ended(
    deps: &Deps,
    session_id: &str,
    turn_id: &str,
    calls: Vec<String>,
) -> tokio::task::JoinHandle<()> {
    let ended_at = AgentMessage::now_ms();
    let deps = deps.clone();
    let (session_id, turn_id) = (session_id.to_string(), turn_id.to_string());
    tokio::spawn(async move {
        for call in calls {
            for attempt in 0..ENDED_ATTEMPTS {
                if attempt > 0 {
                    tokio::time::sleep(ENDED_RETRY).await;
                }
                match tell_ended(&deps, &session_id, &turn_id, &call, ended_at).await {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(error) => {
                        tracing::debug!(%session_id, call, %error, "could not tell approval-gate that a held call ended");
                    }
                }
            }
        }
    })
}

/// How long [`calls_ended`] may wait for the gate, for all its calls together.
#[cfg(not(test))]
pub const ENDED_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(test)]
pub const ENDED_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

/// [`spawn_calls_ended`], but with the first try of each call waited for when
/// the gate is there, for at most `wait` together. What that takes is taken off
/// `wait`. Cards of calls that ended are removed, a later hold's card stays.
pub async fn calls_ended(
    deps: &Deps,
    session_id: &str,
    turn_id: &str,
    calls: Vec<String>,
    wait: &mut std::time::Duration,
) {
    let ended_at = AgentMessage::now_ms();
    let bound = deps.hooks.approval_gate_bound();
    let start = tokio::time::Instant::now();
    let until = start + *wait;
    let tries = calls.into_iter().map(|call| async move {
        let told = async {
            bound
                && matches!(
                    tell_ended(deps, session_id, turn_id, &call, ended_at).await,
                    Ok(true)
                )
        };
        let told = tokio::time::timeout_at(until, told).await.unwrap_or(false);
        (!told).then_some(call)
    });
    let left: Vec<String> = futures_util::future::join_all(tries)
        .await
        .into_iter()
        .flatten()
        .collect();
    *wait = wait.saturating_sub(start.elapsed());
    if !left.is_empty() {
        spawn_calls_ended(deps, session_id, turn_id, left);
    }
}

/// One try. `Ok(true)` when nothing is left to tell, `Ok(false)` while the gate
/// does not have the function.
async fn tell_ended(
    deps: &Deps,
    session_id: &str,
    turn_id: &str,
    call: &str,
    ended_at: i64,
) -> Result<bool, String> {
    if deps.function_known_absent(CALL_ENDED_FN).await {
        return Ok(false);
    }
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    // Cards of calls that ended are removed, a later hold's card stays.
    let record = crate::state::get_turn_unhydrated(&deps.iii, session_id, timeout_ms)
        .await
        .map_err(|error| error.to_string())?;
    let held_again = record.is_some_and(|record| {
        record.turn_id == turn_id
            && record
                .calls
                .get(call)
                .is_some_and(|held| held.state == crate::types::turn::CallState::Pending)
    });
    if held_again {
        return Ok(true);
    }
    deps.iii
        .call(iii_sdk::protocol::CallRequest {
            function_id: CALL_ENDED_FN.into(),
            payload: json!({
                "session_id": session_id,
                "turn_id": turn_id,
                "function_call_id": call,
                "ended_at": ended_at,
            }),
            action: None,
            timeout_ms: Some(timeout_ms),
        })
        .await
        .map(|_| true)
        .map_err(|error| error.to_string())
}

/// What the gate holds, as read.
pub(crate) struct Pending {
    pub records: Vec<Value>,
    /// Every page was read: an item missing from `records` is resolved.
    pub complete: bool,
}

/// Whether a call failed because the function is not registered.
fn not_registered(error: &Error) -> bool {
    match error {
        Error::Remote { code, .. } => {
            code.eq_ignore_ascii_case("not_found") || code == "function_not_found"
        }
        _ => false,
    }
}

/// Every record the gate holds, across pages. A gate that is not there
/// holds nothing (complete and empty). `None` when the read failed: the
/// items stay as they are.
async fn pending(deps: &Deps) -> Option<Pending> {
    let absent = Pending {
        records: Vec::new(),
        complete: true,
    };
    if deps.function_known_absent(LIST_PENDING_FN).await {
        return Some(absent);
    }
    let timeout_ms = deps.cfg().await.dispatch_timeout_ms;
    let mut records = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut payload = json!({ "limit": PAGE });
        if let Some(cursor) = &cursor {
            payload["cursor"] = json!(cursor);
        }
        let page = deps
            .iii
            .call(iii_sdk::protocol::CallRequest {
                function_id: LIST_PENDING_FN.into(),
                payload,
                action: None,
                timeout_ms: Some(timeout_ms),
            })
            .await;
        let page = match page {
            Ok(page) => page,
            // Gone between the registry snapshot and the call.
            Err(error) if not_registered(&error) && cursor.is_none() => return Some(absent),
            Err(error) => {
                tracing::debug!(%error, "needs-you: approval::list-pending failed");
                return None;
            }
        };
        // A reply without the list says nothing of what the gate holds:
        // keep the items (`{"pending": []}` is an empty gate).
        let Some(list) = page.get("pending").and_then(Value::as_array) else {
            tracing::debug!("needs-you: approval::list-pending answered no pending list");
            return None;
        };
        records.extend(list.iter().cloned());
        cursor = page
            .get("next_cursor")
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty() && cursor.as_deref() != Some(*next))
            .map(str::to_owned);
        if cursor.is_none() {
            return Some(Pending {
                records,
                complete: true,
            });
        }
    }
    tracing::warn!(
        pages = MAX_PAGES,
        "needs-you: approval::list-pending has more pages than read; no approval item clears"
    );
    Some(Pending {
        records,
        complete: false,
    })
}

/// Make the approval items what the gate holds now, leaving those a live
/// event changed meanwhile. A truncated read only adds and updates items.
pub async fn reconcile(deps: &Deps) {
    let started = deps.needs_you.generation();
    let Some(pending) = pending(deps).await else {
        return;
    };
    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    for record in &pending.records {
        if let Some(draft) = approval_draft(record) {
            let item = place(deps, draft).await;
            items.insert(item.id.clone(), item);
        }
    }
    let count = items.len();
    // Every revision the batch takes is kept before any of it is visible.
    // When that mark cannot be kept, the batch waits for the next round:
    // the index stays as it was, and nothing is announced.
    let changes = count
        + if pending.complete {
            deps.needs_you.approval_count()
        } else {
            0
        };
    if !super::keep_revisions(deps, changes as u64).await {
        tracing::warn!(
            changes,
            "needs-you: the revision mark a reconcile needs could not be kept; the batch waits for the next round"
        );
        return;
    }
    let events = deps.needs_you.reconcile_approvals(
        started,
        items,
        pending.complete,
        AgentMessage::now_ms(),
    );
    super::announce(deps, events).await;
    tracing::debug!(count, "needs-you: approval items reconciled with the gate");
}

/// Reconcile once now, then on every engine worker change (coalesced) and
/// at least every [`RECONCILE_EVERY`].
pub async fn run(deps: Arc<Deps>) {
    loop {
        reconcile(&deps).await;
        next_round(&deps.kicks.needs_you).await;
    }
}

/// Until the next reconcile: an engine worker change (`kick`), or
/// [`RECONCILE_EVERY`] without one.
pub(crate) async fn next_round(kick: &tokio::sync::Notify) {
    let _ = tokio::time::timeout(RECONCILE_EVERY, kick.notified()).await;
}

/// Only the engine's delivery of an observed approval event reaches the
/// index: a direct call of the target could forge a held call.
fn is_activation() -> bool {
    iii_sdk::current_invocation().is_some_and(|ctx| ctx.activation.is_some())
}

/// Register [`ON_APPROVAL_ID`], observe both approval events with it, and
/// start the reconcile loop. The observers stay pending until the gate
/// registers its events.
pub fn register(deps: &Arc<Deps>) {
    let target_deps = deps.clone();
    deps.iii.register_function(
        ON_APPROVAL_ID,
        RegisterFunction::new_async(move |delivered: Delivered<Value>| {
            let deps = target_deps.clone();
            async move {
                if !is_activation() {
                    return Ok::<_, Error>(json!({ "ok": false }));
                }
                if let Some(event) = &delivered.output {
                    on_event(&deps, &delivered.function_id, event).await;
                }
                Ok::<_, Error>(json!({ "ok": true }))
            }
        })
        .description(
            "Internal: keep the Needs-you index's approval items as approval-gate holds and \
             resolves calls (the observer target of approval::on-pending-created and \
             approval::on-pending-resolved).",
        )
        .metadata(json!({ "internal": true })),
    );
    for source in [CREATED_FN, RESOLVED_FN] {
        let iii = deps.iii.clone();
        let _observer = crate::observers::keep(move || {
            iii.observe(
                Source::function(source).capture([Capture::Output]),
                ON_APPROVAL_ID,
            )
        });
    }
    tokio::spawn(run(deps.clone()));
    tracing::info!(
        function_id = ON_APPROVAL_ID,
        "needs-you: observing approval-gate's held calls"
    );
}
