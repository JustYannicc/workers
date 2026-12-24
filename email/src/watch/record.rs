//! One watch: what it looks for, how far it has read, what it still has to
//! tell, and every rule about when it tells and when it ends. Nothing here
//! talks to a server; [`super::watches`] does.

use chrono::{DateTime, Duration, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::event::{Kind, MailWatchEvent, READ_FN, StoppedBecause, WatchedMail};
use super::mail::{Headers, Origin};

/// How long mail waits for the rest of a burst before it is told.
const BURST: Duration = Duration::seconds(5);
/// Failed looks in a row that end a watch.
const MAX_FAILURES: u32 = 8;
/// Events in a row of nothing but automatic mail that end a watch.
const MAX_FRUITLESS: u32 = 10;
/// Most messages one event names.
const MAX_MESSAGES: usize = 100;

/// What a watch looks for in its folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Target {
    /// Every message.
    Mailbox,
    /// Mail from this address, in lower case.
    Sender(String),
    /// Mail whose subject contains this text, in lower case.
    Subject(String),
    /// The reply to the message with this Message-ID, without `<` and `>`.
    Reply(String),
}

impl Target {
    /// What a message is to this watch; `None` when it is not looked for.
    pub fn matches(&self, mail: &Headers) -> Option<Kind> {
        let wanted = match self {
            Self::Mailbox => true,
            Self::Sender(address) => mail.from == *address,
            Self::Subject(part) => mail.subject.contains(part.as_str()),
            Self::Reply(id) => mail.refers_to.contains(id),
        };
        wanted.then_some(match (mail.origin, self) {
            (Origin::Sender, Self::Reply(_)) => Kind::Reply,
            (Origin::Sender, _) => Kind::Mail,
            (Origin::Bounce, _) => Kind::Bounce,
            (Origin::AutomaticReply, _) => Kind::AutomaticReply,
        })
    }
}

/// How far a watch has read its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    /// UIDs mean nothing once it changes.
    pub uid_validity: Option<u32>,
    pub uid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The folder has not been read yet.
    Preparing,
    Active,
    /// The mail it waited for has arrived.
    Completed,
    Expired,
    /// It ended before that, see `stopped_because`.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watch {
    pub watch_id: String,
    pub account: String,
    pub folder: String,
    /// It may hold an address or a subject. The SDK keeps a field of this name
    /// out of the traces of the calls to `state`.
    #[serde(rename = "target_secret")]
    pub target: Target,
    pub expires_at: DateTime<Utc>,
    pub status: Status,
    pub stopped_because: Option<StoppedBecause>,
    pub ended_at: Option<DateTime<Utc>>,
    /// `None` until the first look.
    pub read: Option<Position>,
    pub looked_at: Option<DateTime<Utc>>,
    /// Mail that is not told yet, oldest first, and since when.
    pub news: Vec<WatchedMail>,
    pub news_since: Option<DateTime<Utc>>,
    pub omitted: u32,
    /// The event being told, kept until its call is made, so a restart in
    /// between tells the same one again.
    pub telling: Option<MailWatchEvent>,
    /// Whether the last event is still to be told.
    pub last_event_due: bool,
    /// How many messages were told.
    pub told: u32,
    pub fruitless: u32,
    pub failures: u32,
    /// The code of the last look's error.
    pub last_error: Option<String>,
    pub unobserved_since: Option<DateTime<Utc>>,
}

/// What a look at the folder found for one watch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub read: Position,
    pub news: Vec<WatchedMail>,
}

impl Watch {
    pub fn new(
        watch_id: String,
        account: String,
        folder: String,
        target: Target,
        expires_at: DateTime<Utc>,
    ) -> Self {
        Self {
            watch_id,
            account,
            folder,
            target,
            expires_at,
            status: Status::Preparing,
            stopped_because: None,
            ended_at: None,
            read: None,
            looked_at: None,
            news: Vec::new(),
            news_since: None,
            omitted: 0,
            telling: None,
            last_event_due: false,
            told: 0,
            fruitless: 0,
            failures: 0,
            last_error: None,
            unobserved_since: None,
        }
    }

    /// Whether it still looks at its folder.
    pub fn looks(&self) -> bool {
        matches!(self.status, Status::Preparing | Status::Active)
    }

    /// Whether it still looks or has something to tell.
    pub fn open(&self) -> bool {
        self.looks() || self.last_event_due || self.telling.is_some()
    }

    fn end(&mut self, because: StoppedBecause, now: DateTime<Utc>) {
        self.status = match because {
            StoppedBecause::Done => Status::Completed,
            StoppedBecause::Expired => Status::Expired,
            _ => Status::Stopped,
        };
        self.stopped_because = Some(because);
        self.ended_at = Some(now);
        self.last_event_due = true;
    }

    /// Ends it without an event: nobody is there to get one, or somebody
    /// asked for the end.
    fn end_quietly(&mut self, because: StoppedBecause, now: DateTime<Utc>) {
        if self.looks() {
            self.end(because, now);
        }
        self.last_event_due = false;
    }

    pub fn unwatch(&mut self, now: DateTime<Utc>) {
        self.end_quietly(StoppedBecause::Unwatched, now);
        self.forget_news();
        self.telling = None;
    }

    fn forget_news(&mut self) {
        self.news.clear();
        self.news_since = None;
        self.omitted = 0;
    }

