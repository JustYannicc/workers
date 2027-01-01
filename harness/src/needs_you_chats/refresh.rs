//! One revision per change, one event per window. Concurrent readers
//! share only work in flight. The next independent read checks the sources
//! again even when an event was lost.
use std::sync::{Mutex, MutexGuard, Weak};
use std::time::Duration;

use tokio::sync::OnceCell;
use tokio::time::Instant;

use super::*;
use crate::events::TurnEvents;

const WINDOW: Duration = Duration::from_millis(250);
const EXPIRY: &str = "needs-you-chats:expiry";

pub(crate) struct Clock {
    epoch: String,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    revision: u64,
    pending: Option<Instant>,
    pass: Weak<Pass>,
    expiry: Option<(u64, Option<i64>)>,
}

#[derive(Default)]
struct Pass {
    sessions: OnceCell<Option<Sessions>>,
    outcomes: OnceCell<View>,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            epoch: uuid::Uuid::new_v4().to_string(),
            state: Mutex::default(),
        }
    }
}

impl Clock {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stamp_at(&self, revision: u64) -> ChatsChanged {
        ChatsChanged {
            epoch: self.epoch.clone(),
            revision,
        }
    }

    #[cfg(test)]
    pub(crate) fn stamp(&self) -> ChatsChanged {
        self.stamp_at(self.state().revision)
    }

    fn read(&self) -> (ChatsChanged, Arc<Pass>) {
        let mut state = self.state();
        let pass = state.pass.upgrade().unwrap_or_else(|| {
            let pass = Arc::new(Pass::default());
            state.pass = Arc::downgrade(&pass);
            pass
        });
        (self.stamp_at(state.revision), pass)
    }

    /// The pending task reads the newest stamp when the window closes.
    /// An immediate event also covers everything pending before it.
    pub(crate) async fn signal(&self, events: &TurnEvents, immediate: bool) {
        let event = {
            let mut state = self.state();
            state.revision += 1;
            state.pass = Weak::new();
            if immediate || !events.observed(CHANGED) {
                state.pending = None;
                Some(self.stamp_at(state.revision))
            } else {
                if state.pending.is_some() {
                    return;
                }
                state.pending = Some(Instant::now() + WINDOW);
                None
            }
        };
        if let Some(event) = event {
            events.emit_chats(event).await;
        } else {
            let events = events.clone();
            tokio::spawn(async move {
                let event = loop {
                    let due = {
                        let mut state = events.chats.state();
                        let Some(due) = state.pending else { return };
                        if due <= Instant::now() {
                            state.pending = None;
                            break events.chats.stamp_at(state.revision);
                        }
                        due
                    };
                    tokio::time::sleep_until(due).await;
                };
                events.emit_chats(event).await;
            });
        }
    }

    fn expiry(&self, deps: &Deps, revision: u64, due: Option<i64>) {
        let mut state = self.state();
        if revision != state.revision
            || state.expiry.is_some_and(|(rev, old)| {
                rev == revision && old.is_some_and(|old| due.is_none_or(|new| old <= new))
            })
        {
            return;
        }
        // The check and replacement must be under the same lock.
        state.expiry = Some((revision, due));
        if let Some(due) = due {
            let events = deps.events.clone();
            deps.ask_timers.arm(EXPIRY, due, async move {
                events.chats_changed().await;
            });
        } else {
            deps.ask_timers.cancel(EXPIRY);
        }
    }
}

async fn sessions(deps: &Deps) -> Option<Sessions> {
    let rows = deps.session().await.list_summaries(None).await.ok()?;
    Some(
        rows.into_iter()
            .map(|s| (s.session_id.clone(), s))
            .collect(),
    )
}

async fn outcomes(deps: &Deps, sessions: Option<&Sessions>, revision: u64) -> View {
    let mut view = deps.needs_you.chat_cards(sessions);
    let Some(sessions) = sessions else {
        return view;
    };
    // A malformed binding might be the one keeping a turn parked.
    let Ok(bindings) = crate::state::list_values::<crate::bindings::Binding>(
        &deps.iii,
        crate::state::BINDING_SCOPE,
        deps.cfg().await.session_timeout_ms,
    )
    .await
    else {
        return view;
    };
    let (turns, complete) = conversations::chat_turns(&deps.iii);
    view.turns_known = complete;
    let due = view.outcomes(sessions, turns, &bindings, AgentMessage::now_ms());
    deps.events.chats.expiry(deps, revision, due);
    view
}

pub(super) async fn read(deps: &Deps, req: ChatsRequest) -> ChatsResponse {
    let (stamp, pass) = deps.events.chats.read();
    let turns = req.wants(Kind::FailedChat) || req.wants(Kind::FinishedChat);
    let sessions = if turns || req.wants(Kind::Question) || req.wants(Kind::Approval) {
        pass.sessions.get_or_init(|| sessions(deps)).await.as_ref()
    } else {
        None
    };
    let view = if turns {
        pass.outcomes
            .get_or_init(|| outcomes(deps, sessions, stamp.revision))
            .await
            .clone()
    } else {
        deps.needs_you.chat_cards(sessions)
    };
    view.answer(req, stamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_late_read_cannot_replace_an_earlier_deadline() {
        let deps = crate::functions::observe::tests::disconnected_deps();
        let clock = &deps.events.chats;
        let due = AgentMessage::now_ms() + 60_000;
        deps.events.emit_ready().await;
        deps.events.chats_changed().await;
        clock.expiry(&deps, 1, Some(due));
        clock.expiry(&deps, 0, Some(due + 100));
        clock.expiry(&deps, 1, Some(due + 50));
        clock.expiry(&deps, 0, None);
        assert_eq!(clock.state().expiry, Some((1, Some(due))));
        assert!(deps.ask_timers.is_armed(EXPIRY));
        deps.events.chats_changed().await;
        clock.expiry(&deps, 2, Some(due + 200));
        assert_eq!(clock.state().expiry, Some((2, Some(due + 200))));
        deps.ask_timers.cancel(EXPIRY);
    }
}
