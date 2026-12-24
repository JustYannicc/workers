//! When a watch tells and when it ends. No clock and no engine: the caller
//! says what time it is and whether anybody observes.

use std::collections::VecDeque;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::types::*;
use crate::config::WorkerConfig;
use crate::messages::look::Look;
use crate::messages::reading::Place;
use crate::messages::{Kind, MessageArrived};

/// After the last message of a burst, and after its first at the latest.
const QUIET_MS: i64 = 5_000;
const LONGEST_BURST_MS: i64 = 30_000;
/// Longer than a turn: an observer that delivers once is gone until the agent
/// observes again at its end.
const GRACE_MS: i64 = 3_600_000;
const FAILED_READS: u32 = 8;
const ROUNDS_WITHOUT_PROGRESS: u32 = 10;
const LISTED: usize = 50;
const REMEMBERED: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub watch_id: String,
    pub thing: Thing,
    pub status: Status,
    pub stopped_because: Option<StoppedBecause>,
    pub expires_at: DateTime<Utc>,
    /// Nothing written before this is told (a Slack `ts`).
    pub since: String,
    /// How far the thing has been read, for after a restart.
    pub look: Look,
    pub snapshot: Snapshot,
    pub last_error: Option<String>,
    /// News nobody was told yet.
    pub held: Vec<MessageArrived>,
    pub omitted: u32,
    held_from: i64,
    held_to: i64,
    /// The last event is still to be told.
    pub final_due: bool,
    pub ended_at: Option<i64>,
    /// What was held or told lately, so neither source nor a restart repeats it.
    seen: VecDeque<String>,
    /// This worker's own account wrote since the last event.
    answered: bool,
    rounds: u32,
    /// Not kept: after a restart the observers come back a moment later.
    #[serde(skip)]
    pub unobserved_since: Option<i64>,
    /// Not yet in `state` as it is here.
    #[serde(skip)]
    pub dirty: bool,
}

/// What reading the thing has come to.
#[derive(Debug, Clone, Default)]
pub struct Read {
    pub looked: bool,
    pub gone: bool,
    pub failures: u32,
    pub last_error: Option<String>,
    pub look: Look,
}

impl Watch {
    pub fn new(
        watch_id: String,
        thing: Thing,
        expires_at: DateTime<Utc>,
        now: &str,
        channel_name: Option<String>,
    ) -> Self {
        Self {
            watch_id,
            thing,
            status: Status::Preparing,
            stopped_because: None,
            expires_at,
            since: now.to_string(),
            look: Look::from(now),
            snapshot: Snapshot {
                channel_name,
                last_message: None,
            },
            last_error: None,
            held: Vec::new(),
            omitted: 0,
            held_from: 0,
            held_to: 0,
            final_due: false,
            ended_at: None,
            seen: VecDeque::new(),
            answered: false,
            rounds: 0,
            unobserved_since: None,
            dirty: true,
        }
    }

    pub fn live(&self) -> bool {
        matches!(self.status, Status::Preparing | Status::Active)
    }

    /// What to read for this watch. None when only Slack's events can tell: a
    /// person, without a user token to search with.
    pub fn place(&self, cfg: &WorkerConfig) -> Option<Place> {
        let Thing {
            workspace,
            channel,
            thread_ts,
            user,
        } = self.thing.clone();
        match (channel, thread_ts, user) {
            (Some(channel), Some(thread_ts), _) => Some(Place::Thread {
                workspace,
                channel,
                thread_ts,
            }),
            (Some(channel), None, _) => Some(Place::Channel { workspace, channel }),
            (None, _, Some(user)) => {
                let searchable = cfg
                    .workspace(Some(&workspace))
                    .is_ok_and(|ws| ws.has_user());
                searchable.then_some(Place::Person { workspace, user })
            }
            (None, _, None) => None,
        }
    }

    fn is_in(&self, message: &MessageArrived) -> bool {
        let thing = &self.thing;
        let wants = |want: &Option<String>, is: Option<&str>| {
            want.as_deref().is_none_or(|want| is == Some(want))
        };
        thing.workspace == message.workspace
            && wants(&thing.channel, Some(&message.channel))
            && wants(&thing.thread_ts, message.thread_ts.as_deref())
            && message.ts > self.since
    }

    /// A message either source found.
    pub fn offer(&mut self, message: &MessageArrived, now: i64) {
        if !self.live() || !self.is_in(message) {
            return;
        }
        let archived = matches!(
            message.subtype.as_deref(),
            Some("channel_archive" | "group_archive")
        );
        if archived && self.thing.channel.is_some() {
            self.end(StoppedBecause::Done, now);
            return;
        }
        // Not a line of Slack's, and not a corrected typo.
        if !matches!(message.kind, Kind::Message | Kind::Reply) || self.has_seen(message) {
            return;
        }
        self.dirty = true;
        self.answered |= message.own;
        let by_them = self
            .thing
            .user
            .as_ref()
            .is_none_or(|user| message.user.as_ref() == Some(user));
        if !by_them {
            return;
        }
        let last = self.snapshot.last_message.as_ref();
        if last.is_none_or(|last| last.ts < message.ts) {
            self.snapshot.last_message = Some(message.clone());
        }
        // The bridge answers it in a chat of its own: two answers otherwise.
        if message.own || message.bridge_answers {
            return;
        }
        if self.held.is_empty() {
            self.held_from = now;
        }
        self.held_to = now;
        let at = self.held.partition_point(|held| held.ts < message.ts);
        self.held.insert(at, message.clone());
        if self.held.len() > LISTED {
            self.held.remove(0);
            self.omitted += 1;
        }
    }

