//! Archived conversations end the observers that notify them.
//!
//! An archived conversation is put away: nothing it observes may start
//! another turn in it. `session::archive` only marks the root's metadata, and
//! sub-agents and side chats count as archived through it
//! (session-manager/src/archive.rs), so the answer is always read from the
//! sessions ([`mark`]), never from an event.
//!
//! It is asked in two places. The binding pass ([`super::expiry::sweep`]:
//! at boot, on every worker change, and when a conversation is archived,
//! [`on_session_archived`]) ends the observers, so the engine stops
//! delivering to them and a source nobody else observes can stop. A delivery
//! asks again ([`stops_delivery`]), because an event can be lost and a call
//! can already be on its way.
//!
//! An archive can be undone for [`mark::UNDO_MS`]. Until then nothing ends:
//! deliveries wait in a queue ([`held`]), deadlines wait too, and the pass sets
//! one timer for itself.
//!
//! Only what the conversation observes to notify itself ends
//! ([`notifies_itself`]). An observer that calls a function starts no turn and
//! goes on. A child report stays until its child ends, and its gate then
//! retires it without a turn ([`crate::child_report`]).
//!
//! Unarchiving later brings nothing back, so the conversation is told what
//! ended, in a message that starts no turn ([`tell`]).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use held::Held;
pub(crate) use held::LOOK_MS;
use mark::{Marks, mark_of};
pub use mark::{is_archived, is_final, undo_until};

use super::Binding;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::observer_deliver::{self, DeliverResult};
use crate::subscriptions::fired;
use crate::types::message::AgentMessage;

mod held;
mod mark;

/// Internal target of the observer of `session::on-meta-updated`.
pub const ON_SESSION_ARCHIVED_ID: &str = "harness::on-session-archived";
pub const ON_SESSION_ARCHIVED_DESC: &str =
    "Internal: end the observers that notify an archived conversation. Not called directly.";

/// The pass's one timer in [`Deps::archive_timer`].
const PASS_TIMER: &str = "binding-pass";

/// Compare-and-delete rounds against concurrent fires; a delivery or the next
/// pass ends what is left.
const END_ROUNDS: usize = 8;

/// The longest list of observers in the conversation's message.
const LIST_MAX: usize = 2_000;

/// The delivered event, unread: the pass reads what is archived now.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct SessionArchivedEvent {}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SessionArchivedAck {
    pub ok: bool,
}

/// An archived conversation's metadata changed: run the binding pass.
/// Several in a row become one pass, which sets the timer for the end of the
/// undo time.
pub async fn on_session_archived(
    deps: &Deps,
    _event: SessionArchivedEvent,
) -> Result<SessionArchivedAck, HarnessError> {
    deps.kicks.bindings.notify_one();
    Ok(SessionArchivedAck { ok: true })
}

/// Whether `binding` is an observer its owner created to notify itself, with
/// a delivery left. Not a call of a function, not a child report, and not a
/// spent one: its last delivery is on its way and retires it.
fn notifies_itself(binding: &Binding) -> bool {
    binding.target.function_id == crate::functions::SEND_ID
        && super::expiry::notified_session(binding) == binding.owner.session_id
        && crate::child_report::mode(binding).is_none()
        && !binding.is_spent()
}

/// At delivery: `Some` when an archive stops it. While the archive can be
/// undone the binding stays and `event` waits in its queue; past that the
/// binding ends. A child report past it goes on to its gate, which retires it.
pub async fn stops_delivery(
    deps: &Deps,
    binding: &Binding,
    event: &Value,
) -> Option<DeliverResult> {
    let report = crate::child_report::mode(binding).is_some();
    if !report && !notifies_itself(binding) {
        return None;
    }
    let owner = &binding.owner.session_id;
    let mark = mark_of(deps, owner).await;
    if held::hold(deps, binding, event, mark.undo_until()) {
        return Some(DeliverResult::stopped(
            "archived",
            "the owner's conversation was just archived; delivered in order if that is undone",
        ));
    }
    if report || !mark.is_archived() {
        return None;
    }
    end(deps, owner, vec![binding.clone()]).await;
    Some(DeliverResult::stopped(
        "archived",
        "the owner's conversation is archived; the observer was removed",
    ))
}

