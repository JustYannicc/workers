//! How the launcher waits for the assignments file: for it to appear, and for a routed worker,
//! for one that records the routes' state folder there now.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{Plan, checks, plan};
use crate::egress::assignments::file::{AssignmentsFile, WayOut};

/// How long the launcher waits for the assignments file.
pub const FILE_WAIT: Duration = Duration::from_secs(120);
/// For tests only: waits this many seconds instead (at most 120).
pub const FILE_WAIT_ENV: &str = "III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS";

/// Why the file could not be read, or a routed worker not started from it.
#[derive(Debug, PartialEq, Eq)]
pub enum NoFile {
    /// It did not appear within the wait.
    Missing(String),
    /// It cannot be read, or is not an assignments file.
    Damaged(String),
    /// The worker's assignment cannot be followed.
    Refused(String),
    /// Within the wait, no file recorded the routes' state folder the launcher finds, for a
    /// routed worker: the last reason.
    StateRoot(String),
}

/// What [`wait_for_route`] found for a worker.
#[derive(Debug, PartialEq, Eq)]
pub enum Waited {
    /// It has no assignment, or is the tailscale worker.
    Exec,
    /// It is routed this way, by a file that records the routes' state folder there now.
    Route(AssignmentsFile, WayOut),
}

/// Reads the file at `path` for `worker`, waiting up to `wait` for it to appear and, when it
/// routes the worker, for one that records the routes' state folder the launcher finds
/// ([`checks::state_root`]): an upgrade's file without it, or a folder made again since (or a
/// device number that changed across a reboot), is waited out as a missing file is, since the
/// tailscale worker writes the file again when it starts. A file that stops routing the worker
/// meanwhile is followed.
pub fn wait_for_route(path: &Path, worker: &str, wait: Duration) -> Result<Waited, NoFile> {
    let started = Instant::now();
    let deadline = started + wait;
    loop {
        let file = wait_until(path, started, deadline)?;
        let way = match plan(worker, &file) {
            Plan::Exec => {
                crate::egress::assignments::traffic::not_running(path, worker);
                return Ok(Waited::Exec);
            }
            Plan::Refuse(reason) => return Err(NoFile::Refused(reason)),
            Plan::Route(way) => way,
        };
        match checks::state_root(&file) {
            Ok(()) => return Ok(Waited::Route(file, way)),
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(reason) => return Err(NoFile::StateRoot(reason)),
        }
    }
}

/// Reads the file at `path`, waiting up to `wait` for it to appear.
pub fn wait_for_file(path: &Path, wait: Duration) -> Result<AssignmentsFile, NoFile> {
    let started = Instant::now();
    wait_until(path, started, started + wait)
}

/// Reads the file at `path`, waiting until `deadline` for it to appear; a file still missing
/// then is reported with the whole time waited since `started`.
fn wait_until(path: &Path, started: Instant, deadline: Instant) -> Result<AssignmentsFile, NoFile> {
    loop {
        match checks::read(path) {
            Ok(Some(file)) => return Ok(file),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Ok(None) => {
                return Err(NoFile::Missing(format!(
                    "{} does not exist after {} s; the tailscale worker writes it",
                    path.display(),
                    started.elapsed().as_secs()
                )));
            }
            Err(error) => return Err(NoFile::Damaged(error)),
        }
    }
}

pub(super) fn file_wait() -> Duration {
    std::env::var(FILE_WAIT_ENV)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map_or(FILE_WAIT, |s| Duration::from_secs(s).min(FILE_WAIT))
}
