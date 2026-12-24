//! What `slack::message::*` takes, answers and tells.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::messages::MessageArrived;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchRequest {
    /// Chosen by the caller: 1 to 128 letters, digits, `-`, `_`, `.` or `:`.
    /// Observe slack::message::on-event with it before calling watch.
    #[schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9_.:-]+$"))]
    pub watch_id: String,
    /// Slack's link to a channel, to a message (its thread is watched) or to a
    /// person's profile. Instead of `channel`, `thread_ts` and `user`.
    #[serde(default)]
    pub link: Option<String>,
    /// The configured Slack workspace. Absent means the one the link belongs
    /// to, or the default one.
    #[serde(default)]
    pub workspace: Option<String>,
    /// A conversation's id: a channel, a DM or a group DM.
    #[serde(default)]
    pub channel: Option<String>,
    /// With `channel`: only the thread of this message (its `ts`).
    #[serde(default)]
    pub thread_ts: Option<String>,
    /// A user id: only what this person writes, in `channel`, or without one
    /// everywhere the user token can read.
    #[serde(default)]
    pub user: Option<String>,
    /// When the watch ends by itself (RFC 3339), at most 30 days from now; a
    /// later time counts as 30 days.
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchId {
    /// The id `watch` was called with.
    pub watch_id: String,
}

/// What is watched. With both `channel` and `user`: that person there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Thing {
    /// The workspace's configured name.
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Not read for the first time yet.
    Preparing,
    Active,
    /// The channel was archived, or the thread deleted.
    Completed,
    Expired,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StoppedBecause {
    /// The channel was archived, or the thread's first message deleted. What a
    /// person writes is never done.
    Done,
    Expired,
    Unwatched,
    /// Nobody observed the watch for an hour.
    NoObserver,
    /// Reading failed 8 times in a row.
    Unreadable,
    /// Ten times in a row nothing but an app's answer to this worker's own
    /// message came.
    NoProgress,
}

/// The newest message seen in the thing, whoever wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Snapshot {
    /// The channel's name, when the token may read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    /// Absent until a message arrives after the watch began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<MessageArrived>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Health {
    /// Why the last read failed; absent when it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Messages that wait to be told: for an observer, or for the rest of a burst.
    pub held_messages: u32,
    /// Whether somebody observes slack::message::on-event for this watch.
    pub observed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WatchResponse {
    pub watch_id: String,
    #[serde(flatten)]
    pub thing: Thing,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_because: Option<StoppedBecause>,
    pub expires_at: DateTime<Utc>,
    pub snapshot: Snapshot,
    pub health: Health,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// Somebody wrote.
    Messages,
    /// The watch ended by itself; `stopped_because` says why.
    Ended,
}

/// Something new in a watched channel, thread or by a watched person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchEvent {
    /// The same news has the same one when it is told again.
    pub event_id: String,
    pub watch_id: String,
    pub kind: EventKind,
    #[serde(flatten)]
    pub thing: Thing,
    /// The new messages, the oldest first, without their text.
    pub messages: Vec<MessageArrived>,
    /// Older new messages that are not listed, when there were more than 50.
    pub omitted: u32,
    /// The last event of this watch.
    pub final_event: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_because: Option<StoppedBecause>,
}
