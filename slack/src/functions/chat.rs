//! `slack::chat::*` — messaging methods.

use std::sync::Arc;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::deps::Deps;
use crate::{said, slack_method};

pub const POST_ID: &str = "slack::chat::post-message";
pub const UPDATE_ID: &str = "slack::chat::update";
pub const DELETE_ID: &str = "slack::chat::delete";
pub const EPHEMERAL_ID: &str = "slack::chat::post-ephemeral";
pub const SCHEDULE_ID: &str = "slack::chat::schedule-message";

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct PostMessageReq {
    /// Channel or DM id to post to (e.g. `C0123ABC` or `D0123ABC`). A user id
    /// (`U0123ABC`) is refused where a person is asked first: use the DM's.
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Block Kit blocks (array). Mutually exclusive with `markdown_text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Value>,
    /// Markdown body (≤12000 chars). Mutually exclusive with `blocks`/`text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown_text: Option<String>,
    /// Parent message ts to reply in a thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    /// Any other chat.postMessage parameter (unfurl_links, username, …).
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct UpdateReq {
    pub channel: String,
    /// ts of the message to edit.
    pub ts: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown_text: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct DeleteReq {
    pub channel: String,
    pub ts: String,
    /// Slack's own `chat.delete` parameter, passed through unchanged (to choose
    /// the token, use `use_user_token`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_user: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct PostEphemeralReq {
    pub channel: String,
    /// User who will see the ephemeral message.
    pub user: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ScheduleMessageReq {
    pub channel: String,
    /// Unix epoch seconds to post at.
    pub post_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

/// All fields are optional.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListScheduledReq {
    /// Only what goes to this conversation, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Only what goes out at this time or later, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest: Option<String>,
    /// Only what goes out at this time or earlier, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `response_metadata.next_cursor` of the answer before, for the next page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetPermalinkReq {
    pub channel: String,
    pub message_ts: String,
}

slack_method!(
    get_permalink,
    "slack::chat::get-permalink",
    "chat.getPermalink",
    "Get a permalink URL for a message.",
    GetPermalinkReq
);

slack_method!(
    list_scheduled,
    "slack::chat::list-scheduled",
    "chat.scheduledMessages.list",
    "List the scheduled messages that have not gone out yet: all that were scheduled with the same token, by others who use it too, and none from Slack's own app.",
    ListScheduledReq
);

pub fn register(iii: &Arc<IIIClient>, deps: &Arc<Deps>) {
    said::register::<PostMessageReq>(
        iii,
        deps,
        POST_ID,
        "chat.postMessage",
        "Post a message to a channel, DM, or thread.",
    );
    said::register::<UpdateReq>(
        iii,
        deps,
        UPDATE_ID,
        "chat.update",
        "Edit an existing message by ts.",
    );
    said::register::<DeleteReq>(
        iii,
        deps,
        DELETE_ID,
        "chat.delete",
        "Delete a message by ts.",
    );
    said::register::<PostEphemeralReq>(
        iii,
        deps,
        EPHEMERAL_ID,
        "chat.postEphemeral",
        "Post a message visible only to one user.",
    );
    said::register::<ScheduleMessageReq>(
        iii,
        deps,
        SCHEDULE_ID,
        "chat.scheduleMessage",
        "Schedule a message to post at a future time.",
    );
    list_scheduled(iii, deps);
    get_permalink(iii, deps);
}
