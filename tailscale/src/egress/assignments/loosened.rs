//! Changes that loosen a worker's routing, raised as `tailscale::egress::on-assignment-changed`:
//! an assignment removed (its traffic leaves straight from the host again), `on_down` set to
//! `direct` (it leaves straight from the host while its route is down), or `allow_direct` grown
//! (it reaches one more destination straight from the host); and `unknown_previous`, when the
//! file a write replaced could not be read, so what changed since cannot be told.
//!
//! They are found where every change lands, in the launcher's file: each write is held against
//! the file it replaces, so a change made through `configuration::set` or while this worker was
//! stopped counts as much as one made through `assignments::set` or `::remove`. Those two note
//! their caller once the change is stored, with the assignment it leaves ([`Callers`]); an event
//! takes a caller only for that exact change. A change that came another way has none.
//!
//! An event goes out only while something observes it. Until then it waits, up to [`QUEUE`] of
//! them, the oldest dropped first, and goes out on the first pass that finds an observer: a
//! change made while this worker was stopped is found on its first write, often before any
//! observer has registered again. Each carries an `event_id`, the same for the same change
//! written at the same time, for a subscriber to drop one it has seen.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::file::{AssignmentsFile, FileAssignment};
use super::{Assignment, WhenDown};
use crate::egress::proxy::Target;

/// How many events wait for an observer at most.
pub const QUEUE: usize = 64;

/// How long a noted caller waits for its change to be written.
const NOTE_TTL: Duration = Duration::from_secs(60);

/// How a worker's routing was loosened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Loosening {
    /// Its assignment was removed: its traffic leaves straight from the host.
    Removed,
    /// Its `on_down` became `direct`: while its route is down, its traffic leaves straight from
    /// the host.
    OnDownDirect,
    /// Its `allow_direct` gained an entry: it reaches one more destination straight from the
    /// host.
    AllowDirectAdded,
    /// The file this write replaced could not be read: any worker's routing may have been
    /// loosened since, and nothing tells which. `worker`, `before` and `after` are null.
    UnknownPrevious,
}

/// The payload of `tailscale::egress::on-assignment-changed`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AssignmentChanged {
    /// The same for the same change written at the same time: a subscriber that sees one again
    /// drops it.
    pub event_id: String,
    /// The worker whose routing was loosened; null for `unknown_previous`.
    pub worker: Option<String>,
    /// How: `removed`, `on_down_direct`, `allow_direct_added` or `unknown_previous`.
    pub change: Loosening,
    /// Its assignment before.
    pub before: Option<Assignment>,
    /// Its assignment after; null once removed.
    pub after: Option<Assignment>,
    /// The worker that called `assignments::set` or `::remove` for exactly this change, as the
    /// engine named it; null when the change came another way (`configuration::set`, a change
    /// while this worker was stopped), the engine did not say, or the file was written before
    /// the call had noted it.
    pub caller: Option<String>,
    /// Unix seconds when this worker wrote the change into the launcher's file.
    pub at: u64,
}

impl AssignmentChanged {
    fn new(
        worker: Option<String>,
        change: Loosening,
        before: Option<Assignment>,
        after: Option<Assignment>,
        caller: Option<String>,
        at: u64,
    ) -> Self {
        let mut hash = Sha256::new();
        let key = serde_json::json!([worker, change, before, after, at]);
        hash.update(key.to_string().as_bytes());
        let event_id = hash
            .finalize()
            .iter()
            .take(16)
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self {
            event_id,
            worker,
            change,
            before,
            after,
            caller,
            at,
        }
    }
}

/// Raises `tailscale::egress::on-assignment-changed`; answers whether it went out (something
/// observes it).
pub type Emit = Arc<dyn Fn(AssignmentChanged) -> bool + Send + Sync>;

/// A caller noted for a change: who, the assignment the change leaves (`None`: removed), when.
type Note = (Option<String>, Option<Assignment>, Instant);

/// The callers of `assignments::set` and `::remove`, by worker, each with the assignment its
/// change leaves, until a write of the launcher's file finds that change.
#[derive(Default, Clone)]
pub struct Callers(Arc<Mutex<HashMap<String, Note>>>);

impl Callers {
    /// Notes that `caller` changed `worker`'s assignment to `after` (`None`: removed). Called
    /// once the change is stored.
    pub fn note(&self, worker: &str, caller: Option<String>, after: Option<Assignment>) {
        self.0
            .lock()
            .unwrap()
            .insert(worker.to_string(), (caller, after, Instant::now()));
    }

