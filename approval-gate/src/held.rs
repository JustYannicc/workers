//! What the gate knows of each call it holds, kept in its own memory: the
//! call's arguments as it intercepted them, their digest, the excerpt and the
//! one-line summary a person reads, and which worker put the call in the
//! inbox. The pending record in the state worker carries the excerpt and the
//! summary too, but anything that can call `state::set` can rewrite that
//! record; this copy is the gate's own. The digest and the whole arguments
//! are never stored or sent anywhere else: a digest of short arguments (a
//! PIN) can be guessed from it.
//!
//! A receipt is issued only from this copy, and only while the stored record
//! still agrees with it ([`HeldCalls::agrees`]): a record rewritten to another
//! turn, function or namespace issues none, and a released call whose
//! arguments differ from the copy's finds no receipt for them. The inbox
//! (`approval::list-pending`, `approval::get-pending`) shows the excerpt,
//! summary, `arguments_complete` and `held_by` from this copy and says whether
//! it had one (`held_by_gate`), so what a person reads is what the receipt
//! vouches for. A gate that restarted has no copy: such a call can be denied,
//! or released without a receipt, never released with one.
//!
//! The copies are bounded: one older than [`HELD_MAX_AGE_MS`] is dropped,
//! and past [`HELD_LIMIT`] copies the oldest goes. A call whose copy was
//! dropped is like one held before a restart.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::types::{PendingApprovalRecord, PendingKind, now_ms};

/// The worker whose holds get a copy: the harness, whose pre-call hook
/// delivers `approval::gate`. A hold any other caller makes gets none.
pub const HOLDER: &str = "harness";

/// How many held calls the gate keeps a copy of at most.
pub const HELD_LIMIT: usize = 10_000;

/// How long the gate keeps a copy: a day after the call was held.
pub const HELD_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

/// The gate's own copy of one held call.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub turn_id: String,
    pub function_id: String,
    pub namespace: Option<String>,
    pub implicit_namespace: Option<String>,
    /// The arguments as the gate intercepted them, whole.
    pub arguments: Value,
    /// [`crate::receipts::arguments_digest`] of `arguments`.
    pub arguments_digest: String,
    pub arguments_excerpt: Value,
    pub arguments_complete: Option<bool>,
    pub summary: Option<String>,
    pub held_by: Option<String>,
    pub pending_at: i64,
}

impl Held {
    /// The copy of a `function` record the gate just wrote for a call with
    /// these `arguments`.
    pub fn of(record: &PendingApprovalRecord, arguments: &Value) -> Option<Self> {
        if record.kind != PendingKind::Function {
            return None;
        }
        Some(Self {
            turn_id: record.turn_id.clone(),
            function_id: record.function_id.clone(),
            namespace: record.namespace.clone(),
            implicit_namespace: record.implicit_namespace.clone(),
            arguments: arguments.clone(),
            arguments_digest: crate::receipts::arguments_digest(arguments),
            arguments_excerpt: record.arguments_excerpt.clone(),
            arguments_complete: record.arguments_complete,
            summary: record.summary.clone(),
            held_by: record.held_by.clone(),
            pending_at: record.pending_at,
        })
    }
}

/// The held calls, keyed `<session_id>/<function_call_id>`, shared by every
/// handler of this worker.
#[derive(Debug, Clone, Default)]
pub struct HeldCalls(Arc<Mutex<HashMap<String, Held>>>, Marks);

/// The calls this gate process marked approved, by key: the turn, function
/// and namespace it marked, and when. The stored record's `approved` flag
/// can be written by anyone who writes the state worker; only a mark this
/// process set lets a redelivered call through (see `approval::gate`). Kept
/// apart from the copies, so an allow of a call the gate holds no copy of
/// (it restarted since) still releases it.
#[derive(Debug, Clone, Default)]
struct Marks(Arc<Mutex<HashMap<String, Mark>>>);

#[derive(Debug, Clone, PartialEq)]
struct Mark {
    turn_id: String,
    function_id: String,
    namespace: Option<String>,
    at: i64,
}

fn key(session_id: &str, function_call_id: &str) -> String {
    format!("{session_id}/{function_call_id}")
}