    /// Goes on with a watch that stopped before it was done. It reads on from
    /// where it was, and still tells what it held; one somebody ended starts
    /// anew.
    pub fn resume(&mut self, expires_at: DateTime<Utc>) {
        if self.stopped_because == Some(StoppedBecause::Unwatched) {
            self.read = None;
        }
        self.status = match self.read {
            Some(_) => Status::Active,
            None => Status::Preparing,
        };
        self.expires_at = expires_at;
        self.stopped_because = None;
        self.ended_at = None;
        self.last_event_due = false;
        self.fruitless = 0;
        self.failures = 0;
        self.last_error = None;
        self.unobserved_since = None;
    }

    pub fn found(&mut self, found: Found, now: DateTime<Utc>) {
        if !self.looks() {
            return;
        }
        let renumbered = |read: Position| read.uid_validity != found.read.uid_validity;
        if self.read.is_some_and(renumbered) {
            // The UIDs of what waits name nothing any more.
            self.forget_news();
        }
        self.status = Status::Active;
        self.read = Some(found.read);
        self.looked_at = Some(now);
        self.failures = 0;
        self.last_error = None;
        if found.news.is_empty() {
            return;
        }
        let answered = found.news.iter().any(|mail| mail.kind == Kind::Reply);
        self.news_since.get_or_insert(now);
        self.news.extend(found.news);
        let over = self.news.len().saturating_sub(MAX_MESSAGES);
        self.news.drain(..over);
        self.omitted += over as u32;
        if answered {
            self.end(StoppedBecause::Done, now);
        }
    }

    /// A look failed. One failure is not an end: the position stays, and the
    /// next look reads on from it.
    pub fn failed(&mut self, code: &str, now: DateTime<Utc>) {
        if !self.looks() {
            return;
        }
        self.failures += 1;
        self.last_error = Some(code.to_string());
        if self.failures >= MAX_FAILURES {
            self.end(StoppedBecause::Unreadable, now);
        }
    }

    /// What time alone changes. `observed` is whether anything observes this
    /// watch, `grace` how long it may be without.
    pub fn pass_time(&mut self, now: DateTime<Utc>, observed: bool, grace: Duration) {
        if self.looks() && now >= self.expires_at {
            self.end(StoppedBecause::Expired, now);
        }
        if observed {
            self.unobserved_since = None;
        } else if now - *self.unobserved_since.get_or_insert(now) >= grace {
            self.end_quietly(StoppedBecause::NoObserver, now);
            self.telling = None;
        }
    }

    /// The event to tell now, if there is one. It stays the one to tell until
    /// [`Self::told`]. `observed` says whether something observes an event.
    pub fn next_event(
        &mut self,
        now: DateTime<Utc>,
        observed: impl Fn(&MailWatchEvent) -> bool,
    ) -> Option<MailWatchEvent> {
        if let Some(event) = &self.telling {
            return observed(event).then(|| event.clone());
        }
        let burst = self.news_since.is_some_and(|since| now - since < BURST);
        if !self.open() || burst || (self.news.is_empty() && !self.last_event_due) {
            return None;
        }
        let fruitless = match self.news.iter().all(|mail| mail.kind.automatic()) {
            true if !self.news.is_empty() => self.fruitless + 1,
            _ => 0,
        };
        let no_progress = self.looks() && fruitless >= MAX_FRUITLESS;
        let event = self.event(no_progress.then_some(StoppedBecause::NoProgress));
        if !observed(&event) {
            // Held: the next mail joins it.
            return None;
        }
        self.fruitless = fruitless;
        if no_progress {
            self.end(StoppedBecause::NoProgress, now);
        }
        self.last_event_due = false;
        self.told = self
            .told
            .saturating_add(self.news.len() as u32 + self.omitted);
        self.forget_news();
        self.telling = Some(event.clone());
        Some(event)
    }

    /// The call of `event` was made.
    pub fn told(&mut self, event: &MailWatchEvent) {
        if self.telling.as_ref() == Some(event) {
            self.telling = None;
        }
    }

    /// The event of what is not told yet.
    fn event(&self, ending: Option<StoppedBecause>) -> MailWatchEvent {
        let stopped_because = ending.or(self.stopped_because);
        let (kind, change) = match self.news.iter().map(|mail| mail.kind).min() {
            Some(kind) => {
                let uids = self.news.iter().map(|mail| mail.uid);
                (kind, uids.max().unwrap_or_default().to_string())
            }
            None => {
                let at = self.ended_at.map_or(0, |at| at.timestamp());
                (Kind::Ended, format!("ended-{at}"))
            }
        };
        let uid_validity = self.read.and_then(|read| read.uid_validity);
        let validity = uid_validity.map_or_else(|| "-".to_string(), |v| v.to_string());
        MailWatchEvent {
            event_id: format!("{}/{validity}/{change}", self.watch_id),
            watch_id: self.watch_id.clone(),
            kind,
            account: self.account.clone(),
            folder: self.folder.clone(),
            uid_validity,
            messages: self.news.clone(),
            omitted: self.omitted,
            read_with: READ_FN.to_string(),
            stopped_because,
            final_event: stopped_because.is_some(),
        }
    }

    /// One event of each kind it could tell, to ask who observes the watch.
    pub fn possible_events(&self) -> Vec<MailWatchEvent> {
        let event = MailWatchEvent {
            messages: Vec::new(),
            ..self.event(None)
        };
        [
            Kind::Reply,
            Kind::Mail,
            Kind::Bounce,
            Kind::AutomaticReply,
            Kind::Ended,
        ]
        .into_iter()
        .flat_map(|kind| [(kind, false), (kind, true)])
        .map(move |(kind, final_event)| MailWatchEvent {
            kind,
            final_event,
            ..event.clone()
        })
        .collect()
    }
}