/// In the binding pass: end every binding that notifies an archived
/// conversation, and return the others. Those of a conversation whose archive
/// can still be undone are among them, and the pass runs again when the first
/// of these times is over. What cannot be read is left to the next pass and to
/// its deliveries.
pub async fn end_archived(deps: &Deps, bindings: Vec<Binding>) -> Vec<Binding> {
    let mut marks = Marks::default();
    let mut next_pass: Option<i64> = None;
    let mut rest = Vec::new();
    let mut by_owner: BTreeMap<String, Vec<Binding>> = BTreeMap::new();
    for binding in bindings {
        if !notifies_itself(&binding) {
            rest.push(binding);
            continue;
        }
        let mark = marks.of(deps, &binding.owner.session_id).await;
        let undo_until = mark.undo_until();
        if mark.is_archived() && undo_until.is_none() {
            by_owner
                .entry(binding.owner.session_id.clone())
                .or_default()
                .push(binding);
        } else {
            next_pass = [next_pass, undo_until].into_iter().flatten().min();
            rest.push(binding);
        }
    }
    if let Some(at) = next_pass {
        // One id, so a later pass replaces the timer.
        let kick = deps.kicks.bindings.clone();
        deps.archive_timer
            .arm(PASS_TIMER, at, async move { kick.notify_one() });
    }
    for (owner, bindings) in by_owner {
        end(deps, &owner, bindings).await;
    }
    rest
}

/// Remove `bindings` of the archived `session_id`, then report them in a task
/// of its own: the report waits for the session's lock, which a running step
/// holds.
async fn end(deps: &Deps, session_id: &str, bindings: Vec<Binding>) {
    let mut ended = Vec::new();
    for binding in bindings {
        if let Some(binding) = remove(deps, binding).await {
            ended.push(binding);
        }
    }
    if ended.is_empty() {
        return;
    }
    tracing::info!(
        session_id,
        ended = ended.len(),
        "conversation archived: its observers ended"
    );
    let (deps, session_id) = (deps.clone(), session_id.to_string());
    tokio::spawn(async move { report(&deps, &session_id, &ended).await });
}

/// Delete the record, then dispose the observer. The delete is the claim, as
/// for an expiry: of two callers one gets the binding back, and a fire that
/// took the last delivery meanwhile keeps it.
async fn remove(deps: &Deps, mut binding: Binding) -> Option<Binding> {
    let store = deps.bindings().await;
    for _ in 0..END_ROUNDS {
        match store.delete_if_unchanged(&binding).await {
            Ok(true) => {
                if binding.observer_id.is_some() {
                    super::dispose_observer(deps, &binding.id).await;
                }
                return Some(binding);
            }
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(binding = %binding.id, %error, "an archived conversation's observer could not be removed");
                return None;
            }
        }
        binding = store
            .get(&binding.id)
            .await
            .ok()
            .flatten()
            .filter(notifies_itself)?;
    }
    None
}

/// What removing `ended` leaves to do: the timeline's records, the
/// conversation's message, and the end of an exchange that waited on them.
async fn report(deps: &Deps, session_id: &str, ended: &[Binding]) {
    let session = deps.session().await;
    for binding in ended {
        fired::emit(
            &session,
            session_id,
            &format!("e_obsarchived_{}", binding.id),
            fired::retirement_record(
                binding,
                fired::FireOutcome::Unregistered,
                fired::RetirementReason::Unregistered,
                Some("the conversation was archived"),
                fired::now_ms(),
            ),
        )
        .await;
    }
    if let Err(error) = tell(deps, session_id, ended).await {
        tracing::warn!(session_id, %error, "an archived conversation could not be told that its observers ended");
    }
    crate::child_report::close_parked(deps, session_id, ended).await;
}