    /// The caller noted for `worker`'s change to exactly `after`, spent; `None` for another.
    fn take(&self, worker: &str, after: Option<&Assignment>) -> Option<String> {
        let mut notes = self.0.lock().unwrap();
        notes.retain(|_, (_, _, at)| at.elapsed() < NOTE_TTL);
        if notes.get(worker)?.1.as_ref() != after {
            return None;
        }
        notes.remove(worker)?.0
    }
}

fn assignment(entry: &FileAssignment) -> Assignment {
    Assignment {
        route: entry.route.clone(),
        on_down: entry.on_down,
        allow_direct: entry.allow_direct.clone(),
    }
}

/// Every loosening from `before` to `after`, in worker order, one per kind.
pub fn find(before: &AssignmentsFile, after: &AssignmentsFile) -> Vec<(String, Loosening)> {
    let mut found = Vec::new();
    for (worker, was) in &before.assignments {
        let Some(now) = after.assignments.get(worker) else {
            found.push((worker.clone(), Loosening::Removed));
            continue;
        };
        if now.on_down == WhenDown::Direct && was.on_down != WhenDown::Direct {
            found.push((worker.clone(), Loosening::OnDownDirect));
        }
        let had = |entry: &str| {
            let Ok(entry) = Target::parse(entry) else {
                return was.allow_direct.iter().any(|e| e == entry);
            };
            was.allow_direct
                .iter()
                .filter_map(|e| Target::parse(e).ok())
                .any(|e| e.same(&entry))
        };
        if now.allow_direct.iter().any(|entry| !had(entry)) {
            found.push((worker.clone(), Loosening::AllowDirectAdded));
        }
    }
    found
}

/// The events for every loosening from `before` to `after`, written at `at`, each with the
/// caller noted for exactly that change; with `before` unknown, one `unknown_previous`.
pub fn events(
    before: Option<&AssignmentsFile>,
    after: &AssignmentsFile,
    at: u64,
    callers: &Callers,
) -> Vec<AssignmentChanged> {
    let Some(before) = before else {
        return vec![AssignmentChanged::new(
            None,
            Loosening::UnknownPrevious,
            None,
            None,
            None,
            at,
        )];
    };
    let mut taken: HashMap<String, Option<String>> = HashMap::new();
    find(before, after)
        .into_iter()
        .map(|(worker, change)| {
            let now = after.assignments.get(&worker).map(assignment);
            let caller = taken
                .entry(worker.clone())
                .or_insert_with(|| callers.take(&worker, now.as_ref()))
                .clone();
            tracing::info!(worker, ?change, caller, "egress routing loosened");
            AssignmentChanged::new(
                Some(worker.clone()),
                change,
                before.assignments.get(&worker).map(assignment),
                now,
                caller,
                at,
            )
        })
        .collect()
}

/// Raises the events through an emitter, holding those nothing observes yet.
#[derive(Default)]
pub struct Raiser {
    emit: Option<Emit>,
    waiting: Mutex<VecDeque<AssignmentChanged>>,
}

impl Raiser {
    pub fn new(emit: Emit) -> Self {
        Self {
            emit: Some(emit),
            waiting: Mutex::default(),
        }
    }

    /// Queues `events` behind those waiting, dropping the oldest past [`QUEUE`], and sends what
    /// it can.
    pub fn raise(&self, events: Vec<AssignmentChanged>) {
        if self.emit.is_none() {
            return;
        }
        {
            let mut waiting = self.waiting.lock().unwrap();
            for event in events {
                if waiting.len() == QUEUE {
                    let dropped = waiting.pop_front();
                    tracing::warn!(
                        event_id = dropped.map(|e| e.event_id),
                        "an egress loosening event was dropped: nothing observed it and {QUEUE} more wait"
                    );
                }
                waiting.push_back(event);
            }
        }
        self.flush();
    }

