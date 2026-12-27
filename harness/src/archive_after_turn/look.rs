//! What keeps a chat open after its turn: anything that still waits for the
//! person, still runs, or can still start a turn in the chat, in one of its
//! sub-agents or in one of its side chats. A read that fails is an error, never
//! "nothing": a chat is only put away when everything answered.

use std::collections::BTreeSet;

use iii_sdk::protocol::CallRequest;
use serde_json::{Value, json};

use crate::bindings::{Binding, parks_turn};
use crate::clients::SessionClient;
use crate::clients::session::{LoadedEntry, SessionSummary};
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::observe::UNOBSERVE_ID;
use crate::needs_you::{ItemKind, approval_draft, approvals, ask_draft};
use crate::side_chat::SIDE_CHAT_OF;
use crate::types::message::AgentMessage;
use crate::types::turn::{ArchiveWish, TurnRecord};

const SHELL_LIST: &str = "shell::list";
pub(super) const NEWS: &str = "something new came in";
/// A function id is a name, not a text: one this long is somebody's text.
const NAME_CHARS: usize = 80;

pub(super) enum Look {
    /// Deleted, or archived already.
    LeaveAlone,
    /// What is still open, as the end of "Not put away: ".
    Open(String),
    Settled,
}

/// A sub-agent or a side chat of the chat, or of one of those.
struct Relative {
    id: String,
    side_chat: bool,
    working: bool,
    unsent: bool,
}

pub(super) async fn look(
    deps: &Deps,
    session: &SessionClient,
    turn: &TurnRecord,
    wish: &ArchiveWish,
) -> Result<Look, HarnessError> {
    let chat = match session.summary(&turn.session_id).await? {
        Some(chat) if !is_archived(&chat) => chat,
        _ => return Ok(Look::LeaveAlone),
    };
    let entries = session.messages_strict(&turn.session_id).await?;
    let relatives = relatives(session, &turn.session_id).await?;
    let ids: BTreeSet<&str> = relatives
        .iter()
        .map(|relative| relative.id.as_str())
        .chain([turn.session_id.as_str()])
        .collect();

    let open = if let Some(kind) = waiting_card(deps, &ids).await? {
        Some(card(kind).to_string())
    } else if last_call_failed(&entries, &turn.turn_id) {
        Some("the last step of this turn failed".to_string())
    } else if something_came(deps, &entries, turn, wish).await? {
        Some(NEWS.to_string())
    } else if chat.has_draft() {
        Some("something you wrote in it is still unsent".to_string())
    } else if let Some(relative) = relatives.iter().find(|relative| relative.unsent) {
        let place = if relative.side_chat {
            "a side chat"
        } else {
            "a sub-agent"
        };
        Some(format!(
            "something you wrote in {place} of it is still unsent"
        ))
    } else if let Some(running) = running(deps, &relatives).await? {
        Some(running.to_string())
    } else if let Some(watched) = watched(deps, turn, &ids).await? {
        Some(watched)
    } else if ids.iter().any(|id| deps.compactions.is_running(id)) {
        Some("it is still being compacted".to_string())
    } else if command_runs(deps, session, &relatives, entries).await? {
        Some("a command it started is still running".to_string())
    } else {
        None
    };
    Ok(open.map_or(Look::Settled, Look::Open))
}

pub(super) fn is_archived(chat: &SessionSummary) -> bool {
    chat.metadata
        .as_ref()
        .and_then(|metadata| metadata.get("archived_at"))
        .is_some_and(Value::is_number)
}

async fn relatives(session: &SessionClient, root: &str) -> Result<Vec<Relative>, HarnessError> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::from([root.to_string()]);
    let mut next = vec![root.to_string()];
    while let Some(of) = next.pop() {
        for (link, side_chat) in [("parent_session_id", false), (SIDE_CHAT_OF, true)] {
            for chat in session.list_summaries(Some(json!({ link: of }))).await? {
                if chat.meta_str(link) != Some(of.as_str()) || !seen.insert(chat.session_id.clone())
                {
                    continue;
                }
                next.push(chat.session_id.clone());
                found.push(Relative {
                    working: chat.status.as_deref() == Some("working"),
                    unsent: chat.has_draft(),
                    id: chat.session_id,
                    side_chat,
                });
            }
        }
    }
    Ok(found)
}

/// A card or a held call that waits for the person. Read where the Needs-you
/// index takes it from: the index in memory cannot say that the approval gate
/// did not answer.
async fn waiting_card(deps: &Deps, ids: &BTreeSet<&str>) -> Result<Option<ItemKind>, HarnessError> {
    let cards = crate::ask_store::all(deps).await?;
    if let Some(card) = cards
        .iter()
        .filter(|entry| ids.contains(entry.session_id.as_str()))
        .find_map(|entry| ask_draft(entry, None))
    {
        return Ok(Some(card.kind));
    }
    let held = approvals::pending(deps)
        .await
        .filter(|held| held.complete)
        .ok_or_else(|| HarnessError::Dependency("the held calls could not be listed".into()))?;
    Ok(held
        .records
        .iter()
        .filter_map(approval_draft)
        .find(|held| ids.contains(held.session_id.as_str()))
        .map(|held| held.kind))
}

fn card(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Question => "a question is still open",
        ItemKind::Permission | ItemKind::Approval => "it still waits for your permission",
        ItemKind::Trust => "it still asks whether to trust a folder",
        ItemKind::Terminal => "it still needs you in the terminal",
        ItemKind::Message => "a message from another chat still waits for your yes",
        ItemKind::RelayFailed => "one of your answers did not get through",
    }
}

