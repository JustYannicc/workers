//! Reads the conversations somebody asks about, for an engine Slack's events
//! cannot reach. Nothing is read that no observer names and no chat follows.
//!
//! Each [`step`] makes at most one request per method and workspace, when its
//! [`Pace`] allows one, for whichever conversation has waited longest.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use serde_json::Value;

use super::ask::{Refusal, ask};
use super::look::{Look, text};
use super::reading::{BESIDE_EVENTS, INTERVAL, Job, Place, Reading};
use super::pace::Pace;
use super::parse::Context;
use super::{MessageArrived, ON_MESSAGE_FN, arrived};
use crate::clients::slack::{Route, credentials};
use crate::config::WorkerConfig;
use crate::deps::Deps;
use crate::httpio::now_unix;
use crate::watches;

const TICK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Poll {
    pub readings: HashMap<Place, Reading>,
    paces: HashMap<(String, &'static str), Pace>,
}

/// Now, as Slack writes it.
pub fn slack_now() -> String {
    format!("{}.000000", now_unix())
}

/// The places the observers of `slack::on-message` name in their filters.
fn observed(deps: &Deps, cfg: &WorkerConfig) -> BTreeMap<Place, Look> {
    deps.iii
        .observers(ON_MESSAGE_FN)
        .iter()
        .flat_map(|observer| places(observer.filters(), cfg))
        .map(|place| (place, Look::from(&slack_now())))
        .collect()
}

/// iii keeps a filter as `{"$and": [{"input.channel": {"$eq": "C1"}}, …]}`.
/// Only what is required at the top names a place.
fn places(filters: &Value, cfg: &WorkerConfig) -> Vec<Place> {
    let named = |path: &str| -> Vec<String> {
        let clauses = filters["$and"].as_array().into_iter().flatten();
        clauses
            .filter_map(|clause| clause.get(path))
            .flat_map(|rule| {
                let listed = rule["$in"].as_array().cloned().unwrap_or_default();
                listed.into_iter().chain([rule["$eq"].clone()])
            })
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect()
    };
    let mut workspaces = named("input.workspace");
    if workspaces.is_empty() {
        workspaces.push(cfg.default_ws().name.to_string());
    }
    workspaces.retain(|name| cfg.workspace(Some(name)).is_ok_and(|ws| ws.name == name));
    let threads = named("input.thread_ts");
    let channels = named("input.channel");
    let mut places = Vec::new();
    for workspace in &workspaces {
        if channels.is_empty() && cfg.workspace(Some(workspace)).is_ok_and(|ws| ws.has_user()) {
            places.extend(named("input.user").into_iter().map(|user| Place::Person {
                workspace: workspace.clone(),
                user,
            }));
        }
        for channel in &channels {
            if threads.is_empty() {
                places.push(Place::Channel {
                    workspace: workspace.clone(),
                    channel: channel.clone(),
                });
                continue;
            }
            places.extend(threads.iter().map(|thread_ts| Place::Thread {
                workspace: workspace.clone(),
                channel: channel.clone(),
                thread_ts: thread_ts.clone(),
            }));
        }
    }
    places
}

pub async fn run(deps: Arc<Deps>) {
    loop {
        step(&deps, Instant::now(), now_unix() * 1000).await;
        tokio::time::sleep(TICK).await;
    }
}

/// Asks Slack what is due, announces what is new and tells the watches. `now`
/// paces the requests, `now_ms` is the time of day.
pub async fn step(deps: &Deps, now: Instant, now_ms: i64) {
    // A watch knows how far it had read, so its look goes before a new one.
    let mut wanted = observed(deps, &*deps.cfg().await);
    wanted.extend(watches::wanted(deps).await);
    for message in step_for(deps, wanted, now).await {
        arrived(deps, &message).await;
        watches::offer(deps, &message, now_ms).await;
    }
    watches::settle(deps, now_ms).await;
}

/// Reads what is due of `wanted` and may be asked now; a place that is new is
/// read from its [`Look`] on. Returns what is new, the oldest first.
pub async fn step_for(deps: &Deps, wanted: BTreeMap<Place, Look>, now: Instant) -> Vec<MessageArrived> {
    let cfg = deps.cfg().await;
    let mut poll = deps.messages.poll.lock().await;
    poll.readings.retain(|place, _| wanted.contains_key(place));
    for (place, look) in wanted {
        poll.readings
            .entry(place)
            .or_insert_with(|| Reading::new(look, now));
    }
    let mut found = Vec::new();
    for (place, job) in poll.next_jobs(now) {
        match poll.read(deps, &cfg, &place, &job, now).await {
            Ok(new) => found.extend(new),
            Err(e) => {
                tracing::warn!(error = %e, ?place, "a Slack conversation was not read");
                if let Some(reading) = poll.readings.get_mut(&place) {
                    reading.failed(now, e.to_string());
                }
            }
        }
    }
    found.sort_by(|a, b| a.ts.cmp(&b.ts));
    found
}

impl Poll {
    /// For each method and workspace that may be asked now, what has waited
    /// longest.
    fn next_jobs(&self, now: Instant) -> Vec<(Place, Job)> {
        let mut first: HashMap<(&str, &str), (Instant, &Place, Job)> = HashMap::new();
        for (place, reading) in &self.readings {
            for (due, job) in reading.jobs(place, now) {
                let key = (place.workspace(), job.method());
                let pace = self.paces.get(&(key.0.to_string(), job.method()));
                if pace.is_some_and(|pace| !pace.ready(now)) {
                    continue;
                }
                match first.get(&key) {
                    Some((earlier, other, _)) if (*earlier, *other) <= (due, place) => {}
                    _ => {
                        first.insert(key, (due, place, job));
                    }
                }
            }
        }
        first
            .into_values()
            .map(|(_, place, job)| (place.clone(), job))
            .collect()
    }

    async fn read(
        &mut self,
        deps: &Deps,
        cfg: &WorkerConfig,
        place: &Place,
        job: &Job,
        now: Instant,
    ) -> Result<Vec<MessageArrived>, Error> {
        let workspace = place.workspace();
        let own = deps.messages.own.of(deps, cfg, workspace).await?;
        let Some(reading) = self.readings.get_mut(place) else {
            return Ok(Vec::new());
        };
        let ws = cfg.workspace(Some(workspace)).map_err(Error::Handler)?;
        let search = *job == Job::Search;
        let use_user_token = search || reading.use_user_token || !ws.has_bot();
        let route = Route {
            workspace: Some(workspace.to_string()),
            use_user_token,
        };
        let creds = credentials(deps, job.method(), &route).await?;
        let pace = self
            .paces
            .entry((workspace.to_string(), job.method()))
            .or_default();
        pace.asked(now);
        let answer = match ask(deps, &creds, job.method(), &reading.params(job, place)).await {
            Ok(answer) => answer,
            Err(Refusal::Slower(wait)) => {
                pace.refused(now, wait);
                return Ok(Vec::new());
            }
            Err(refusal) if refusal.is_about_access() && !use_user_token && ws.has_user() => {
                reading.use_user_token = true;
                return Ok(Vec::new());
            }
            Err(Refusal::Failed(code)) => {
                if code == "thread_not_found" {
                    if let Job::Thread(thread) = job {
                        reading.look.owed.remove(thread);
                        return Ok(Vec::new());
                    }
                    reading.gone = true;
                }
                return Err(Error::Handler(format!("{}: {code}", job.method())));
            }
        };
        // The events come to the bot, so not where only the person is.
        let events = ws.is_default && cfg.bridge_enabled() && !use_user_token;
        let next = if events { BESIDE_EVENTS } else { INTERVAL };
        let mut news = reading.take(job, place, &answer, now, next);
        news.sort_by(|a, b| text(&a.raw, "ts").cmp(&text(&b.raw, "ts")));
        let context = Context {
            cfg,
            own: &own,
            workspace,
            use_user_token,
            searched: search,
        };
        Ok(news
            .iter()
            .filter_map(|news| {
                let channel = place.channel().or(text(&news.raw["channel"], "id"))?;
                context.message(channel, news)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn channel(name: &str) -> Place {
        Place::Channel {
            workspace: "default".into(),
            channel: name.into(),
        }
    }

    fn cfg() -> WorkerConfig {
        WorkerConfig {
            bot_token: "xoxb-1".into(),
            ..WorkerConfig::default()
        }
    }

    #[test]
    fn a_filter_names_the_conversations_to_read() {
        let one = json!({ "$and": [{ "input.channel": { "$eq": "C1" } }, { "input.user": { "$eq": "U1" } }] });
        assert_eq!(places(&one, &cfg()), [channel("C1")]);
        let two = json!({ "$and": [{ "input.channel": { "$in": ["C1", "C2"] } }] });
        assert_eq!(places(&two, &cfg()), [channel("C1"), channel("C2")]);
        let thread = json!({ "$and": [{ "input.channel": { "$eq": "C1" } }, { "input.thread_ts": { "$eq": "10.1" } }] });
        assert_eq!(
            places(&thread, &cfg()),
            [Place::Thread {
                workspace: "default".into(),
                channel: "C1".into(),
                thread_ts: "10.1".into()
            }]
        );
        let person = json!({ "$and": [{ "input.user": { "$eq": "U1" } }] });
        let searching = WorkerConfig { user_token: Some("xoxp-1".into()), ..cfg() };
        assert_eq!(
            places(&person, &searching),
            [Place::Person { workspace: "default".into(), user: "U1".into() }]
        );
        for nothing in [
            json!({}),
            json!({ "$and": [{ "input.user": { "$eq": "U1" } }] }),
            json!({ "$and": [{ "input.channel": { "$ne": "C1" } }] }),
            json!({ "$and": [{ "$not": { "$and": [{ "input.channel": { "$eq": "C1" } }] } }] }),
            json!({ "$and": [{ "input.channel": { "$eq": "C1" } }, { "input.workspace": { "$eq": "nope" } }] }),
        ] {
            assert!(places(&nothing, &cfg()).is_empty(), "{nothing}");
        }
    }

    #[test]
    fn the_conversation_that_waited_longest_is_asked_first_and_one_at_a_time() {
        let now = Instant::now();
        let mut poll = Poll::default();
        for (name, waited) in [("C1", 1), ("C2", 9), ("C3", 5)] {
            let mut reading = Reading::new(Look::from("10.0"), now);
            reading.due = now - Duration::from_secs(waited);
            reading.not_before = reading.due;
            poll.readings.insert(channel(name), reading);
        }
        assert_eq!(poll.next_jobs(now), [(channel("C2"), Job::Newest)]);
        poll.paces
            .entry(("default".into(), Job::Newest.method()))
            .or_default()
            .asked(now);
        assert!(poll.next_jobs(now).is_empty());
    }

}