    /// Sends the waiting events in order, while something observes them.
    pub fn flush(&self) {
        let Some(emit) = &self.emit else {
            return;
        };
        let mut waiting = self.waiting.lock().unwrap();
        while let Some(event) = waiting.front() {
            if !emit(event.clone()) {
                break;
            }
            waiting.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn file(entries: &[(&str, WhenDown, &[&str])]) -> AssignmentsFile {
        AssignmentsFile {
            state_root: PathBuf::from("/state"),
            assignments: entries
                .iter()
                .map(|(worker, on_down, allow)| {
                    let entry = FileAssignment {
                        route: "home".into(),
                        on_down: *on_down,
                        allow_direct: allow.iter().map(|a| a.to_string()).collect(),
                        error: None,
                        error_kind: None,
                    };
                    (worker.to_string(), entry)
                })
                .collect(),
            ..AssignmentsFile::default()
        }
    }

    #[test]
    fn removals_direct_on_down_and_new_allowances_loosen_and_nothing_else_does() {
        let before = file(&[
            ("gone", WhenDown::Fail, &[]),
            ("opened", WhenDown::Fail, &["db:5432"]),
            ("allowed", WhenDown::Fail, &["db:5432"]),
            ("tightened", WhenDown::Direct, &["db:5432", "10.0.0.5:22"]),
            ("respelled", WhenDown::Fail, &["db:5432"]),
        ]);
        let after = file(&[
            ("opened", WhenDown::Direct, &["db:5432"]),
            ("allowed", WhenDown::Fail, &["db:5432", "cache:6379"]),
            ("tightened", WhenDown::Fail, &["db:5432"]),
            ("respelled", WhenDown::Fail, &["DB.:5432"]),
            ("new", WhenDown::Direct, &["x:1"]),
        ]);
        assert_eq!(
            find(&before, &after),
            vec![
                ("allowed".to_string(), Loosening::AllowDirectAdded),
                ("gone".to_string(), Loosening::Removed),
                ("opened".to_string(), Loosening::OnDownDirect),
            ]
        );
    }

    fn scraper(on_down: WhenDown, allow: &[&str]) -> Assignment {
        Assignment {
            route: "home".into(),
            on_down,
            allow_direct: allow.iter().map(|a| a.to_string()).collect(),
        }
    }

    #[test]
    fn each_event_carries_before_after_and_the_caller_noted_for_exactly_that_change() {
        let before = file(&[
            ("scraper", WhenDown::Fail, &[]),
            ("mailer", WhenDown::Fail, &[]),
        ]);
        let after = file(&[("scraper", WhenDown::Direct, &["db:5432"])]);
        let callers = Callers::default();
        callers.note(
            "scraper",
            Some("ops".into()),
            Some(scraper(WhenDown::Direct, &["db:5432"])),
        );
        // A caller noted for another change of mailer's: not this removal's.
        callers.note(
            "mailer",
            Some("ops".into()),
            Some(scraper(WhenDown::Fail, &[])),
        );
        let seen = events(Some(&before), &after, 99, &callers);
        let summary: Vec<(Option<&str>, Loosening, Option<&str>)> = seen
            .iter()
            .map(|e| (e.worker.as_deref(), e.change, e.caller.as_deref()))
            .collect();
        assert_eq!(
            summary,
            [
                (Some("mailer"), Loosening::Removed, None),
                (Some("scraper"), Loosening::OnDownDirect, Some("ops")),
                (Some("scraper"), Loosening::AllowDirectAdded, Some("ops")),
            ]
        );
        assert_eq!(seen[0].after, None);
        assert_eq!(seen[1].before.as_ref().unwrap().on_down, WhenDown::Fail);
        assert_eq!(seen[1].after.as_ref().unwrap().allow_direct, ["db:5432"]);
        assert!(seen.iter().all(|e| e.at == 99));
        let notes = callers.0.lock().unwrap();
        assert!(!notes.contains_key("scraper"), "spent");
        assert!(notes.contains_key("mailer"), "kept for its own change");
    }

    #[test]
    fn the_same_change_written_at_the_same_time_has_the_same_id() {
        let before = file(&[("scraper", WhenDown::Fail, &[])]);
        let after = file(&[]);
        let id = |at| {
            events(Some(&before), &after, at, &Callers::default())[0]
                .event_id
                .clone()
        };
        assert_eq!(id(1), id(1));
        assert_ne!(id(1), id(2));
        assert_eq!(id(1).len(), 32);
        let unknown = events(None, &after, 1, &Callers::default());
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].change, Loosening::UnknownPrevious);
        assert_eq!(unknown[0].worker, None);
    }

    #[test]
    fn events_wait_for_an_observer_and_go_out_in_order() {
        let observed = Arc::new(Mutex::new(false));
        let sent: Arc<Mutex<Vec<String>>> = Arc::default();
        let emit: Emit = {
            let (observed, sent) = (observed.clone(), sent.clone());
            Arc::new(move |event: AssignmentChanged| {
                if !*observed.lock().unwrap() {
                    return false;
                }
                sent.lock().unwrap().push(event.event_id);
                true
            })
        };
        let raiser = Raiser::new(emit);
        let before = file(&[("scraper", WhenDown::Fail, &[])]);
        let after = file(&[]);
        let batch = |at| events(Some(&before), &after, at, &Callers::default());
        for at in 0..(QUEUE as u64 + 2) {
            raiser.raise(batch(at));
        }
        assert!(sent.lock().unwrap().is_empty(), "nothing observes yet");
        *observed.lock().unwrap() = true;
        raiser.flush();
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), QUEUE, "the oldest two were dropped");
        assert_eq!(sent[0], batch(2)[0].event_id);
    }
}
