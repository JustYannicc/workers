//! What a bot changes in a comment it wrote before, which some do again and
//! again. It waits until the comment stands still, and then only the last text is
//! told: without webhooks once a later look finds it unchanged, with them after
//! `max_wait_ms` without another edit.
//!
//! It waits as a job of its own, so it goes where a digest goes: over a restart,
//! and to the next observer when this one leaves. Nobody publishes that job.

use super::actionable::{Actionable, actionable, digest_of, state_key, tell};
use super::notifications::{NotificationPolicy, effective};
use super::types::{Data, Job, PrEvent, Subscriber};

/// A bot that never stops editing is told after so long, in milliseconds.
const LONGEST: i64 = 30 * 60 * 1000;
const WAITS: &str = "edit:";

/// Whether this job is an edit that waits. Its `payload` lists the last one, and
/// has the `event_id` of the first: a next observer goes on counting from there.
pub(super) fn waits(job_id: &str) -> bool {
    job_id.starts_with(WAITS)
}
fn job_id(state_key: &str, comment: &str) -> String {
    format!("{WAITS}{state_key}:{comment}")
}

/// Puts an edit in the place of the one before it.
pub(super) fn wait(
    data: &mut Data,
    event: &PrEvent,
    sub: &Subscriber,
    policy: &NotificationPolicy,
    now: i64,
    found: Actionable,
) {
    let key = state_key(&sub.id, &event.watch_id);
    let id = job_id(&key, &event.entity);
    let state = data.notification_state.get(&key);
    if state.is_some_and(|s| s.seen.contains(&found.semantic)) {
        // It is back to what was told.
        data.jobs.remove(&id);
        return;
    }
    // One that was held for this observer is older than now.
    let stored = data.event_history.get(&event.event_id);
    let at = stored.map_or(now, |e| e.created_at);
    let mut since = at;
    let mut payload = digest_of(event);
    payload.items.push(found.item);
    if let Some(Job::ReviewNotify {
        event: last,
        payload: before,
        first_at,
        ..
    }) = data.jobs.get(&id)
    {
        if last.detail == event.detail {
            return;
        }
        payload.event_id.clone_from(&before.event_id);
        since = first_at.unwrap_or(at);
    }
    let quiet = at.saturating_add(policy.max_wait_ms as i64);
    data.jobs.insert(
        id,
        Job::ReviewNotify {
            event: Box::new(event.clone()),
            target: Box::new(sub.clone()),
            payload: Box::new(payload),
            due_at: quiet.min(since.saturating_add(LONGEST)),
            first_at: Some(since),
        },
    );
}

/// The comment of `event` says something else now, or is gone: what it said
/// before is no news any more.
pub(super) fn forget(data: &mut Data, event: &PrEvent, sub: &Subscriber) {
    if event.kind.starts_with("issue_comment:") {
        let key = state_key(&sub.id, &event.watch_id);
        data.jobs.remove(&job_id(&key, &event.entity));
    }
}

/// Tells an edit that waited.
fn let_out(data: &mut Data, id: &str, sub: &Subscriber, policy: &NotificationPolicy, now: i64) {
    let Some(Job::ReviewNotify { event, .. }) = data.jobs.get(id).cloned() else {
        return;
    };
    data.jobs.remove(id);
    if let Some(found) = actionable(&event, policy) {
        tell(data, &event, sub, policy, now, found);
    }
}

/// The watch ends: whatever waits for this observer is told before that.
pub(super) fn let_all_out(
    data: &mut Data,
    watch_id: &str,
    sub: &Subscriber,
    policy: &NotificationPolicy,
    now: i64,
) {
    let all = job_id(&state_key(&sub.id, watch_id), "");
    let ids = data.jobs.keys().filter(|id| id.starts_with(&all));
    let ids: Vec<String> = ids.cloned().collect();
    for id in ids {
        let_out(data, &id, sub, policy, now);
    }
}

/// Tells the edits that have waited for too long, and those that `stood_still`,
/// which gets the last edit and when its quiet time is over.
pub(super) fn settle(
    data: &mut Data,
    default: &NotificationPolicy,
    now: i64,
    stood_still: impl Fn(&PrEvent, i64) -> bool,
) {
    let mut ready = Vec::new();
    for (id, job) in data.jobs.iter().filter(|(id, _)| waits(id)) {
        if let Job::ReviewNotify {
            event,
            target,
            due_at,
            first_at,
            ..
        } = job
        {
            let too_long = first_at.is_some_and(|since| now - since >= LONGEST);
            if too_long || stood_still(event, *due_at) {
                ready.push((id.clone(), target.id.clone()));
            }
        }
    }
    for (id, target) in ready {
        let Some(sub) = data.subscribers.get(&target).cloned() else {
            data.jobs.remove(&id);
            continue;
        };
        let policy = effective(&sub, default);
        let_out(data, &id, &sub, &policy, now);
    }
}
