use super::*;
use crate::bindings::{Binding, parks_turn};
use crate::functions::ext_turn::ExtTurnRecord;
use crate::session_status::AWAITING_ANSWER_REASON;
use crate::types::turn::{TurnRecord, TurnStatus};

const FINISHED_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// Kept on the existing per-engine turn summary, including during boot.
/// No result, error text, prompt or transcript.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct End {
    turn_id: String,
    started: i64,
    ended: i64,
    failed: bool,
    entry_id: Option<String>,
    fired: Vec<String>,
}

impl End {
    pub(crate) fn native(r: &TurnRecord) -> Option<Self> {
        // Dismissal clears ask_step to release the session status. The step
        // that ended on the card still has its decision marker.
        if r.depth != 0
            || r.parent.is_some()
            || r.display_parent_session_id.is_some()
            || r.continues
            || r.owes_completion
            || r.ask_step == Some(r.step)
            || (r.status == TurnStatus::Completed && r.ask_seen_step == Some(r.step))
        {
            return None;
        }
        let entry_id = match r.status {
            TurnStatus::Completed => crate::ids::assistant_entry_id(&r.turn_id, r.step),
            TurnStatus::Failed => format!("e_{}_error", r.turn_id),
            _ => return None,
        };
        Some(Self {
            turn_id: r.turn_id.clone(),
            started: r.created_at,
            ended: r.updated_at,
            failed: r.status == TurnStatus::Failed,
            entry_id: Some(entry_id),
            fired: r.fired_observers.clone(),
        })
    }

    pub(crate) fn foreign(r: &ExtTurnRecord) -> Option<Self> {
        if r.parent_session_id.is_some()
            || !matches!(r.status, TurnStatus::Failed | TurnStatus::Completed)
        {
            return None;
        }
        Some(Self {
            turn_id: r.turn_id.clone(),
            started: r.started_at,
            ended: r.ended_at.or(r.last_report_at).unwrap_or(r.started_at),
            failed: r.status == TurnStatus::Failed,
            // The worker owns the transcript. A refused message is the
            // only entry we can locate without reading it.
            entry_id: r.undelivered_entry_id.clone(),
            fired: Vec::new(),
        })
    }
}

fn hidden(s: &SessionSummary) -> bool {
    !projects::is_root(s)
        || s.kind.as_deref().is_some_and(|kind| kind != "user")
        || s.metadata.as_ref().is_some_and(|m| {
            m.contains_key("spawned_by")
                || m.get("archived_at").is_some_and(Value::is_number)
                || m.get("settled").and_then(|v| v["at"].as_i64()).is_some()
        })
        || matches!(
            s.status_reason.as_deref(),
            Some("stopped" | AWAITING_ANSWER_REASON)
        )
}

impl View {
    /// Return the next time the answer can change without a write.
    pub(super) fn outcomes(
        &mut self,
        sessions: &Sessions,
        turns: HashMap<String, Option<End>>,
        bindings: &[Binding],
        now: i64,
    ) -> Option<i64> {
        let mut next = None;
        for session in sessions
            .values()
            .filter(|s| s.status.as_deref() == Some("working"))
        {
            let mut current = session;
            while self.waiting.insert(current.session_id.clone()) {
                let Some(parent) = current
                    .meta_str("parent_session_id")
                    .and_then(|id| sessions.get(id))
                else {
                    break;
                };
                current = parent;
            }
        }
        for binding in bindings {
            let id = &binding.owner.session_id;
            let end = turns.get(id).and_then(Option::as_ref);
            if parks_turn(
                binding,
                end.map_or(0, |t| t.started),
                end.map_or(&[], |t| t.fired.as_slice()),
            ) {
                self.waiting.insert(id.clone());
            }
        }
        for (id, session) in sessions {
            if hidden(session) || self.waiting.contains(id) {
                continue;
            }
            let failed = match session.status.as_deref() {
                Some("error") => true,
                Some("done") => false,
                _ => continue,
            };
            let (turn_id, since, entry) = match turns.get(id) {
                Some(Some(end)) if end.failed == failed => (
                    end.turn_id.clone(),
                    session
                        .status_since
                        .filter(|at| *at >= end.started)
                        .unwrap_or(end.ended),
                    end.entry_id.clone(),
                ),
                // A classified session failure can outlive its record.
                None if self.turns_known
                    && failed
                    && session
                        .status_failure
                        .as_ref()
                        .and_then(|f| f["code"].as_str())
                        .is_some_and(|code| !code.is_empty()) =>
                {
                    let Some(at) = session.status_since else {
                        continue;
                    };
                    (format!("failure_{at}"), at, None)
                }
                _ => continue,
            };
            let kind = if failed {
                Kind::FailedChat
            } else {
                let due = since.saturating_add(FINISHED_MS);
                if due <= now {
                    continue;
                }
                next = Some(next.map_or(due, |old: i64| old.min(due)));
                Kind::FinishedChat
            };
            let key = format!("ny_t_{}_{id}.{turn_id}", id.len());
            let mut row = ChatItem::new(session, key, kind, since);
            row.at.entry_id = entry;
            self.items.push(row);
        }
        next
    }
}
