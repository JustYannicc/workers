//! A fresh session in a chat that goes on: everything stays on screen, and
//! the agent starts with nothing that was said before.
//!
//! One entry in the transcript draws the line. It is a `compaction` record
//! with an empty summary and no kept tail, marked `cleared`: every reader of
//! the path opens its window behind such a record already, a fork takes it
//! along, going back to a message before it leaves it behind, and a harness
//! from before this module honours it too.

use serde_json::{Value, json};

use crate::clients::session::LoadedEntry;
use crate::context_path::COMPACTION;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::harnesses::{ForeignTarget, RELEASE_SUFFIX};
use crate::functions::switch::{Released, busy_words, call_release, observers};
use crate::types::message::AgentMessage;

/// The command, alone in a message.
pub const COMMAND: &str = "/clear";
const CLEARED: &str = "cleared";

/// Whether `text` is the command: nothing around it, in any case, because a
/// phone writes a capital by itself. With words behind it, it is a sentence.
pub fn is_command(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case(COMMAND)
}

/// The data of the entry that draws the line.
pub fn line(now_ms: i64) -> Value {
    json!({
        "summary": "",
        "tail_start_entry_id": null,
        "trigger": "clear",
        "timestamp": now_ms,
        CLEARED: true,
    })
}

/// Whether a `compaction` record's data draws the line instead of summing up
/// what came before.
pub fn is_line(data: &Value) -> bool {
    data[CLEARED] == true
}

/// The data of `entry`, when it is a line.
fn line_of(entry: &LoadedEntry) -> Option<&Value> {
    let custom = entry.custom.as_ref()?;
    (custom.custom_type == COMPACTION && is_line(&custom.data)).then_some(&custom.data)
}

/// `path` from the last line on: what the agent may know.
pub fn since_line(path: &[LoadedEntry]) -> &[LoadedEntry] {
    let line = path.iter().rposition(|entry| line_of(entry).is_some());
    &path[line.map_or(0, |at| at + 1)..]
}

/// Whether a line was drawn on `path` after `at_ms`. Not only the latest
/// `compaction` record: the fresh session may have been compacted since.
fn drawn_after(path: &[LoadedEntry], at_ms: i64) -> bool {
    path.iter()
        .filter_map(line_of)
        .filter_map(|line| line["timestamp"].as_i64())
        .any(|drawn| drawn >= at_ms)
}

pub(crate) fn refused(session_id: &str, reason: &str, message: impl Into<String>) -> HarnessError {
    HarnessError::rejected(
        "clear_refused",
        message.into(),
        json!({ "reason": reason, "session_id": session_id }),
    )
}

/// Starts a fresh session in the chat and draws the line as `line_id`.
/// Answers whether it did: with nothing said since the last line, or ever,
/// the session is fresh already. A refusal (`clear_refused` with a `reason`)
/// writes nothing.
///
/// `target` is the agent worker that runs the chat, none for iii's own loop.
/// The caller holds the session's lock, and no turn of the chat runs.
pub(crate) async fn begin(
    deps: &Deps,
    session_id: &str,
    target: Option<&ForeignTarget>,
    line_id: &str,
) -> Result<bool, HarnessError> {
    let refuse = |reason: &str, message: String| refused(session_id, reason, message);
    let session = deps.session().await;
    let metadata = session.metadata_of(session_id).await?.ok_or_else(|| {
        HarnessError::InvalidRequest(format!(
            "nothing to clear: session `{session_id}` does not exist"
        ))
    })?;
    if crate::functions::send::is_read_only(&metadata) {
        let message = "This chat is read-only, so it can't start a fresh session.";
        return Err(refuse("not_clearable", message.into()));
    }
    if metadata
        .get("parent_session_id")
        .is_some_and(Value::is_string)
    {
        let message = "This chat belongs to a sub-agent. Clear the chat that started it instead.";
        return Err(refuse("not_clearable", message.into()));
    }
    if crate::ask_store::open_count(deps, session_id).await? > 0 {
        let message = "This chat waits for your answer. Answer or dismiss it first, then clear.";
        return Err(refuse("open_card", message.into()));
    }
    let path = session.messages_without_images(session_id).await?;
    if since_line(&path)
        .iter()
        .all(|entry| entry.message.is_none())
    {
        return Ok(false);
    }
    match target {
        Some(target) => let_go(deps, session_id, target).await?,
        None => forget_known(deps, session_id).await?,
    }
    let timeout = deps.cfg().await.session_timeout_ms;
    if let Err(error) = crate::context_snapshot::delete(&deps.iii, session_id, timeout).await {
        tracing::debug!(session_id, %error, "the old session's context size is still shown");
    }
    let line = line(AgentMessage::now_ms());
    session
        .append_custom(session_id, COMPACTION, line, line_id, None)
        .await?;
    if let Err(error) = tell_what_goes_on(deps, session_id, line_id).await {
        tracing::warn!(session_id, %error, "the fresh session was not told what still runs from before");
    }
    Ok(true)
}

