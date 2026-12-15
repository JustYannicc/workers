//! Changes that loosen a worker's routing, raised as `tailscale::egress::on-assignment-changed`:
//! an assignment removed (its traffic leaves straight from the host again), `on_down` set to
//! `direct` (it leaves straight from the host while its route is down), or `allow_direct` grown
//! (it reaches one more destination straight from the host).
//!
//! They are found where every change lands, in the launcher's file: each write is held against
//! the file it replaces, so a change made through `configuration::set` or while this worker was
//! stopped counts as much as one made through `assignments::set` or `::remove`. Those two note
//! their caller first ([`Callers`]); a change that came another way has none.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use schemars::JsonSchema;
use serde::Serialize;

use super::file::{AssignmentsFile, FileAssignment};
use super::{Assignment, WhenDown};
use crate::egress::proxy::Target;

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
}

/// The payload of `tailscale::egress::on-assignment-changed`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AssignmentChanged {
    /// The worker whose routing was loosened.
    pub worker: String,
    /// How: `removed`, `on_down_direct` or `allow_direct_added`.
    pub change: Loosening,
    /// Its assignment before.
    pub before: Option<Assignment>,
    /// Its assignment after; null once removed.
    pub after: Option<Assignment>,
    /// The worker that called `assignments::set` or `::remove` for it, as the engine named it;
    /// null when the change came another way (`configuration::set`, a change while this worker
    /// was stopped) or the engine did not say.
    pub caller: Option<String>,
    /// Unix seconds when this worker wrote the change into the launcher's file.
    pub at: u64,
}

/// Raises `tailscale::egress::on-assignment-changed`.
pub type Emit = Arc<dyn Fn(AssignmentChanged) + Send + Sync>;

/// The callers of the latest `assignments::set` and `::remove`, by worker, until a write of the
/// launcher's file picks them up.
#[derive(Default, Clone)]
pub struct Callers(Arc<Mutex<HashMap<String, Option<String>>>>);

impl Callers {
    pub fn note(&self, worker: &str, caller: Option<String>) {
        self.0.lock().unwrap().insert(worker.to_string(), caller);
    }

    fn take(&self, worker: &str) -> Option<String> {
        self.0.lock().unwrap().remove(worker).flatten()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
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

/// Raises an event for every loosening from `before` to `after`, written at `at`, with the
/// callers noted for those workers; then forgets every note.
pub fn raise(
    before: &AssignmentsFile,
    after: &AssignmentsFile,
    at: u64,
    callers: &Callers,
    emit: &Emit,
) {
    let found = find(before, after);
    let mut taken: HashMap<String, Option<String>> = HashMap::new();
    for (worker, change) in found {
        let caller = taken
            .entry(worker.clone())
            .or_insert_with(|| callers.take(&worker))
            .clone();
        tracing::info!(worker, ?change, caller, "egress routing loosened");
        emit(AssignmentChanged {
            before: before.assignments.get(&worker).map(assignment),
            after: after.assignments.get(&worker).map(assignment),
            worker,
            change,
            caller,
            at,
        });
    }
    callers.clear();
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

    #[test]
    fn each_event_carries_before_after_and_the_noted_caller_once() {
        let before = file(&[
            ("scraper", WhenDown::Fail, &[]),
            ("mailer", WhenDown::Fail, &[]),
        ]);
        let after = file(&[("scraper", WhenDown::Direct, &["db:5432"])]);
        let callers = Callers::default();
        callers.note("scraper", Some("ops".into()));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let emit: Emit = Arc::new(move |event| sink.lock().unwrap().push(event));
        raise(&before, &after, 99, &callers, &emit);
        let seen = seen.lock().unwrap();
        let summary: Vec<(&str, Loosening, Option<&str>)> = seen
            .iter()
            .map(|e| (e.worker.as_str(), e.change, e.caller.as_deref()))
            .collect();
        assert_eq!(
            summary,
            [
                ("mailer", Loosening::Removed, None),
                ("scraper", Loosening::OnDownDirect, Some("ops")),
                ("scraper", Loosening::AllowDirectAdded, Some("ops")),
            ]
        );
        assert_eq!(seen[0].after, None);
        assert_eq!(seen[1].before.as_ref().unwrap().on_down, WhenDown::Fail);
        assert_eq!(seen[1].after.as_ref().unwrap().allow_direct, ["db:5432"]);
        assert!(seen.iter().all(|e| e.at == 99));
        assert!(callers.0.lock().unwrap().is_empty(), "notes are spent");
    }
}