    fn has_seen(&mut self, message: &MessageArrived) -> bool {
        if self.seen.contains(&message.event_id) {
            return true;
        }
        self.seen.push_back(message.event_id.clone());
        if self.seen.len() > REMEMBERED {
            self.seen.pop_front();
        }
        false
    }

    /// Takes over how the reading stands.
    pub fn read(&mut self, read: Read, now: i64) {
        if !self.live() {
            return;
        }
        if read.looked && self.status == Status::Preparing {
            self.status = Status::Active;
            self.dirty = true;
        }
        if read.looked && self.look != read.look {
            self.look = read.look;
            self.dirty = true;
        }
        if self.last_error != read.last_error {
            self.last_error = read.last_error;
            self.dirty = true;
        }
        if read.gone {
            self.end(StoppedBecause::Done, now);
        } else if read.failures >= FAILED_READS {
            self.end(StoppedBecause::Unreadable, now);
        }
    }

    pub fn end(&mut self, why: StoppedBecause, now: i64) {
        self.status = match why {
            StoppedBecause::Done => Status::Completed,
            StoppedBecause::Expired => Status::Expired,
            _ => Status::Stopped,
        };
        self.stopped_because = Some(why);
        self.ended_at = Some(now);
        // Nobody is there for it, or they asked for the end.
        self.final_due = !matches!(why, StoppedBecause::NoObserver | StoppedBecause::Unwatched);
        if !self.final_due {
            self.held.clear();
            self.omitted = 0;
        }
        self.dirty = true;
    }

    /// Ends what time ends. With nobody observing, news and the last event
    /// wait an hour for somebody.
    pub fn pass(&mut self, observed: bool, now: i64) {
        if self.live() && now >= self.expires_at.timestamp_millis() {
            self.end(StoppedBecause::Expired, now);
        }
        if observed {
            self.unobserved_since = None;
            return;
        }
        let since = *self.unobserved_since.get_or_insert(now);
        if now - since < GRACE_MS {
            return;
        }
        if self.live() {
            self.end(StoppedBecause::NoObserver, now);
        } else if self.final_due {
            self.final_due = false;
            self.dirty = true;
        }
    }

    /// The event to call now, when there is one and somebody observes.
    pub fn due(&self, now: i64) -> Option<WatchEvent> {
        let quiet = now - self.held_to >= QUIET_MS || now - self.held_from >= LONGEST_BURST_MS;
        let news = self.live() && !self.held.is_empty() && quiet;
        (news || self.final_due).then(|| self.event())
    }

    /// The event as it is now; also what an observer is matched against.
    pub fn event(&self) -> WatchEvent {
        let mut hash = Sha256::new();
        hash.update(&self.watch_id);
        hash.update(&self.since);
        for message in &self.held {
            hash.update(&message.event_id);
        }
        if let Some(ended) = self.ended_at {
            hash.update(ended.to_string());
        }
        WatchEvent {
            event_id: format!("slack-watch:{:x}", hash.finalize()),
            watch_id: self.watch_id.clone(),
            kind: match self.final_due {
                true => EventKind::Ended,
                false => EventKind::Messages,
            },
            thing: self.thing.clone(),
            messages: self.held.clone(),
            omitted: self.omitted,
            final_event: self.final_due,
            stopped_because: self.stopped_because,
        }
    }

    /// The event was called.
    pub fn told(&mut self, now: i64) {
        // Two apps that answer each other: ours wrote, only an app answered.
        let only_apps = self.held.iter().all(|message| message.bot_id.is_some());
        self.rounds = match only_apps && self.answered {
            true => self.rounds + 1,
            false => 0,
        };
        self.answered = false;
        self.held.clear();
        self.omitted = 0;
        self.final_due = false;
        self.dirty = true;
        if self.live() && self.rounds >= ROUNDS_WITHOUT_PROGRESS {
            self.end(StoppedBecause::NoProgress, now);
        }
    }

    pub fn response(&self, observed: bool) -> WatchResponse {
        WatchResponse {
            watch_id: self.watch_id.clone(),
            thing: self.thing.clone(),
            status: self.status,
            stopped_because: self.stopped_because,
            expires_at: self.expires_at,
            snapshot: self.snapshot.clone(),
            health: Health {
                last_error: self.last_error.clone(),
                held_messages: self.held.len() as u32 + self.omitted,
                observed,
            },
        }
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
