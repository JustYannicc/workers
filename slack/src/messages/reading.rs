//! One conversation, thread or person that is read: what to ask Slack for next
//! and what its answer means.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::look::{Look, News, text};

/// Between two looks at one conversation, when the pace leaves room.
pub const INTERVAL: Duration = Duration::from_secs(15);
/// The same while the bridge is on: Slack then sends what the app subscribes
/// to where the bot is a member, and the reading finds the rest.
pub const BESIDE_EVENTS: Duration = Duration::from_secs(300);
/// Between two searches. Slack's search allows 20 a minute.
const SEARCH_INTERVAL: Duration = Duration::from_secs(30);
/// After failed reads: 15 s, 30 s, 1 min … up to this.
const MAX_BACKOFF: Duration = Duration::from_secs(900);
/// Slack gives at most 15 to an app under its lower limit, whatever is asked.
const PAGE: u32 = 50;

const HISTORY: &str = "conversations.history";
const REPLIES: &str = "conversations.replies";
const SEARCH: &str = "search.messages";

/// What is read as one thing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    Channel {
        workspace: String,
        channel: String,
    },
    Thread {
        workspace: String,
        channel: String,
        thread_ts: String,
    },
    /// What one person writes, wherever the user token can read.
    Person {
        workspace: String,
        user: String,
    },
}

impl Place {
    pub fn workspace(&self) -> &str {
        match self {
            Self::Channel { workspace, .. }
            | Self::Thread { workspace, .. }
            | Self::Person { workspace, .. } => workspace,
        }
    }

    pub fn channel(&self) -> Option<&str> {
        match self {
            Self::Channel { channel, .. } | Self::Thread { channel, .. } => Some(channel),
            Self::Person { .. } => None,
        }
    }

    /// The question for what is new here.
    pub fn newest(&self) -> Job {
        match self {
            Self::Channel { .. } => Job::Newest,
            Self::Thread { .. } => Job::OwnThread,
            Self::Person { .. } => Job::Search,
        }
    }
}

/// How the reading of one place stands.
#[derive(Debug)]
pub struct Reading {
    pub look: Look,
    /// Reads that failed in a row.
    pub failures: u32,
    pub last_error: Option<String>,
    /// Whether anything was read yet.
    pub looked: bool,
    /// The thread is deleted.
    pub gone: bool,
    /// The bot is not in the conversation, the person is.
    pub use_user_token: bool,
    /// When to look for something new again.
    pub due: Instant,
    /// Nothing is read before this, after a failure.
    pub not_before: Instant,
    /// The last read. What it left over has waited since then.
    read_at: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Newest,
    Stretch((String, String)),
    Thread(String),
    OwnThread,
    Search,
}

impl Job {
    pub fn method(&self) -> &'static str {
        match self {
            Self::Newest | Self::Stretch(_) => HISTORY,
            Self::Thread(_) | Self::OwnThread => REPLIES,
            Self::Search => SEARCH,
        }
    }
}

impl Reading {
    pub fn new(look: Look, now: Instant) -> Self {
        Self {
            look,
            failures: 0,
            last_error: None,
            looked: false,
            gone: false,
            use_user_token: false,
            due: now,
            not_before: now,
            read_at: now,
        }
    }

    /// What to ask Slack next, each with when it became due.
    pub fn jobs(&self, place: &Place, now: Instant) -> Vec<(Instant, Job)> {
        if now < self.not_before {
            return Vec::new();
        }
        let mut jobs = Vec::new();
        if now >= self.due {
            jobs.push((self.due, place.newest()));
        }
        jobs.extend(
            self.look
                .gaps
                .last()
                .map(|gap| (self.read_at, Job::Stretch(gap.clone()))),
        );
        jobs.extend(
            self.look
                .owed
                .keys()
                .next()
                .map(|t| (self.read_at, Job::Thread(t.clone()))),
        );
        jobs
    }

