//! What waits in the queue of a chat that stands at its usage limit.
//!
//! While the chat waits, its queue is held for the limit ([`HeldFor::Limit`]),
//! so nothing of it is started into the same limit. An answer that gets
//! through lets it go. When the wait ends any other way, it stays held as
//! after a Stop, and the person says when it goes on.
//!
//! The record is always written first and the queue follows. Whoever holds a
//! message looks at the record once more afterwards, so of a press and a
//! message that come together, one sees the other.
//!
//! What a send calls here hands out its own box, as in [`crate::held_queue`].

use std::collections::BTreeSet;

use futures_util::future::BoxFuture;

use super::{Wait, WaitState, control, store};
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::held_queue::{self, HeldFor};

/// A turn ended and left the chat's record as `wait`. `got_through`: with an
/// answer. Says whether the chat waits.
pub(super) async fn after_turn(
    deps: &Deps,
    session_id: &str,
    wait: Option<&Wait>,
    got_through: bool,
) -> bool {
    match wait.map(|wait| wait.shown.state) {
        Some(WaitState::Waiting) => return hold(deps, session_id).await,
        // As long as it waited nothing was to run into the limit, and nothing
        // is now.
        Some(WaitState::GaveUp) => {
            hold(deps, session_id).await;
        }
        None if got_through => {
            let released = held_queue::release_after_limit(deps, session_id).await;
            warn(session_id, released);
        }
        _ => pause(deps, session_id).await,
    }
    false
}

/// Hold what waits behind the limit. Says whether the chat still waits; else
/// what is held stays paused.
pub(crate) async fn hold(deps: &Deps, session_id: &str) -> bool {
    warn(
        session_id,
        held_queue::hold_for_limit(deps, session_id).await,
    );
    let waits = still_waits(deps, session_id).await;
    if !waits {
        pause(deps, session_id).await;
    }
    waits
}

/// The wait is over and the chat did not carry on: what waited for it goes on
/// only when the person says so.
pub(crate) async fn pause(deps: &Deps, session_id: &str) {
    warn(
        session_id,
        held_queue::keep_after_limit(deps, session_id).await,
    );
}

/// For who just held a message for the limit. Unreadable counts as yes: the
/// message stays where it is.
pub(crate) fn still_waits<'a>(deps: &'a Deps, session_id: &'a str) -> BoxFuture<'a, bool> {
    Box::pin(async move {
        match store::get(deps, session_id).await {
            Ok(wait) => wait.is_some_and(|wait| wait.shown.state == WaitState::Waiting),
            Err(error) => {
                tracing::warn!(session_id, %error, "could not read whether a chat still waits for its usage limit");
                true
            }
        }
    })
}

/// Whether the chat has waited since its failed turn `turn_id`: what no person
/// sent waits along then.
pub(crate) fn waits_since<'a>(
    deps: &'a Deps,
    session_id: &'a str,
    turn_id: &'a str,
) -> BoxFuture<'a, Result<bool, HarnessError>> {
    Box::pin(async move {
        let waiting = control::waiting(deps, session_id, turn_id).await?;
        Ok(waiting.is_some())
    })
}

/// Pause what a harness that went down left held for a limit nobody waits for.
pub(super) async fn recover(deps: &Deps) -> Result<(), HarnessError> {
    let timeout = deps.cfg().await.session_timeout_ms;
    let mut held: BTreeSet<String> = crate::state::list_all_queued(&deps.iii, timeout)
        .await?
        .into_iter()
        .filter(|row| row.held && row.held_for == Some(HeldFor::Limit))
        .map(|row| row.session_id)
        .collect();
    if held.is_empty() {
        return Ok(());
    }
    // After the queue: a chat that began to wait since is among them.
    for wait in store::all(deps).await? {
        if wait.shown.state == WaitState::Waiting {
            held.remove(&wait.shown.session_id);
        }
    }
    for session_id in held {
        pause(deps, &session_id).await;
    }
    Ok(())
}

fn warn(session_id: &str, done: Result<(), HarnessError>) {
    if let Err(error) = done {
        tracing::warn!(session_id, %error, "could not hold or release what waits for a usage limit");
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
