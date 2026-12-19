//! Keeps the launcher's file in step with the settings, and restarts each worker whose way out
//! changed, so it starts again inside (or outside) its route.
//!
//! A restart is pending until `compose::restart` answers that it happened. Each worker's restart
//! runs beside the pass, never inside it, so steering the routes never waits on it, and has a
//! timeout of its own (`egress.restart_timeout_seconds`): Compose stops a worker and waits for it
//! before starting it again, which can take far longer than an ordinary engine call. While one
//! is in flight no second one starts for that worker, and after one fails the next waits 10 s,
//! doubling up to 5 minutes, so a slow Compose is never asked to restart a worker over and over.
//! A restart that times out or errs may still have happened: before it counts as failed, the
//! worker's `running` entry is read, and a launcher that started after the request with the way
//! out the file now gives it settles the restart ([`started_since`]).
//!
//! A worker whose launcher refused to start it is not running, and Compose does not start it
//! again on its own. On every pass, each refusal recorded beside the file
//! ([`traffic::refusals`]) of a valid worker name other than this worker's own is restarted
//! once, when the file on disk is one a launcher reads, has changed since the refusal (another
//! file, or the same one changed by hand), and would not repeat it: no assignment for the
//! worker, an `--unrouted` launcher's worker listed in `egress.unroutable`, or a routed
//! launcher's worker with a route and the state folder the file records. Once Compose has
//! restarted it, its file says so, matched to that refusal by its reason and the file it saw,
//! so neither this process nor the next one asks again for that refusal; this process also
//! remembers it, in case that note cannot be written. Such a restart holds no retired gate port,
//! and after [`REFUSAL_TRIES`] failures it is given up, in this process and for the file as it
//! stands only: a refusal of a worker Compose does not have settles, while the next change of
//! the file, or the next tailscale worker started, tries again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::ProblemKind;
use super::clock;
use super::file::{self, AssignmentsFile};
use super::loosened::{self, Callers};
use super::retired::{self, Holders, Role};
use super::traffic;
use crate::api::EngineCall;
use crate::egress::config::EgressConfig;

/// Workers waiting for a restart, each with what asked for it.
type Pending = Arc<Mutex<BTreeMap<String, Ask>>>;

/// Why a worker's restart was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ask {
    /// The number of the change that asked for it, so a restart that began before a later
    /// change does not settle that one.
    change: u64,
    /// Its launcher's refusal, when that alone asked for it: such a restart holds no retired
    /// gate port, is given up after [`REFUSAL_TRIES`] failures, and is noted in the worker's file
    /// once Compose has done it.
    refusal: Option<RefusalAsk>,
}

/// The refusal a restart was asked for, and the file it was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RefusalAsk {
    reason: String,
    /// The assignments file the launcher saw when it refused.
    seen: Option<traffic::FileStamp>,
    /// The assignments file on disk when the restart was asked.
    file: Option<traffic::FileStamp>,
}

/// Refusals this process has done with, each a worker and a file stamp: those it had restarted
/// (by the file the launcher saw), and those it gave up on (by the file on disk then).
#[derive(Debug, Default)]
struct RefusalsDone {
    restarted: HashSet<(String, Option<traffic::FileStamp>)>,
    given_up: HashSet<(String, Option<traffic::FileStamp>)>,
}

/// How many times a restart asked for by a refusal alone is tried before it is given up.
pub const REFUSAL_TRIES: u32 = 3;

/// How a restart ended.
#[derive(Debug, PartialEq, Eq)]
enum Settled {
    Done,
    Again,
    GivenUp,
}

/// Asks Compose to restart a worker, waiting up to the given time for its answer.
pub type RestartCall = Arc<
    dyn Fn(String, Duration) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>>
        + Send
        + Sync,
>;

/// `compose::restart` through `engine`, whose own timeout bounds it; the caller's bounds it too.
pub fn restart_through(engine: EngineCall) -> RestartCall {
    Arc::new(move |worker: String, _| {
        let engine = engine.clone();
        Box::pin(async move {
            engine(
                "compose::restart".to_string(),
                json!({ "container": worker }),
            )
            .await
            .map(|_| ())
        })
    })
}

