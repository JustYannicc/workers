//! What happens to a watch while nobody observes it.
//!
//! An agent's observer usually delivers once and is gone until the agent
//! observes again at the end of its turn. What comes in between is held with
//! the watch, and told once when somebody listens again. So is what the
//! observer that left had not been told yet.

use super::actionable::{forget_told, state_key};
use super::listeners::{listens, observed};
use super::notifications::{self, NotificationPolicy, NotificationProfile, StoredEvent};
use super::types::{Data, Job, Subscriber, Watch};

/// The most events a watch holds; the oldest go first.
const HELD: usize = 1000;

/// Under which a watch keeps what the observer that left was told.
fn left_key(watch_id: &str) -> String {
    format!("left:{watch_id}")
}

fn hold(w: &mut Watch, event_id: String) {
    if w.held.contains(&event_id) {
        return;
    }
    if w.held.len() >= HELD {
        w.held.remove(0);
    }
    w.held.push(event_id);
}

/// Holds an event that was just stored, when nobody listens to its watch.
pub(crate) fn keep(d: &mut Data, watch_id: &str, event_id: &str) {
    let unheard = |w: &Watch| !observed(d, watch_id, w);
    if d.watches.get(watch_id).is_some_and(unheard)
        && let Some(w) = d.watches.get_mut(watch_id)
    {
        hold(w, event_id.to_owned());
    }
}

/// The events a job would have told, in their order.
fn untold(job: &Job, gone: &[String]) -> Option<(String, Vec<String>)> {
    let (event, target, ids) = match job {
        Job::Notify { event, target } => (event, target, vec![event.event_id.clone()]),
        Job::ReviewNotify {
            event,
            target,
            payload,
            ..
        } => {
            let items = payload.items.iter().map(|i| i.event_id.clone());
            let failures = payload.failures.iter().map(|f| f.event_id.clone());
            let mut ids: Vec<_> = items.chain(failures).collect();
            if ids.is_empty() {
                ids.push(payload.event_id.clone());
            }
            (event, target, ids)
        }
        Job::Inbox(_) => return None,
    };
    gone.contains(&target.id)
        .then(|| (event.watch_id.clone(), ids))
}

/// Removes subscribers and their notifications. What they had not been told yet
/// stays with the watch.
pub(crate) fn leave(d: &mut Data, gone: &[String], default: &NotificationPolicy) {
    let left: Vec<Subscriber> = gone
        .iter()
        .filter_map(|id| d.subscribers.get(id).cloned())
        .collect();
    let mut open: Vec<_> = d
        .jobs
        .values()
        .filter_map(|job| untold(job, gone))
        .collect();
    // Jobs are kept by id; tell them in the order they happened.
    let at = |id: &String| d.event_history.get(id).map_or(0, |e| e.created_at);
    open.sort_by_key(|(_, ids)| ids.first().map(at));
    for id in gone {
        d.subscribers.remove(id);
    }
    d.jobs.retain(|_, job| untold(job, gone).is_none());
    let watches: Vec<String> = d
        .watches
        .iter()
        .filter(|(id, w)| left.iter().any(|s| listens(&s.filter, id, w)))
        // The next observer can be here before the last one has left. One with
        // a digest knows what it was told; the full stream would hear it twice.
        .filter(|(id, w)| {
            let mut staying = d.subscribers.values().filter(|s| listens(&s.filter, id, w));
            staying.all(|s| {
                notifications::effective(s, default).profile == NotificationProfile::AgentActionable
            })
        })
        .map(|(id, _)| id.clone())
        .collect();
    for watch_id in watches {
        let ids: Vec<String> = open
            .iter()
            .filter(|(of, _)| *of == watch_id)
            .flat_map(|(_, ids)| ids.clone())
            .collect();
        for sub in &left {
            let key = state_key(&sub.id, &watch_id);
            let Some(mut state) = d.notification_state.get(&key).cloned() else {
                continue;
            };
            d.notification_state.remove(&key);
            let policy = notifications::effective(sub, default);
            for event in ids.iter().filter_map(|id| d.event_history.get(id)) {
                forget_told(&mut state, &event.event, &policy);
            }
            let kept = d
                .notification_state
                .entry(left_key(&watch_id))
                .or_insert_with(Default::default);
            kept.seen.extend(state.seen);
            kept.created_at = kept.created_at.max(state.created_at);
        }
        if let Some(w) = d.watches.get_mut(&watch_id) {
            for id in ids {
                hold(w, id);
            }
        }
    }
}

/// Watches that somebody listens to again and that have something for them.
pub(crate) fn heard_again(d: &Data) -> Vec<String> {
    d.watches
        .iter()
        .filter(|(id, w)| {
            (!w.held.is_empty() || d.notification_state.contains_key(&left_key(id)))
                && !w.unwanted()
                && observed(d, id, w)
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// Tells who listens again what was held, as one notification where the policy
/// has one.
pub(crate) fn tell(d: &mut Data, default: &NotificationPolicy, now: i64) {
    for watch_id in heard_again(d) {
        let left = d.notification_state.get(&left_key(&watch_id)).cloned();
        d.notification_state.remove(&left_key(&watch_id));
        let Some(w) = d.watches.get_mut(&watch_id) else {
            continue;
        };
        let held = std::mem::take(&mut w.held);
        let w = w.clone();
        let events: Vec<StoredEvent> = held
            .iter()
            .filter_map(|id| d.event_history.get(id).cloned())
            .collect();
        let listening: Vec<Subscriber> = d
            .subscribers
            .values()
            .filter(|s| listens(&s.filter, &watch_id, &w))
            .cloned()
            .collect();
        for sub in listening {
            if let Some(left) = &left {
                let key = state_key(&sub.id, &watch_id);
                let state = d
                    .notification_state
                    .entry(key)
                    .or_insert_with(Default::default);
                state.seen.extend(left.seen.iter().cloned());
                state.created_at = now;
            }
            let policy = notifications::effective(&sub, default);
            for stored in &events {
                notifications::route(d, &stored.event, &sub, &policy, now);
            }
        }
    }
}
