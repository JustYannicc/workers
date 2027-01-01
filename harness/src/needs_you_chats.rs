//! One ordering and clearing rule for chat screens. Join the index and the
//! turn summaries already kept by the harness to current session metadata.
//! Nothing here owns an answer, a turn or a read mark.

mod cards;
mod turns;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iii_sdk::{RegisterFunction, Source, errors::Error};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::accounts_facade::conversations;
use crate::clients::session::SessionSummary;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::projects;
use crate::types::message::AgentMessage;

pub(crate) use cards::Cards;
pub(crate) use turns::End;

pub const ID: &str = "harness::needs-you::chats";
pub const DESCRIPTION: &str = "Internal: questions, approvals and the latest chat outcomes. \
    Filter by kinds and root_session_id before counting and limiting. Read again on \
    harness::needs-you::on-chats-changed.";
pub const CHANGED: &str = "harness::needs-you::on-chats-changed";
pub(crate) const ON_SESSION: &str = "harness::needs-you::on-session-change";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Question,
    Approval,
    FailedChat,
    FinishedChat,
    FailedRun,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct ChatsRequest {
    kinds: Option<Vec<Kind>>,
    root_session_id: Option<String>,
    limit: Option<u32>,
}

impl ChatsRequest {
    fn wants(&self, kind: Kind) -> bool {
        self.kinds.as_ref().is_none_or(|kinds| kinds.contains(&kind))
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
struct At {
    #[serde(skip_serializing_if = "Option::is_none")]
    entry_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    question_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    function_call_id: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct ChatItem {
    id: String,
    kind: Kind,
    session_id: String,
    root_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    since_ms: i64,
    at: At,
    #[serde(skip_serializing_if = "Option::is_none")]
    card_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    more: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

impl ChatItem {
    fn new(root: &SessionSummary, id: String, kind: Kind, since_ms: i64) -> Self {
        let project = root
            .meta_str(crate::projects::METADATA_KEY)
            .filter(|id| *id != crate::projects::NONE);
        Self {
            id,
            kind,
            session_id: root.session_id.clone(),
            root_session_id: root.session_id.clone(),
            title: Some(root.title.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            project_id: project.map(str::to_owned),
            folder: projects::session_root(root)
                .filter(|_| project.is_none())
                .map(str::to_owned),
            since_ms,
            at: At::default(),
            card_kind: None,
            question: None,
            why: None,
            more: None,
            label: None,
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub struct ChatsResponse {
    epoch: String,
    revision: u64,
    total: usize,
    unknown: Vec<Kind>,
    items: Vec<ChatItem>,
}

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChatsChanged {
    epoch: String,
    revision: u64,
}

pub(crate) struct Clock {
    epoch: String,
    revision: AtomicU64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            epoch: uuid::Uuid::new_v4().to_string(),
            revision: AtomicU64::new(0),
        }
    }
}

impl Clock {
    pub(crate) fn stamp(&self) -> ChatsChanged {
        ChatsChanged {
            epoch: self.epoch.clone(),
            revision: self.revision.load(Ordering::SeqCst),
        }
    }

    pub(crate) fn advance(&self) -> ChatsChanged {
        ChatsChanged {
            epoch: self.epoch.clone(),
            revision: self.revision.fetch_add(1, Ordering::SeqCst) + 1,
        }
    }
}

pub(crate) type Sessions = HashMap<String, SessionSummary>;

pub(crate) struct View {
    items: Vec<ChatItem>,
    waiting: HashSet<String>,
    questions_known: bool,
    approvals_known: bool,
    turns_known: bool,
}

impl View {
    fn answer(mut self, req: ChatsRequest, stamp: ChatsChanged) -> ChatsResponse {
        let unknown = [
            (Kind::Question, self.questions_known),
            (Kind::Approval, self.approvals_known),
            (Kind::FailedChat, self.turns_known),
            (Kind::FinishedChat, self.turns_known),
            (Kind::FailedRun, false),
        ]
        .into_iter()
        .filter_map(|(kind, known)| (!known && req.wants(kind)).then_some(kind))
        .collect();
        self.items.retain(|item| {
            req.wants(item.kind)
                && req
                    .root_session_id
                    .as_ref()
                    .is_none_or(|id| id == &item.root_session_id)
        });
        self.items.sort_unstable_by(|a, b| {
            (a.kind == Kind::FinishedChat, a.since_ms, &a.id)
                .cmp(&(b.kind == Kind::FinishedChat, b.since_ms, &b.id))
        });
        let total = self.items.len();
        if let Some(limit) = req.limit {
            self.items.truncate(limit as usize);
        }
        ChatsResponse {
            epoch: stamp.epoch,
            revision: stamp.revision,
            total,
            unknown,
            items: self.items,
        }
    }
}

pub async fn chats(deps: &Deps, req: ChatsRequest) -> Result<ChatsResponse, HarnessError> {
    // Stamp before any awaits. A concurrent change must supersede this reply.
    let stamp = deps.events.chats_stamp();
    let outcomes = req.wants(Kind::FailedChat) || req.wants(Kind::FinishedChat);
    let sessions = if outcomes || req.wants(Kind::Question) || req.wants(Kind::Approval) {
        deps.session()
            .await
            .list_summaries(None)
            .await
            .ok()
            .map(|rows| {
                rows.into_iter()
                    .map(|s| (s.session_id.clone(), s))
                    .collect::<Sessions>()
            })
    } else {
        None
    };
    let mut view = deps.needs_you.chat_cards(sessions.as_ref());
    if outcomes && let Some(sessions) = sessions {
        // A malformed binding might be the one keeping a turn parked.
        let bindings = crate::state::list_values::<crate::bindings::Binding>(
            &deps.iii,
            crate::state::BINDING_SCOPE,
            deps.cfg().await.session_timeout_ms,
        )
        .await;
        if let Ok(bindings) = bindings {
            let (turns, complete) = conversations::chat_turns(&deps.iii);
            view.turns_known = complete;
            let now = AgentMessage::now_ms();
            if let Some(due) = view.outcomes(&sessions, turns, &bindings, now) {
                let events = deps.events.clone();
                deps.ask_timers.arm("needs-you-chats:expiry", due, async move {
                    events.chats_changed().await;
                });
            }
        }
    }
    Ok(view.answer(req, stamp))
}

/// Only an invalidation. No session content crosses this observer.
pub fn register(deps: &Arc<Deps>) {
    let events = deps.events.clone();
    deps.iii.register_function(
        ON_SESSION,
        RegisterFunction::new_async(move |_: Value| {
            let events = events.clone();
            async move {
                if iii_sdk::current_invocation().is_some_and(|ctx| ctx.activation.is_some()) {
                    events.chats_changed().await;
                }
                Ok::<_, Error>(json!({}))
            }
        })
        .description("Internal: tell chat readers when a session changes.")
        .metadata(json!({"internal": true})),
    );
    for source in [
        "session::on-meta-updated",
        "session::on-status-changed",
        "session::on-deleted",
    ] {
        let iii = deps.iii.clone();
        let _observer = crate::observers::keep(move || {
            iii.observe(Source::function(source).capture([]), ON_SESSION)
        });
    }
}

#[cfg(test)]
mod tests;
