//! What the gate knows of each call it holds, kept in its own memory: the
//! digest of the arguments it intercepted, the excerpt and the one-line
//! summary a person reads. The pending record in the state worker carries
//! the same, but anything that can call `state::set` can rewrite that record;
//! this copy is the gate's own.
//!
//! A receipt is issued only from this copy, and only while the stored record
//! still agrees with it ([`HeldCalls::agrees`]): a record rewritten to other
//! arguments or another function issues none. The inbox
//! (`approval::list-pending`, `approval::get-pending`) shows the excerpt and
//! summary from this copy and says whether it had one (`held_by_gate`), so
//! what a person reads is what the receipt vouches for. A gate that
//! restarted has no copy: such a call can be denied, or released without a
//! receipt, never released with one.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::types::{PendingApprovalRecord, PendingKind};

/// The gate's own copy of one held call.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub turn_id: String,
    pub function_id: String,
    pub namespace: Option<String>,
    pub implicit_namespace: Option<String>,
    pub arguments_digest: String,
    pub arguments_excerpt: Value,
    pub summary: Option<String>,
}

impl Held {
    /// The copy of a `function` record the gate just wrote.
    pub fn of(record: &PendingApprovalRecord) -> Option<Self> {
        if record.kind != PendingKind::Function {
            return None;
        }
        Some(Self {
            turn_id: record.turn_id.clone(),
            function_id: record.function_id.clone(),
            namespace: record.namespace.clone(),
            implicit_namespace: record.implicit_namespace.clone(),
            arguments_digest: record.arguments_digest.clone()?,
            arguments_excerpt: record.arguments_excerpt.clone(),
            summary: record.summary.clone(),
        })
    }
}

/// The held calls, keyed `<session_id>/<function_call_id>`, shared by every
/// handler of this worker.
#[derive(Debug, Clone, Default)]
pub struct HeldCalls(Arc<Mutex<HashMap<String, Held>>>);

fn key(session_id: &str, function_call_id: &str) -> String {
    format!("{session_id}/{function_call_id}")
}

impl HeldCalls {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Held>> {
        // A panic while holding the lock leaves only a map of copies: go on.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keep the copy of a `function` record the gate wrote.
    pub fn keep(&self, record: &PendingApprovalRecord) {
        if let Some(held) = Held::of(record) {
            self.lock()
                .insert(key(&record.session_id, &record.function_call_id), held);
        }
    }

    pub fn get(&self, session_id: &str, function_call_id: &str) -> Option<Held> {
        self.lock().get(&key(session_id, function_call_id)).cloned()
    }

    /// The copy, when `record` (read from the state worker) still agrees with
    /// it: the same turn, function, namespace and digest.
    pub fn agrees(&self, record: &PendingApprovalRecord) -> Option<Held> {
        let held = self.get(&record.session_id, &record.function_call_id)?;
        (record.kind == PendingKind::Function
            && held.turn_id == record.turn_id
            && held.function_id == record.function_id
            && held.namespace == record.namespace
            && Some(&held.arguments_digest) == record.arguments_digest.as_ref())
        .then_some(held)
    }

    pub fn forget(&self, session_id: &str, function_call_id: &str) {
        self.lock().remove(&key(session_id, function_call_id));
    }

    /// Forget every copy of `session_id` that `predicate` selects. Returns
    /// how many.
    pub fn purge(&self, predicate: impl Fn(&str, &Held) -> bool) -> usize {
        let mut held = self.lock();
        let before = held.len();
        held.retain(|key, copy| {
            let session = key.split('/').next().unwrap_or_default();
            !predicate(session, copy)
        });
        before - held.len()
    }

    /// `record` as the inbox shows it: for a `function` record the gate
    /// still holds (and that agrees with its copy), the excerpt and summary
    /// from the copy and `held_by_gate: true`; for any other `function`
    /// record, `held_by_gate: false`. A stored `held_by_gate` is never read.
    pub fn shown(&self, mut record: PendingApprovalRecord) -> PendingApprovalRecord {
        if record.kind != PendingKind::Function {
            return record;
        }
        match self.agrees(&record) {
            Some(held) => {
                record.arguments_excerpt = held.arguments_excerpt;
                record.summary = held.summary;
                record.held_by_gate = Some(true);
            }
            None => record.held_by_gate = Some(false),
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