/// What was started above the line goes on and reports into the fresh
/// session. The agent there never heard of it, so it is told once, and the
/// person sees the same: a `notice`, which the handoff passes on to an agent
/// worker, and a `model_notice` for iii's own loop.
async fn tell_what_goes_on(
    deps: &Deps,
    session_id: &str,
    line_id: &str,
) -> Result<(), HarnessError> {
    let session = deps.session().await;
    let children = session.children(session_id).await?;
    let working = children
        .iter()
        .filter(|child| !child.read_only && child.status.as_deref() == Some("working"))
        .count();
    let agents = match working {
        0 => None,
        1 => Some("a sub-agent".to_string()),
        n => Some(format!("{n} sub-agents")),
    };
    let watches = observers(deps, session_id).await?;
    let on = [
        agents,
        watches.map(|labels| format!("observers ({labels})")),
    ];
    let on: Vec<String> = on.into_iter().flatten().collect();
    if on.is_empty() {
        return Ok(());
    }
    let message = format!(
        "Still running from before this fresh session: {}. They report here, about work that was discussed above.",
        on.join(" and ")
    );
    let shown = json!({ "reason": "fresh_session", "message": message });
    session
        .append_custom(session_id, "notice", shown, &format!("{line_id}_on"), None)
        .await?;
    let told = json!({ "role": "user", "timestamp": AgentMessage::now_ms(),
        "content": [{ "type": "text", "text": message }] });
    let told = crate::window::notice_data("fresh-session", &told);
    let id = format!("{line_id}_told");
    session
        .append_custom(session_id, crate::window::MODEL_NOTICE, told, &id, None)
        .await
}

/// The agent's worker ends its session of the chat. A crash between this and
/// the line leaves a chat without a line, and its next turn gets the earlier
/// messages as text: nothing claims a fresh session that isn't one.
async fn let_go(deps: &Deps, session_id: &str, target: &ForeignTarget) -> Result<(), HarnessError> {
    let name = target.name.as_str();
    let refuse = |reason: &str, message: String| Err(refused(session_id, reason, message));
    if !target.clear {
        let message =
            format!("{name} can't start a fresh session in this chat. Start a new chat instead.");
        return refuse("not_clearable", message);
    }
    let release = format!("{}{RELEASE_SUFFIX}", target.namespace);
    match call_release(deps, &release, session_id).await {
        Ok(Released::Released) => crate::functions::ext_turn::start_over(deps, session_id).await,
        Ok(Released::Busy(reason)) => refuse("agent_busy", busy_words(name, &reason, "clear")),
        Err(detail) => refuse(
            "release_failed",
            format!("{name} did not let go of this chat ({detail}). Send /clear again."),
        ),
    }
}

/// What the next turn of iii's own loop would take over as known to the
/// agent: its to-do list, the files, function contracts and skills it read
/// above the line, and why the old context could not be compacted.
async fn forget_known(deps: &Deps, session_id: &str) -> Result<(), HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    crate::todo::delete(&deps.iii, session_id, timeout).await?;
    crate::file_ledger::forget(deps, session_id, timeout).await?;
    crate::autocompact::clear_backoff(deps, session_id).await;
    let Some(mut last) = crate::state::get_turn(&deps.iii, session_id, timeout).await? else {
        return Ok(());
    };
    last.functions_acknowledged = None;
    last.function_contract_ledger = Default::default();
    last.skill_ack = None;
    last.skills_started = false;
    last.context_snapshot = None;
    crate::state::put_turn(&deps.iii, &last, timeout).await
}

/// Refuses to run a turn again that started at `started_at`, before the
/// person started a fresh session: its message stands above the line, and
/// the agent would work on something it was made to forget.
pub(crate) async fn refuse_turn_before_line(
    deps: &Deps,
    session_id: &str,
    started_at: i64,
) -> Result<(), HarnessError> {
    let session = deps.session().await;
    let path = session.messages_without_images(session_id).await?;
    if drawn_after(&path, started_at) {
        return Err(crate::accounts::nothing_to_retry(session_id));
    }
    Ok(())
}

#[cfg(test)]
#[path = "fresh_tests.rs"]
mod tests;