/// Leave the conversation a message its next turn reads. It starts none and
/// prolongs none: a turn that still runs would take it as a reason to go on,
/// so then there are the records only. The same for an agent of another
/// harness, which does not read iii's transcript.
async fn tell(deps: &Deps, session_id: &str, ended: &[Binding]) -> Result<(), HarnessError> {
    use crate::functions::harnesses::{III, session_harness};

    let (session, timeout_ms) = (deps.session().await, deps.cfg().await.session_timeout_ms);
    let (Some(first), Some(stored)) = (ended.first(), session.stored(session_id).await?) else {
        return Ok(());
    };
    if session_harness(stored.harness.as_deref(), Some(&stored.metadata)) != III {
        return Ok(());
    }
    let going_on: Vec<Binding> = match deps.bindings().await.list_for_owner(session_id).await {
        Ok(owned) => owned.into_iter().filter(calls_a_function).collect(),
        Err(error) => {
            tracing::warn!(session_id, %error, "could not list the observers that go on");
            Vec::new()
        }
    };
    let message = AgentMessage::user_text(ended_text(ended, &going_on));

    let _guard = deps.locks.guard(session_id).await;
    let running = crate::state::get_turn_unhydrated(&deps.iii, session_id, timeout_ms)
        .await?
        .is_some_and(|turn| !turn.status.is_terminal());
    if !running {
        let entry_id = format!("e_archived_{}", first.id);
        let origin = json!({ "notification": true });
        session
            .append(session_id, &message, Some(&entry_id), None, Some(&origin))
            .await?;
    }
    Ok(())
}

/// An observer with a `target`: an archive leaves it alone.
fn calls_a_function(binding: &Binding) -> bool {
    binding.target.function_id != crate::functions::SEND_ID && !binding.is_spent()
}

fn ended_text(ended: &[Binding], going_on: &[Binding]) -> String {
    let mut text = format!(
        "[notification] this conversation was archived, which removed its observers: {}. \
         Nothing they observed will notify this session, and unarchiving does not bring them back. \
         If one still matters once the conversation is unarchived, observe it again and then read \
         its current state.",
        listed(ended, named)
    );
    if !going_on.is_empty() {
        let list = listed(going_on, |binding| {
            format!(
                "{} calls `{}` (id {})",
                named(binding),
                binding.target.function_id,
                binding.id
            )
        });
        text.push_str(&format!(
            " Observers with a `target` go on: {list}. Remove one with harness::unobserve."
        ));
    }
    text
}

/// What `binding` observes, with its label.
fn named(binding: &Binding) -> String {
    let source = binding
        .source
        .as_ref()
        .map_or("an unknown function", |source| source.function_id.as_str());
    match crate::functions::observers_list::binding_label(binding) {
        Some(label) => format!("`{source}` ({label})"),
        None => format!("`{source}`"),
    }
}

fn listed(bindings: &[Binding], text: impl Fn(&Binding) -> String) -> String {
    let list: Vec<String> = bindings.iter().map(text).collect();
    observer_deliver::truncate_chars(&list.join(", "), LIST_MAX)
}

/// [`crate::functions::send::inject`] for a notice about `binding` to its
/// owner. An archived conversation does not get it, because it would start a
/// turn; when the binding is gone, what waited on it ends instead.
pub async fn inject_notice(
    deps: &Deps,
    binding: &Binding,
    message: AgentMessage,
    entry_id: &str,
) -> Result<(), HarnessError> {
    let session_id = binding.owner.session_id.as_str();
    if is_archived(deps, session_id).await {
        tracing::info!(
            session_id,
            entry_id,
            "observer notice not sent: the conversation is archived"
        );
        crate::child_report::close_parked(deps, session_id, std::slice::from_ref(binding)).await;
        return Ok(());
    }
    let origin = json!({ "notification": true, "binding": binding.id });
    crate::functions::send::inject(deps, session_id, message, Some(entry_id), Some(&origin))
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests;