/// The first pause after a failed restart.
pub const RESTART_BACKOFF: Duration = Duration::from_secs(10);
/// The longest pause after failed restarts.
pub const RESTART_BACKOFF_MAX: Duration = Duration::from_secs(300);

/// The pause after `failures` failed restarts in a row.
pub fn restart_backoff(failures: u32) -> Duration {
    RESTART_BACKOFF
        .saturating_mul(1 << failures.saturating_sub(1).min(5))
        .min(RESTART_BACKOFF_MAX)
}

/// What is known of one worker's restarts.
#[derive(Default)]
struct Restarts {
    /// Workers whose restart is in flight.
    in_flight: HashSet<String>,
    /// Workers whose last restarts failed: how many in a row, and when the next may start.
    failed: HashMap<String, (u32, Instant)>,
    /// Why each worker's last restart failed, logged once until it changes.
    said: HashMap<String, String>,
    /// The restart tasks, for [`LaunchFile::settled`].
    tasks: Vec<JoinHandle<()>>,
}

pub struct LaunchFile {
    path: PathBuf,
    /// What this process last wrote, `written_at` left out; `None` until the first write.
    written: Mutex<Option<AssignmentsFile>>,
    /// The file this process last wrote, whole: what a write replaces when the file on disk
    /// cannot be read.
    last: Mutex<Option<AssignmentsFile>>,
    /// Why the last write failed, logged once until it changes.
    failed: Mutex<Option<String>>,
    pending: Pending,
    /// Counts the changes that asked for restarts.
    changes: Mutex<u64>,
    restarts: Arc<Mutex<Restarts>>,
    /// How a restart is asked for; `None`: `compose::restart` over the pass's engine.
    restart: Option<RestartCall>,
    /// Raises `tailscale::egress::on-assignment-changed` for a change that loosens routing.
    loosened: loosened::Raiser,
    /// The callers `assignments::set` and `::remove` noted, for those events.
    pub(crate) callers: Callers,
    /// Refusals this process restarted or gave up on.
    refusals_done: Arc<Mutex<RefusalsDone>>,
    /// The future times last read as now, logged once until they change.
    clamped_said: Mutex<Vec<(String, Option<String>, u64)>>,
}

