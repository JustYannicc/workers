//! `slack::conversations::*` — channel/DM management and history.

use std::sync::Arc;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::deps::Deps;
use crate::{said, slack_method};

pub const CREATE_ID: &str = "slack::conversations::create";
pub const INVITE_ID: &str = "slack::conversations::invite";
pub const JOIN_ID: &str = "slack::conversations::join";
pub const OPEN_ID: &str = "slack::conversations::open";
pub const TOPIC_ID: &str = "slack::conversations::set-topic";
pub const PURPOSE_ID: &str = "slack::conversations::set-purpose";
pub const ARCHIVE_ID: &str = "slack::conversations::archive";

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct ListReq {
    /// Comma-separated types: `public_channel,private_channel,mpim,im`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_archived: Option<bool>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ChannelReq {
    pub channel: String,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct HistoryReq {
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct RepliesReq {
    pub channel: String,
    /// Parent thread ts.
    pub ts: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct CreateReq {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_private: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct InviteReq {
    pub channel: String,
    /// Comma-separated user ids.
    pub users: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct OpenReq {
    /// Comma-separated user ids to open a DM/MPIM with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SetTopicReq {
    pub channel: String,
    pub topic: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SetPurposeReq {
    pub channel: String,
    pub purpose: String,
}

slack_method!(
    list,
    "slack::conversations::list",
    "conversations.list",
    "List channels/DMs the bot can see.",
    ListReq
);
slack_method!(
    info,
    "slack::conversations::info",
    "conversations.info",
    "Get metadata for one conversation.",
    ChannelReq
);
slack_method!(
    history,
    "slack::conversations::history",
    "conversations.history",
    "Fetch a conversation's message history.",
    HistoryReq
);
slack_method!(
    replies,
    "slack::conversations::replies",
    "conversations.replies",
    "Fetch the replies in a thread.",
    RepliesReq
);
slack_method!(
    members,
    "slack::conversations::members",
    "conversations.members",
    "List member ids of a conversation.",
    ChannelReq
);

pub fn register(iii: &Arc<IIIClient>, deps: &Arc<Deps>) {
    list(iii, deps);
    info(iii, deps);
    history(iii, deps);
    replies(iii, deps);
    said::register::<CreateReq>(
        iii,
        deps,
        CREATE_ID,
        "conversations.create",
        "Create a channel.",
    );
    said::register::<InviteReq>(
        iii,
        deps,
        INVITE_ID,
        "conversations.invite",
        "Invite users to a channel.",
    );
    said::register::<ChannelReq>(
        iii,
        deps,
        JOIN_ID,
        "conversations.join",
        "Join a public channel.",
    );
    members(iii, deps);
    said::register::<OpenReq>(
        iii,
        deps,
        OPEN_ID,
        "conversations.open",
        "Open a direct message (DM) or group DM channel with users.",
    );
    said::register::<SetTopicReq>(
        iii,
        deps,
        TOPIC_ID,
        "conversations.setTopic",
        "Set a channel topic.",
    );
    said::register::<SetPurposeReq>(
        iii,
        deps,
        PURPOSE_ID,
        "conversations.setPurpose",
        "Set a channel purpose.",
    );
    said::register::<ChannelReq>(
        iii,
        deps,
        ARCHIVE_ID,
        "conversations.archive",
        "Archive a channel.",
    );
}
