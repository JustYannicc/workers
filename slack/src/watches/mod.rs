//! `slack::message::*`: a chat follows one channel, thread or person until it
//! ends (docs/sops/events-and-watches.md).
//!
//! What is new comes from [`crate::messages`]; [`rules`] decide what is told
//! and when a watch ends. Watches are kept in `state`, a scope of their own,
//! with what they have told and how far they have read.

mod functions;
pub mod rules;
pub mod thing;
pub mod types;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use iii_sdk::errors::Error;
use iii_sdk::{Call, CallRequest, IIIClient};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::clients::state;
use crate::deps::Deps;
use crate::messages::MessageArrived;
use crate::messages::look::Look;
use crate::messages::reading::Place;
pub use functions::*;
use rules::{Read, Watch};

pub const ON_EVENT_FN: &str = "slack::message::on-event";

const SCOPE: &str = "slack-watches";
/// How long an ended watch can still be asked about.
const KEEP_ENDED_MS: i64 = 7 * 24 * 3_600_000;

#[derive(Default)]
pub struct Watches {
    inner: Mutex<Inner>,
    live: AtomicUsize,
}

impl Watches {
    /// Whether any watch may want a message, without waiting for one that is
    /// being told.
    pub fn any(&self) -> bool {
        self.live.load(Ordering::Relaxed) > 0
    }
}

#[derive(Default)]
struct Inner {
    /// `state` was read after the start.
    loaded: bool,
    watches: BTreeMap<String, Watch>,
}

/// Whether anybody observes this watch.
fn observed(iii: &IIIClient, watch: &Watch) -> bool {
    let event = json!(watch.event());
    let call = Call {
        function_id: ON_EVENT_FN.into(),
        input: event.clone(),
        output: Some(event),
        ..Call::default()
    };
    iii.observers(ON_EVENT_FN)
        .iter()
        .any(|observer| observer.matches(&call))
}

impl Inner {
    /// Reads the watches back once `state` answers.
    async fn load(&mut self, deps: &Deps) -> Result<(), Error> {
        if self.loaded {
            return Ok(());
        }
        let request = CallRequest {
            function_id: "state::list".into(),
            payload: json!({ "scope": SCOPE }),
            action: None,
            timeout_ms: Some(deps.cfg().await.timeout_ms),
        };
        let stored = deps.iii.call(request).await?;
        for value in stored.as_array().into_iter().flatten() {
            match serde_json::from_value::<Watch>(value.clone()) {
                Ok(watch) => {
                    self.watches.insert(watch.watch_id.clone(), watch);
                }
                Err(e) => tracing::warn!(error = %e, "a stored Slack watch was not understood"),
            }
        }
        self.loaded = true;
        // An observer may have the same place read already, from later on.
        let cfg = deps.cfg().await;
        let mut poll = deps.messages.poll.lock().await;
        for place in self.watches.values().filter_map(|watch| watch.place(&cfg)) {
            poll.readings.remove(&place);
        }
        Ok(())
    }
}

async fn save(deps: &Deps, watch: &mut Watch) -> Result<(), Error> {
    let timeout = deps.cfg().await.timeout_ms;
    state::set(&deps.iii, SCOPE, &watch.watch_id, json!(watch), timeout).await?;
    watch.dirty = false;
    Ok(())
}

/// What the live watches need read, and from where on.
pub async fn wanted(deps: &Deps) -> BTreeMap<Place, Look> {
    let mut inner = deps.watches.inner.lock().await;
    if let Err(e) = inner.load(deps).await {
        tracing::debug!(error = %e, "the Slack watches are not read back yet");
    }
    let live = inner.watches.values().filter(|watch| watch.live()).count();
    deps.watches.live.store(live, Ordering::Relaxed);
    let cfg = deps.cfg().await;
    let mut wanted: BTreeMap<Place, Look> = BTreeMap::new();
    for watch in inner.watches.values().filter(|watch| watch.live()) {
        let Some(place) = watch.place(&cfg) else {
            continue;
        };
        let read = wanted.entry(place).or_insert_with(|| watch.look.clone());
        if watch.look.top < read.top {
            *read = watch.look.clone();
        }
    }
    wanted
}

/// A message either source found.
pub async fn offer(deps: &Deps, message: &MessageArrived, now: i64) {
    let mut inner = deps.watches.inner.lock().await;
    for watch in inner.watches.values_mut() {
        watch.offer(message, now);
    }
}

/// After each look at Slack: ends what ended, tells what is due, and saves.
pub async fn settle(deps: &Deps, now: i64) {
    let mut inner = deps.watches.inner.lock().await;
    if inner.watches.is_empty() {
        return;
    }
    let cfg = deps.cfg().await;
    let mut forgotten = Vec::new();
    for (id, watch) in &mut inner.watches {
        if watch.live() {
            let read = match watch.place(&cfg) {
                Some(place) => {
                    let poll = deps.messages.poll.lock().await;
                    poll.readings.get(&place).map(|reading| Read {
                        looked: reading.looked,
                        gone: reading.gone,
                        failures: reading.failures,
                        last_error: reading.last_error.clone(),
                        look: reading.look.clone(),
                    })
                }
                // Slack's events tell of it; there is nothing to read.
                None => Some(Read {
                    looked: true,
                    look: watch.look.clone(),
                    ..Read::default()
                }),
            };
            if let Some(read) = read {
                watch.read(read, now);
            }
        }
        if watch.live() || watch.final_due {
            let observed = observed(&deps.iii, watch);
            watch.pass(observed, now);
            if observed
                && let Some(event) = watch.due(now)
                && tell(deps, json!(event)).await
            {
                watch.told(now);
            }
        }
        if watch.ended_at.is_some_and(|at| now - at > KEEP_ENDED_MS) {
            forgotten.push(id.clone());
        } else if watch.dirty
            && let Err(e) = save(deps, watch).await
        {
            // Tried again at the next look; until then it is only in memory.
            tracing::warn!(error = %e, watch_id = %id, "a Slack watch was not saved");
        }
    }
    for id in forgotten {
        if state::delete(&deps.iii, SCOPE, &id, cfg.timeout_ms)
            .await
            .is_ok()
        {
            inner.watches.remove(&id);
        }
    }
}

/// Calls the event. A failed call leaves the news held.
async fn tell(deps: &Deps, event: Value) -> bool {
    let request = CallRequest {
        function_id: ON_EVENT_FN.into(),
        payload: event,
        action: None,
        timeout_ms: Some(10_000),
    };
    match deps.iii.call(request).await {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!(error = %e, "slack::message::on-event was not called");
            false
        }
    }
}