impl LaunchFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            written: Mutex::new(None),
            last: Mutex::new(None),
            failed: Mutex::new(None),
            pending: Arc::default(),
            changes: Mutex::new(0),
            restarts: Arc::default(),
            restart: None,
            loosened: loosened::Raiser::default(),
            callers: Callers::default(),
            refusals_done: Arc::default(),
            clamped_said: Mutex::default(),
        }
    }

    /// Writes the file at `path` instead.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path;
    }

    /// Asks for restarts through `restart` instead of the pass's engine.
    pub fn set_restart(&mut self, restart: RestartCall) {
        self.restart = Some(restart);
    }

    /// Raises an event through `emit` for every change that loosens a worker's routing.
    pub fn set_loosened(&mut self, emit: loosened::Emit) {
        self.loosened = loosened::Raiser::new(emit);
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file on disk, its past-only times later than the clock allows read as now
    /// ([`clock`]), logged once until they change.
    fn read(&self) -> Result<Option<AssignmentsFile>, String> {
        let mut read = file::read(&self.path)?;
        let clamped = match read.as_mut() {
            Some(file) => clock::clamp_future_times(file, now_unix()),
            None => Vec::new(),
        };
        let said: Vec<(String, Option<String>, u64)> = clamped
            .iter()
            .map(|c| (c.field.clone(), c.entry.clone(), c.value))
            .collect();
        if *self.clamped_said.lock().unwrap() != said {
            for time in &clamped {
                tracing::warn!(field = %time.field, entry = ?time.entry, value = time.value, read_as = time.read_as, path = %self.path.display(), "a time in the egress assignments file is in the future; read as now");
            }
            *self.clamped_said.lock().unwrap() = said;
        }
        Ok(read)
    }

    /// The past-only times of the file on disk that are later than the clock allows, as they
    /// would be read now; empty when there are none or the file cannot be read.
    pub fn clamped(&self) -> Vec<clock::ClampedTime> {
        match file::read(&self.path) {
            Ok(Some(mut file)) => clock::clamp_future_times(&mut file, now_unix()),
            _ => Vec::new(),
        }
    }

    /// The workers whose restart has not happened yet.
    pub fn pending(&self) -> Vec<String> {
        self.pending.lock().unwrap().keys().cloned().collect()
    }

    /// The file as it stands, or the one this process last wrote when it cannot be read; `Err`
    /// when it cannot be read and this process wrote none.
    fn current(&self) -> Result<Option<AssignmentsFile>, String> {
        match self.read() {
            Ok(file) => Ok(file),
            Err(error) => self.last.lock().unwrap().clone().map(Some).ok_or(error),
        }
    }

    /// What keeps ports besides the file: pending restarts (but those a refusal alone asked
    /// for), and the ports running launchers relay to.
    fn with_holders<T>(&self, then: impl FnOnce(Holders) -> T) -> T {
        let pending: Vec<String> = self
            .pending
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, ask)| ask.refusal.is_none())
            .map(|(worker, _)| worker.clone())
            .collect();
        let in_use = retired::in_use(&traffic::all_running(&self.path));
        then(Holders {
            pending: &pending,
            in_use: &in_use,
        })
    }

    /// The ports `route` may not be given in `role` now ([`AssignmentsFile::reserved_ports`]).
    /// `Err`, naming why, while that cannot be known: the file cannot be read, or the one it
    /// replaced could not be, less than ten minutes ago.
    pub fn reserved_ports(&self, route: &str, role: Role) -> Result<BTreeSet<u16>, String> {
        let now = now_unix();
        let file = self.current().map_err(|error| {
            format!("{error}; which gate ports launchers may still use is not known, so no port is handed out until it can be read")
        })?;
        let Some(file) = file else {
            // Nothing was ever started from a file: only running launchers keep ports.
            return Ok(self.with_holders(|holders| {
                AssignmentsFile::default().reserved_ports(route, role, now, holders)
            }));
        };
        if let Some(why) = file.unknown_previous(now) {
            return Err(why);
        }
        Ok(self.with_holders(|holders| file.reserved_ports(route, role, now, holders)))
    }

    /// The routes in `settings` that may not run yet, with why ([`AssignmentsFile::held_back`]).
    pub fn held_back(&self, settings: &EgressConfig) -> BTreeMap<String, String> {
        match self.current() {
            Ok(Some(file)) => {
                self.with_holders(|holders| file.held_back(settings, now_unix(), holders))
            }
            _ => BTreeMap::new(),
        }
    }

    /// Writes the file when the settings differ from what this process last wrote (and once at
    /// start), marks every worker whose way out differs from the file it replaced as pending,
    /// and starts the pending restarts beside the pass when none are under way. A write that
    /// fails is tried again on the next pass. `settings` leaves out the routes held back
    /// ([`LaunchFile::held_back`]), which `held` names with why: their workers' assignments are
    /// written with that error.
    pub async fn sync(
        &self,
        settings: &EgressConfig,
        held: &BTreeMap<String, String>,
        engine: &EngineCall,
    ) {
        // Events nothing observed before go out once something does.
        self.loosened.flush();
        self.write(settings, held);
        self.ask_for_refusals();
        let restart = self
            .restart
            .clone()
            .unwrap_or_else(|| restart_through(engine.clone()));
        let timeout = Duration::from_secs(settings.restart_timeout_seconds.max(1));
        self.restart_pending(&restart, timeout);
    }

    fn write(&self, settings: &EgressConfig, held: &BTreeMap<String, String>) {
        let state_root = match ensure_state_root(&settings.state_root()) {
            Ok(root) => root,
            Err(error) => return self.write_failed(format!("the routes' state folder: {error}")),
        };
        let id = match crate::launcher::checks::identity_of(&state_root) {
            Ok(id) => Some(id),
            Err(error) if error.kind() == std::io::ErrorKind::Unsupported => None,
            Err(error) => return self.write_failed(format!("the routes' state folder: {error}")),
        };
        let mut next = AssignmentsFile::from_settings(settings, state_root);
        next.state_root_id = id;
        // `settings` leaves the held-back routes out, so their assignments read as naming a
        // route that does not exist; one that cannot be followed for another reason (listed in
        // `egress.unroutable`, say) keeps it.
        for (worker, assignment) in &mut next.assignments {
            if matches!(assignment.error_kind, None | Some(ProblemKind::NoSuchRoute))
                && let Some(why) = held.get(&assignment.route)
            {
                assignment.error = Some(format!(
                    "egress.assignments.{worker}: egress route `{}` is held back: {why}",
                    assignment.route
                ));
                assignment.error_kind = Some(ProblemKind::HeldBack);
            }
        }
        // Written already, unless the file on disk is no longer what this process wrote, or is
        // one a launcher refuses (made 0644 by hand, say): then it is written again, after
        // which it matches.
        if self.written.lock().unwrap().as_ref() == Some(&next) {
            let on_disk = crate::launcher::checks::read(&self.path);
            let last = self.last.lock().unwrap();
            if matches!(&on_disk, Ok(Some(file)) if Some(file) == last.as_ref()) {
                return;
            }
        }
        let now = now_unix();
        // The file being replaced, or this process's own last one when it cannot be read; when
        // neither is there, which ports launchers may still use is not known for ten minutes.
        let (before, unknown) = match self.read() {
            Ok(Some(before)) => (Some(before), None),
            // Gone since this process wrote it (deleted by hand): what it wrote is what the
            // launchers were started from, retired ports and all.
            Ok(None) if self.last.lock().unwrap().is_some() => {
                tracing::warn!(path = %self.path.display(), "the egress assignments file is gone; writing again what this worker last wrote");
                (self.last.lock().unwrap().clone(), None)
            }
            Ok(None) => (None, None),
            Err(error) => match self.last.lock().unwrap().clone() {
                Some(last) => {
                    tracing::warn!(%error, "replacing an unreadable egress assignments file with what this worker last wrote");
                    (Some(last), None)
                }
                None => {
                    tracing::error!(%error, "replacing an unreadable egress assignments file: its retired ports are lost, so no gate port is handed out for ten minutes");
                    (None, Some(now))
                }
            },
        };
        let mut stamped = next.clone();
        stamped.written_at = now;
        stamped.previous_unknown_since = unknown.or_else(|| {
            before
                .as_ref()
                .and_then(|b| b.previous_unknown_since)
                .filter(|since| now.saturating_sub(*since) < retired::RETIRE_SECONDS)
        });
        // Ports launchers started from the file being replaced may still use.
        if let Some(before) = &before {
            stamped.retired_ports =
                self.with_holders(|holders| stamped.retire_from(before, now, holders));
        }
        if let Err(error) = file::write(&self.path, &stamped) {
            return self.write_failed(error.to_string());
        }
        self.failed.lock().unwrap().take();
        *self.written.lock().unwrap() = Some(next);
        *self.last.lock().unwrap() = Some(stamped.clone());
        // The first file ever written replaces nothing, and loosens nothing.
        if before.is_some() || unknown.is_some() {
            let found = loosened::events(before.as_ref(), &stamped, now, &self.callers);
            self.loosened.raise(found);
        }
        let changed = stamped.changed_workers(before.as_ref());
        if !changed.is_empty() {
            let change = self.next_change();
            let mut pending = self.pending.lock().unwrap();
            for worker in changed {
                pending.insert(
                    worker,
                    Ask {
                        change,
                        refusal: None,
                    },
                );
            }
        }
    }

    fn next_change(&self) -> u64 {
        let mut changes = self.changes.lock().unwrap();
        *changes += 1;
        *changes
    }

    /// Marks for a restart each worker whose launcher refused it, when the file on disk would
    /// let that launcher start it now (see the module's notes).
    fn ask_for_refusals(&self) {
        let Ok(Some(file)) = crate::launcher::checks::read(&self.path) else {
            return;
        };
        let now = traffic::stamp(&self.path);
        let own = super::own_names();
        let asked: Vec<traffic::Refusal> = {
            let done = self.refusals_done.lock().unwrap();
            traffic::refusals(&self.path)
                .into_iter()
                .filter(|refusal| {
                    let worker = refusal.worker.clone();
                    !refusal.restart_asked
                        && refusal.seen != now
                        && !done.restarted.contains(&(worker.clone(), refusal.seen))
                        && !done.given_up.contains(&(worker, now))
                        && !own.contains(&refusal.worker)
                        && !repeats(&file, refusal)
                })
                .collect()
        };
        if asked.is_empty() {
            return;
        }
        let change = self.next_change();
        let mut pending = self.pending.lock().unwrap();
        for refusal in asked {
            pending.entry(refusal.worker).or_insert(Ask {
                change,
                refusal: Some(RefusalAsk {
                    reason: refusal.reason,
                    seen: refusal.seen,
                    file: now,
                }),
            });
        }
    }

    fn write_failed(&self, error: String) {
        if self.failed.lock().unwrap().replace(error.clone()).as_ref() != Some(&error) {
            tracing::error!(%error, path = %self.path.display(), "could not write the egress assignments file; launchers read the old one");
        }
    }

    /// Starts the restart of each pending worker that has none in flight and is not waiting
    /// after a failure.
    fn restart_pending(&self, restart: &RestartCall, timeout: Duration) {
        let asked: Vec<(String, Ask)> = self
            .pending
            .lock()
            .unwrap()
            .iter()
            .map(|(worker, ask)| (worker.clone(), ask.clone()))
            .collect();
        let mut restarts = self.restarts.lock().unwrap();
        restarts.tasks.retain(|task| !task.is_finished());
        let now = Instant::now();
        for (worker, ask) in asked {
            if restarts.in_flight.contains(&worker)
                || restarts
                    .failed
                    .get(&worker)
                    .is_some_and(|(_, next)| now < *next)
            {
                continue;
            }
            restarts.in_flight.insert(worker.clone());
            let (restart, pending, state) =
                (restart.clone(), self.pending.clone(), self.restarts.clone());
            // The way out the worker's next launcher applies, for a restart that does not answer.
            let expected = self
                .written
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|file| file.way_out(&worker))
                .and_then(Result::ok);
            let (path, asked_at, done) =
                (self.path.clone(), now_unix(), self.refusals_done.clone());
            restarts.tasks.push(tokio::spawn(async move {
                let answer = match tokio::time::timeout(timeout, restart(worker.clone(), timeout))
                    .await
                {
                    Ok(answer) => answer,
                    Err(_) => Err(format!(
                        "compose::restart did not answer within {} s (egress.restart_timeout_seconds)",
                        timeout.as_secs()
                    )),
                };
                let answer = answer.or_else(|error| {
                    let running = traffic::running(&path, &worker);
                    if started_since(running.as_ref(), asked_at, expected.as_ref()) {
                        tracing::info!(worker, %error, "its restart did not answer in time, but its launcher started again with its new way out");
                        Ok(())
                    } else {
                        Err(error)
                    }
                });
                let settled = settle(&worker, &ask, answer, &pending, &state);
                if let Some(refusal) = &ask.refusal {
                    note_refusal_settled(&path, &worker, refusal, &settled, &done);
                }
            }));
        }
    }

    /// Waits for the restarts under way, if any.
    pub async fn settled(&self) {
        let tasks = std::mem::take(&mut self.restarts.lock().unwrap().tasks);
        for task in tasks {
            let _ = task.await;
        }
    }
}

