//! How a watch ends, and why. One that nobody ends costs requests and turns
//! for ever, so it also ends when it cannot be read any more, or when nothing
//! comes of it but more comments.

use chrono::Utc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::Failure;
use super::listeners::listens;
use super::normalize::{make_event, persist_event_with_policy};
use super::notifications::{CompactEvent, NotificationPolicy, NotificationProfile, effective};
use super::types::{Category, Data, Watch, WatchState};

/// Failed looks in a row.
const FAILED_READS: u32 = 8;
/// Notifications in a row with nothing but comments and reviews: the way out
/// when two bots answer each other.
const COMMENT_ROUNDS: u32 = 10;

/// Why a watch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StoppedBecause {
    /// Merged, or closed where that ends it.
    Done,
    /// `expires_at` has passed.
    Expired,
    /// Somebody called unwatch. No last event.
    Unwatched,
    /// Nobody observed it for `orphan_grace_minutes`. No last event.
    NoObserver,
    /// It could not be read eight times in a row.
    Unreadable,
    /// Ten notifications in a row had nothing but comments and reviews.
    NoProgress,
}

/// What counts towards an end.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    failed_reads: u32,
    comment_rounds: u32,
    /// The commit those rounds are about: a push starts over.
    head: Option<String>,
    /// The last one counted: several observers get one round each.
    round: String,
}

fn only_comments(digest: &CompactEvent) -> bool {
    let mut items = digest.items.iter();
    items.all(|i| matches!(i.category, Category::Comments | Category::Reviews))
}

impl Limits {
    fn rounds_on(&self, head: Option<&str>) -> u32 {
        if self.head.as_deref() == head {
            self.comment_rounds
        } else {
            0
        }
    }
    /// A look brought the pull request.
    pub(crate) fn read(&mut self) {
        self.failed_reads = 0;
    }
}

impl Watch {
    pub(crate) fn end(&mut self, because: StoppedBecause) {
        self.status = match because {
            StoppedBecause::Done => WatchState::Completed,
            StoppedBecause::Expired => WatchState::Expired,
            _ => WatchState::Stopped,
        };
        self.stopped_because = Some(because);
        self.orphaned_at = None;
    }
    /// The same watch goes on where it stopped.
    pub(crate) fn resume(&mut self) {
        self.status = WatchState::Preparing;
        self.stopped_because = None;
        self.limits = Limits::default();
        self.error = None;
        self.orphaned_at = None;
    }
    /// Whether it ended because nobody wants to hear of it.
    pub(crate) fn unwanted(&self) -> bool {
        matches!(
            self.stopped_because,
            Some(StoppedBecause::Unwatched | StoppedBecause::NoObserver)
        )
    }
    /// A look failed. Whether it was the last one: what passes by itself, a
    /// lost connection or a rate limit, never ends a watch.
    pub(crate) fn unread(&mut self, e: &Failure) -> bool {
        self.error = Some(e.to_string());
        if !e.passes() {
            self.limits.failed_reads += 1;
        }
        self.limits.failed_reads >= FAILED_READS
    }
    /// Whether `digest`, about to be delivered, is one round too many.
    fn exhausted_by(&self, digest: &CompactEvent) -> bool {
        let head = self.snapshot.head_sha.as_deref();
        self.live()
            && only_comments(digest)
            && self.limits.round != digest.event_id
            && self.limits.rounds_on(head) + 1 >= COMMENT_ROUNDS
    }
    /// `digest` was delivered.
    pub(crate) fn told(&mut self, digest: &CompactEvent) {
        let head = self.snapshot.head_sha.clone();
        let rounds = self.limits.rounds_on(head.as_deref());
        if !only_comments(digest) {
            self.limits.comment_rounds = 0;
        } else if self.limits.round != digest.event_id {
            self.limits.comment_rounds = rounds + 1;
        }
        self.limits.head = head;
        self.limits.round.clone_from(&digest.event_id);
    }
}

/// Whether a watch ends with `digest`. Never while somebody asked for more than
/// digests of it: to them the comments may be what they watch for.
pub(crate) fn exhausted(
    d: &Data,
    id: &str,
    digest: &CompactEvent,
    policy: &NotificationPolicy,
) -> bool {
    let Some(w) = d.watches.get(id).filter(|w| w.exhausted_by(digest)) else {
        return false;
    };
    let mut listening = d.subscribers.values().filter(|s| listens(&s.filter, id, w));
    listening.all(|s| effective(s, policy).profile == NotificationProfile::AgentActionable)
}

/// Ends a watch and says so to whoever observes it, now or next.
pub(crate) fn end(d: &mut Data, id: &str, because: StoppedBecause, policy: &NotificationPolicy) {
    let kind = match because {
        StoppedBecause::Expired => "expired",
        StoppedBecause::Unreadable => "unreadable",
        StoppedBecause::NoProgress => "no_progress",
        // The first comes as merged or closed, the others without an event.
        StoppedBecause::Done | StoppedBecause::Unwatched | StoppedBecause::NoObserver => return,
    };
    let Some(w) = d.watches.get_mut(id).filter(|w| w.live()) else {
        return;
    };
    w.end(because);
    let event = make_event(w, Category::Pr, kind, "lifecycle", 0, true);
    // One that goes on can end the same way again.
    let source = format!("{kind}:{}", Utc::now().timestamp());
    persist_event_with_policy(d, event, &source, policy);
}