    pub fn failed(&mut self, now: Instant, why: String) {
        self.failures += 1;
        let wait = INTERVAL * 2u32.saturating_pow(self.failures.min(10) - 1);
        self.not_before = now + wait.min(MAX_BACKOFF);
        self.last_error = Some(why);
    }

    pub fn take(
        &mut self,
        job: &Job,
        place: &Place,
        answer: &Value,
        now: Instant,
        next: Duration,
    ) -> Vec<News> {
        let none = Vec::new();
        let listed = match job {
            Job::Search => &answer["messages"]["matches"],
            _ => &answer["messages"],
        };
        let page = listed.as_array().unwrap_or(&none);
        let more = answer["has_more"] == true;
        self.looked = true;
        self.failures = 0;
        self.last_error = None;
        self.read_at = now;
        match (job, place) {
            (Job::Newest, _) => {
                self.due = now + next;
                self.look.newest(page, more)
            }
            (Job::Stretch(gap), _) => self.look.stretch(gap, page, more),
            (Job::Thread(thread), _) => self.look.thread(thread, page, more),
            (Job::OwnThread, Place::Thread { thread_ts, .. }) => {
                // What Slack leaves in front of the replies of a deleted message.
                self.gone = page.iter().any(|message| {
                    text(message, "subtype") == Some("tombstone")
                        && text(message, "ts") == Some(thread_ts.as_str())
                });
                let news = self.look.own_thread(thread_ts, page);
                // A full page of a long thread: go on where it ended.
                self.due = if more && !news.is_empty() {
                    now
                } else {
                    now + next
                };
                news
            }
            (Job::OwnThread, _) => Vec::new(),
            (Job::Search, _) => {
                self.due = now + SEARCH_INTERVAL;
                self.look.search(page)
            }
        }
    }

    pub fn params(&self, job: &Job, place: &Place) -> Value {
        let mut params = match place {
            Place::Channel { channel, .. } => json!({ "channel": channel, "limit": PAGE }),
            Place::Thread {
                channel, thread_ts, ..
            } => {
                json!({ "channel": channel, "limit": PAGE, "ts": thread_ts, "oldest": self.look.top })
            }
            Place::Person { user, .. } => {
                json!({ "query": format!("from:<@{user}>"), "sort": "timestamp", "count": PAGE })
            }
        };
        match job {
            Job::Stretch((after, before)) => {
                params["oldest"] = json!(after);
                params["latest"] = json!(before);
            }
            Job::Thread(thread) => {
                params["ts"] = json!(thread);
                params["oldest"] = json!(self.look.replies_after(thread));
            }
            Job::Newest | Job::OwnThread | Job::Search => {}
        }
        params
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_whose_first_message_is_deleted_is_gone() {
        let now = Instant::now();
        let thread = Place::Thread {
            workspace: "default".into(),
            channel: "C1".into(),
            thread_ts: "1700000000.000100".into(),
        };
        let mut reading = Reading::new(Look::from("1700000001.000000"), now);
        let mut read = |first: Value| {
            let answer = json!({ "ok": true, "messages": [first] });
            reading.take(&Job::OwnThread, &thread, &answer, now, INTERVAL);
            reading.gone
        };
        assert!(!read(json!({ "ts": "1700000000.000100", "user": "U1" })));
        assert!(read(json!({ "ts": "1700000000.000100", "subtype": "tombstone" })));
    }

    #[test]
    fn a_conversation_that_fails_is_asked_less_and_less() {
        let now = Instant::now();
        let mut reading = Reading::new(Look::from("10.0"), now);
        let mut waits = Vec::new();
        for _ in 0..8 {
            reading.failed(now, "HTTP 500".into());
            waits.push((reading.not_before - now).as_secs());
        }
        assert_eq!(waits, [15, 30, 60, 120, 240, 480, 900, 900]);
        assert!(reading.jobs(&Place::Channel { workspace: "default".into(), channel: "C1".into() }, now).is_empty());
    }
}