/// Whether `running`, a worker's running entry, shows its launcher started after the restart
/// asked at `asked_at` (unix seconds) with the way out `expected`: its route, `on_down` and gate
/// ports, and still there. A worker that is to run unrouted (`expected` none) leaves no such
/// proof.
fn started_since(
    running: Option<&traffic::Running>,
    asked_at: u64,
    expected: Option<&file::WayOut>,
) -> bool {
    let (Some(running), Some(way)) = (running, expected) else {
        return false;
    };
    running.since > asked_at
        && !running.stale()
        && running.route == way.route
        && running.on_down == way.on_down
        && running.ports == [way.ports.socks5_port, way.ports.http_port]
}

/// Notes how a restart that `refusal` alone asked for ended: once Compose has done it, in the
/// worker's file and in this process (which alone holds it when the file cannot be written);
/// once given up, in this process only, for the file on disk then.
fn note_refusal_settled(
    path: &Path,
    worker: &str,
    refusal: &RefusalAsk,
    settled: &Settled,
    done: &Mutex<RefusalsDone>,
) {
    let mut done = done.lock().unwrap();
    match settled {
        Settled::Done => {
            done.restarted.insert((worker.to_string(), refusal.seen));
            if let Err(error) = traffic::restart_asked(path, worker, &refusal.reason, refusal.seen)
            {
                tracing::warn!(worker, %error, "restarted for its launcher's refusal, but that could not be noted in its file; this worker will not ask again, a later one may");
            }
        }
        Settled::GivenUp => {
            done.given_up.insert((worker.to_string(), refusal.file));
        }
        Settled::Again => {}
    }
}