/// Whether the chat went on without this turn, is about to, or got a message after
/// the one the wish followed, from whoever it is.
async fn something_came(
    deps: &Deps,
    entries: &[LoadedEntry],
    turn: &TurnRecord,
    wish: &ArchiveWish,
) -> Result<bool, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    let now = crate::state::get_turn_unhydrated(&deps.iii, &turn.session_id, timeout_ms).await?;
    if now.is_none_or(|now| now.turn_id != turn.turn_id || now.continues) {
        return Ok(true);
    }
    let queued = crate::state::list_queued(&deps.iii, &turn.session_id, timeout_ms).await?;
    if !queued.is_empty() {
        return Ok(true);
    }
    let newest = super::newest_message(entries, &turn.turn_id);
    Ok(newest.map(|newest| &newest.entry_id) != wish.after_entry_id.as_ref())
}

/// Whether the last thing turn `turn_id` called failed. Tidying up after it does
/// not count: its lists, the call that asked for the archive, and
/// `harness::unobserve`, which that call's own description names.
fn last_call_failed(entries: &[LoadedEntry], turn_id: &str) -> bool {
    entries
        .iter()
        .rev()
        .filter(|entry| super::of_turn(entry, turn_id))
        .find_map(|entry| match &entry.message {
            Some(AgentMessage::FunctionResult(result))
                if result.function_id != UNOBSERVE_ID
                    && !crate::description::is_bookkeeping(&result.function_id) =>
            {
                Some(result.is_error)
            }
            _ => None,
        })
        .unwrap_or(false)
}

async fn running(
    deps: &Deps,
    relatives: &[Relative],
) -> Result<Option<&'static str>, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    for relative in relatives {
        // The status covers the turns of every harness, the record a turn of
        // iii's whose status is not written yet.
        let turn = crate::state::get_turn_unhydrated(&deps.iii, &relative.id, timeout_ms).await?;
        if relative.working
            || turn.is_some_and(|turn| !turn.status.is_terminal() || turn.awaits_step())
        {
            return Ok(Some(if relative.side_chat {
                "a side chat of it is still working"
            } else {
                "a sub-agent of it is still working"
            }));
        }
    }
    Ok(None)
}

/// An observer that can still start a turn. One that repeats counts too, which
/// `is_active_observer` and `parks_turn` leave out. One that has fired its last
/// time does not, unless its message is still on the way here.
async fn watched(
    deps: &Deps,
    turn: &TurnRecord,
    ids: &BTreeSet<&str>,
) -> Result<Option<String>, HarnessError> {
    let bindings = deps.bindings().await.list().await?;
    Ok(bindings
        .iter()
        .filter(|binding| ids.contains(binding.owner.session_id.as_str()))
        .find(|binding| {
            !binding.is_spent()
                || (binding.owner.session_id == turn.session_id
                    && parks_turn(binding, turn.created_at, &turn.fired_observers))
        })
        .map(what_it_watches))
}

fn what_it_watches(binding: &Binding) -> String {
    if crate::child_report::mode(binding).is_some() {
        return "a sub-agent of it has not reported back yet".into();
    }
    match binding.source.as_ref().map(|source| &source.function_id) {
        Some(id) if id == crate::timer::ON_TIMER_FN => "a timer of it is still running".into(),
        Some(id) => format!(
            "it still watches {}",
            crate::description::one_line(id, NAME_CHARS)
        ),
        None => "it still watches something".into(),
    }
}

/// Whether a command one of these chats left running in the background still
/// runs. The shell lists its jobs without their owner, so the chats' own results
/// say which are theirs. `entries` are the chat's own.
async fn command_runs(
    deps: &Deps,
    session: &SessionClient,
    relatives: &[Relative],
    entries: Vec<LoadedEntry>,
) -> Result<bool, HarnessError> {
    let mut started = jobs_in(entries);
    for relative in relatives {
        started.extend(jobs_in(
            session.messages_without_images(&relative.id).await?,
        ));
    }
    if started.is_empty() {
        return Ok(false);
    }
    let answer = deps
        .iii
        .call(CallRequest {
            function_id: SHELL_LIST.into(),
            payload: json!({}),
            action: None,
            timeout_ms: Some(deps.cfg().await.session_timeout_ms),
        })
        .await;
    let answer = match answer {
        Ok(answer) => answer,
        // Its commands ended with it.
        Err(_) if super::is_absent(deps, SHELL_LIST).await => return Ok(false),
        Err(error) => return Err(HarnessError::Dependency(format!("{SHELL_LIST}: {error}"))),
    };
    let jobs = answer["jobs"]
        .as_array()
        .ok_or_else(|| HarnessError::Dependency("shell::list answered no jobs".into()))?;
    Ok(jobs.iter().any(|job| {
        job["status"] == "running" && job["id"].as_str().is_some_and(|id| started.contains(id))
    }))
}

/// The background commands these entries started.
fn jobs_in(entries: Vec<LoadedEntry>) -> BTreeSet<String> {
    entries
        .into_iter()
        .filter_map(|entry| match entry.message {
            Some(AgentMessage::FunctionResult(result))
                if result.function_id == "shell::exec_bg" =>
            {
                result.details["job_id"].as_str().map(str::to_string)
            }
            _ => None,
        })
        .collect()
}