impl HeldCalls {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Held>> {
        // A panic while holding the lock leaves only a map of copies: go on.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keep the copy of a `function` record the gate wrote for a call with
    /// these `arguments`, dropping copies past their age and, past the limit,
    /// the oldest. A copy already kept for the same call stays: the first
    /// hold wins here as it does in the state worker, so a second
    /// `approval::gate` call for the same id cannot replace what a person
    /// reads.
    pub fn keep(&self, record: &PendingApprovalRecord, arguments: &Value) {
        let Some(held) = Held::of(record, arguments) else {
            return;
        };
        let mut copies = self.lock();
        let now = now_ms();
        copies.retain(|_, copy| now.saturating_sub(copy.pending_at) < HELD_MAX_AGE_MS);
        let key = key(&record.session_id, &record.function_call_id);
        if copies.contains_key(&key) {
            return;
        }
        while copies.len() >= HELD_LIMIT {
            let Some(oldest) = copies
                .iter()
                .min_by_key(|(_, copy)| copy.pending_at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            copies.remove(&oldest);
        }
        copies.insert(key, held);
    }

    /// The copy, unless it is past its age.
    pub fn get(&self, session_id: &str, function_call_id: &str) -> Option<Held> {
        let now = now_ms();
        self.lock()
            .get(&key(session_id, function_call_id))
            .filter(|copy| now.saturating_sub(copy.pending_at) < HELD_MAX_AGE_MS)
            .cloned()
    }

    /// The copy, when `record` (read from the state worker) still agrees with
    /// it: the same turn, function and namespace.
    pub fn agrees(&self, record: &PendingApprovalRecord) -> Option<Held> {
        let held = self.get(&record.session_id, &record.function_call_id)?;
        (record.kind == PendingKind::Function
            && held.turn_id == record.turn_id
            && held.function_id == record.function_id
            && held.namespace == record.namespace
            && held.implicit_namespace == record.implicit_namespace)
            .then_some(held)
    }

    /// Whether the gate holds a copy under this key of a different call: another
    /// turn, function, namespace or arguments than `call` in `turn_id`.
    pub fn holds_other_than(
        &self,
        session_id: &str,
        turn_id: &str,
        call: &crate::types::HookCall,
    ) -> bool {
        self.get(session_id, &call.id).is_some_and(|held| {
            held.turn_id != turn_id
                || held.function_id != call.function_id
                || held.namespace != call.namespace
                || held.implicit_namespace != call.implicit_namespace
                || held.arguments_digest != crate::receipts::arguments_digest(&call.arguments)
        })
    }

    pub fn forget(&self, session_id: &str, function_call_id: &str) {
        self.lock().remove(&key(session_id, function_call_id));
        self.unmark(session_id, function_call_id);
    }

    fn marks(&self) -> MutexGuard<'_, HashMap<String, Mark>> {
        self.1.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Note that this process marked `record` approved (a person's allow),
    /// bounded as the copies are.
    pub fn mark(&self, record: &PendingApprovalRecord) {
        let mut marks = self.marks();
        let now = now_ms();
        marks.retain(|_, mark| now.saturating_sub(mark.at) < HELD_MAX_AGE_MS);
        while marks.len() >= HELD_LIMIT {
            let Some(oldest) = marks
                .iter()
                .min_by_key(|(_, mark)| mark.at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            marks.remove(&oldest);
        }
        marks.insert(
            key(&record.session_id, &record.function_call_id),
            Mark {
                turn_id: record.turn_id.clone(),
                function_id: record.function_id.clone(),
                namespace: record.namespace.clone(),
                at: now,
            },
        );
    }

    pub fn unmark(&self, session_id: &str, function_call_id: &str) {
        self.marks().remove(&key(session_id, function_call_id));
    }

    /// Whether this process marked approved the call under this key in
    /// `turn_id` for `function_id`, whatever namespace a later hook reports.
    pub fn marked_call(
        &self,
        session_id: &str,
        function_call_id: &str,
        turn_id: &str,
        function_id: &str,
    ) -> bool {
        let now = now_ms();
        self.marks()
            .get(&key(session_id, function_call_id))
            .is_some_and(|mark| {
                now.saturating_sub(mark.at) < HELD_MAX_AGE_MS
                    && mark.turn_id == turn_id
                    && mark.function_id == function_id
            })
    }

    /// Whether this process marked this very call approved: the same key,
    /// turn, function and namespace.
    pub fn marked(&self, session_id: &str, turn_id: &str, call: &crate::types::HookCall) -> bool {
        let now = now_ms();
        self.marks()
            .get(&key(session_id, &call.id))
            .is_some_and(|mark| {
                now.saturating_sub(mark.at) < HELD_MAX_AGE_MS
                    && mark.turn_id == turn_id
                    && mark.function_id == call.function_id
                    && mark.namespace == call.namespace
            })
    }

    /// Forget every copy that `predicate` selects, given the copy's session.
    /// Returns how many.
    pub fn purge(&self, predicate: impl Fn(&str, &Held) -> bool) -> usize {
        let mut held = self.lock();
        let before = held.len();
        held.retain(|key, copy| {
            let session = key.split('/').next().unwrap_or_default();
            !predicate(session, copy)
        });
        before - held.len()
    }

    /// `record` as the inbox shows it. For a `function` record the gate
    /// still holds (and that agrees with its copy): the excerpt, summary,
    /// `arguments_complete` and `held_by` from the copy, `held_by_gate: true`
    /// and, when `whole`, the arguments whole with credential values hidden.
    /// For any other `function` record, `held_by_gate: false` and no
    /// arguments. A stored `held_by_gate` or `arguments` is never read.
    pub fn shown(&self, mut record: PendingApprovalRecord, whole: bool) -> PendingApprovalRecord {
        if record.kind != PendingKind::Function {
            // A record of another kind under the key of a call the gate holds
            // replaced what the gate wrote there: it is not the gate's.
            if self
                .get(&record.session_id, &record.function_call_id)
                .is_some()
            {
                record.held_by_gate = Some(false);
            }
            return record;
        }
        match self.agrees(&record) {
            Some(held) => {
                record.arguments_excerpt = held.arguments_excerpt;
                record.arguments_complete = held.arguments_complete;
                record.summary = held.summary;
                record.held_by = held.held_by;
                record.held_by_gate = Some(true);
                record.arguments = whole.then(|| crate::redact::redact_secrets(&held.arguments));
            }
            None => {
                record.held_by_gate = Some(false);
                record.arguments = None;
            }
        }
        record
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn record(call: &str, pending_at: i64) -> PendingApprovalRecord {
        serde_json::from_value(json!({
            "session_id": "s_1",
            "turn_id": "t_1",
            "function_call_id": call,
            "function_id": "mail::send",
            "kind": "function",
            "pending_at": pending_at,
        }))
        .unwrap()
    }

    #[test]
    fn a_copy_past_its_age_is_dropped_when_another_is_kept() {
        let held = HeldCalls::default();
        let now = now_ms();
        held.keep(&record("old", now - HELD_MAX_AGE_MS - 1), &json!({}));
        held.keep(&record("new", now), &json!({}));
        assert!(held.get("s_1", "old").is_none());
        assert!(held.get("s_1", "new").is_some());
    }

    #[test]
    fn a_record_of_another_kind_under_a_held_call_s_key_is_not_the_gate_s() {
        let held = HeldCalls::default();
        held.keep(&record("c_1", now_ms()), &json!({}));
        let mut replaced = record("c_1", now_ms());
        replaced.kind = PendingKind::FilesystemAccess;
        assert_eq!(held.shown(replaced, false).held_by_gate, Some(false));
        let mut elsewhere = record("c_2", now_ms());
        elsewhere.kind = PendingKind::FilesystemAccess;
        assert_eq!(held.shown(elsewhere, false).held_by_gate, None);
    }

    #[test]
    fn the_first_copy_of_a_call_stays() {
        let held = HeldCalls::default();
        let mut first = record("c_1", now_ms());
        first.held_by = Some("harness".into());
        held.keep(&first, &json!({ "to": "a" }));
        let mut second = first.clone();
        second.held_by = Some("some-worker".into());
        held.keep(&second, &json!({ "to": "b" }));
        let kept = held.get("s_1", "c_1").unwrap();
        assert_eq!(kept.held_by.as_deref(), Some("harness"));
        assert_eq!(kept.arguments, json!({ "to": "a" }));
    }

    #[test]
    fn past_the_limit_the_oldest_copy_goes() {
        let held = HeldCalls::default();
        let now = now_ms();
        let limit = i64::try_from(HELD_LIMIT).unwrap();
        for n in 0..limit {
            // Each held a millisecond after the one before, all within age.
            held.keep(&record(&format!("c_{n}"), now - limit + n), &json!({}));
        }
        assert_eq!(held.len(), HELD_LIMIT);
        held.keep(&record("c_new", now), &json!({}));
        assert_eq!(held.len(), HELD_LIMIT);
        assert!(held.get("s_1", "c_new").is_some());
        // The oldest copy is the one that went.
        assert!(held.get("s_1", "c_0").is_none());
    }

    #[test]
    fn the_inbox_shows_the_whole_arguments_only_from_the_copy_and_only_when_asked() {
        let held = HeldCalls::default();
        let mut stored = record("c_1", now_ms());
        stored.held_by = Some("harness".into());
        let arguments = json!({ "to": "a", "body": "x".repeat(300), "api_key": "sk_live_marker" });
        held.keep(&stored, &arguments);

        let mut forged = stored.clone();
        forged.held_by = Some("someone-else".into());
        let shown = held.shown(forged.clone(), false);
        assert_eq!(shown.held_by.as_deref(), Some("harness"));
        assert!(shown.arguments.is_none());

        let whole = held.shown(forged, true).arguments.unwrap();
        assert_eq!(whole["body"], json!("x".repeat(300)));
        assert_eq!(whole["api_key"], json!("<redacted>"));

        let mut other = stored;
        other.function_call_id = "c_2".into();
        let unheld = held.shown(other, true);
        assert_eq!(unheld.held_by_gate, Some(false));
        assert!(unheld.arguments.is_none());
    }
}