/// Whether the launcher that recorded `refusal` would refuse its worker again from `file`.
fn repeats(file: &AssignmentsFile, refusal: &traffic::Refusal) -> bool {
    if !file.assignments.contains_key(&refusal.worker) {
        return false;
    }
    match refusal.by {
        traffic::Launcher::Unrouted => !file.listed_unroutable(&refusal.worker),
        traffic::Launcher::Routed => match file.way_out(&refusal.worker) {
            Some(Ok(_)) => crate::launcher::checks::state_root(file).is_err(),
            _ => true,
        },
    }
}

/// Records how `worker`'s restart, asked for by `ask`, ended.
fn settle(
    worker: &str,
    ask: &Ask,
    answer: Result<(), String>,
    pending: &Pending,
    state: &Mutex<Restarts>,
) -> Settled {
    let mut restarts = state.lock().unwrap();
    restarts.in_flight.remove(worker);
    match answer {
        Ok(()) => {
            let mut pending = pending.lock().unwrap();
            if pending.get(worker) == Some(ask) {
                pending.remove(worker);
            }
            restarts.failed.remove(worker);
            restarts.said.remove(worker);
            tracing::info!(worker, "restarted: its egress assignment changed");
            Settled::Done
        }
        Err(error) => {
            let failures = restarts.failed.get(worker).map_or(0, |(n, _)| *n) + 1;
            if ask.refusal.is_some() && failures >= REFUSAL_TRIES {
                let mut pending = pending.lock().unwrap();
                if pending.get(worker) == Some(ask) {
                    pending.remove(worker);
                }
                restarts.failed.remove(worker);
                restarts.said.remove(worker);
                tracing::warn!(
                    worker,
                    %error,
                    tries = failures,
                    "its launcher refused it, and restarting it failed every time; given up"
                );
                return Settled::GivenUp;
            }
            let wait = restart_backoff(failures);
            restarts
                .failed
                .insert(worker.to_string(), (failures, Instant::now() + wait));
            if restarts
                .said
                .insert(worker.to_string(), error.clone())
                .as_ref()
                != Some(&error)
            {
                tracing::warn!(
                    worker,
                    %error,
                    retry_in_seconds = wait.as_secs(),
                    "its egress assignment changed, but it could not be restarted; it keeps its old way out, and the restart is tried again"
                );
            }
            Settled::Again
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Creates the routes' state folder, readable by this user only, and gives its absolute path:
/// the launcher masks it in every routed worker's namespace, which needs it to exist.
fn ensure_state_root(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
    }
    root.canonicalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_that_did_not_answer_counts_when_its_launcher_started_after_it() {
        use super::super::WhenDown;
        use super::super::file::{Ports, WayOut};
        let way = WayOut {
            route: "home".into(),
            on_down: WhenDown::Fail,
            ports: Ports {
                socks5_port: 1055,
                http_port: 1056,
            },
            allow_direct: Vec::new(),
        };
        let running = |since, route: &str, on_down| traffic::Running {
            route: route.into(),
            on_down,
            since,
            ports: vec![1055, 1056],
            pid: Some(std::process::id()),
        };
        let fail = WhenDown::Fail;
        assert!(started_since(
            Some(&running(101, "home", fail)),
            100,
            Some(&way)
        ));
        assert!(
            !started_since(Some(&running(100, "home", fail)), 100, Some(&way)),
            "not after"
        );
        assert!(!started_since(
            Some(&running(101, "away", fail)),
            100,
            Some(&way)
        ));
        assert!(!started_since(
            Some(&running(101, "home", WhenDown::Direct)),
            100,
            Some(&way)
        ));
        assert!(!started_since(None, 100, Some(&way)));
        assert!(!started_since(Some(&running(101, "home", fail)), 100, None));
    }

    #[test]
    fn the_pause_after_failed_restarts_doubles_from_ten_seconds_to_five_minutes() {
        let pauses: Vec<u64> = (1..=8).map(|n| restart_backoff(n).as_secs()).collect();
        assert_eq!(pauses, [10, 20, 40, 80, 160, 300, 300, 300]);
    }
}
