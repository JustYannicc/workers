//! What a routed worker's proxy front counted, and the way out its launcher applied: its
//! launcher writes them as a small file of its own, `egress-traffic/<worker>.json` beside the
//! assignments file, readable by this user only, in a folder every routed worker's namespace
//! masks, and `assignments::list` reads it. `running` is written as the launcher starts the
//! worker and set to null as it exits.
//!
//! A file rather than a call over the engine: the launcher would otherwise have to connect to
//! the engine as a worker of its own, for every routed worker, to report four numbers. A file
//! the host side writes and reads is the least that is honest: a routed worker cannot see or
//! write it, and a missing or stale one shows as `null` or by its `since`. An unrouted worker of
//! the same user could still write one; the numbers are a report, never a control.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const DIR_NAME: &str = "egress-traffic";

/// A routed worker's proxy traffic since its launcher started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Traffic {
    /// Connections the worker opened through its proxies (an allowed destination or its route),
    /// since `since`. The engine's port is not counted.
    pub connections: u64,
    /// Of those, the ones that never carried anything: the destination or the route's gate
    /// could not be reached, refused (a gate refuses while its route is down), or answered a
    /// tunnel with a failure.
    pub failures: u64,
    /// How long the way out took to answer, 95th percentile over the last 512 connections that
    /// did, in milliseconds: the TCP connect for an allowed destination, the route's reply to a
    /// tunnel, and the first byte of the answer for a plain HTTP request. Null before any did.
    pub p95_connect_ms: Option<u64>,
    /// Unix seconds when the launcher started counting: the worker's last start.
    pub since: u64,
}

/// What a worker's launcher applied when it started the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Running {
    /// The route its launcher started it in.
    pub route: String,
    /// What its traffic does while that route is down, as its launcher applied it: `fail` or
    /// `direct`.
    pub on_down: super::WhenDown,
    /// Unix seconds when its launcher started it.
    pub since: u64,
}

/// The file: the counts, and what the launcher applied while the worker runs.
#[derive(Serialize, Deserialize)]
struct Written {
    #[serde(flatten)]
    traffic: Traffic,
    #[serde(default)]
    running: Option<Running>,
}

/// Where the launcher of `worker` writes its counts, beside the assignments file at
/// `assignments`.
pub fn path(assignments: &Path, worker: &str) -> PathBuf {
    assignments
        .parent()
        .unwrap_or(Path::new("."))
        .join(DIR_NAME)
        .join(format!("{worker}.json"))
}

fn read_file(assignments: &Path, worker: &str) -> Option<Written> {
    let text = std::fs::read_to_string(path(assignments, worker)).ok()?;
    serde_json::from_str(&text).ok()
}

/// What the launcher of `worker` last counted; `None` when it wrote nothing that can be read.
pub fn read(assignments: &Path, worker: &str) -> Option<Traffic> {
    read_file(assignments, worker).map(|w| w.traffic)
}

/// What the launcher of `worker` applied, while it runs the worker; `None` when it is not
/// running it routed (or wrote nothing that can be read).
pub fn running(assignments: &Path, worker: &str) -> Option<Running> {
    read_file(assignments, worker).and_then(|w| w.running)
}

/// Says, in an existing file, that no launcher runs `worker` routed: for a launcher that starts
/// it unrouted, after an earlier one that ran it routed was stopped without saying so.
pub fn not_running(assignments: &Path, worker: &str) {
    if let Some(written) = read_file(assignments, worker)
        && written.running.is_some()
    {
        let _ = write(assignments, worker, &written.traffic, None);
    }
}

/// Writes the counts and what the launcher applied (`None` once the worker has stopped) in one
/// step, readable by this user only, in a folder only it can open.
pub fn write(
    assignments: &Path,
    worker: &str,
    traffic: &Traffic,
    running: Option<&Running>,
) -> std::io::Result<()> {
    let path = path(assignments, worker);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let written = Written {
        traffic: traffic.clone(),
        running: running.cloned(),
    };
    super::file::write_private_json(&path, &written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_written_privately_and_read_back() {
        let dir = std::env::temp_dir().join(format!("ts-traffic-{}", std::process::id()));
        let assignments = dir.join("egress-assignments.json");
        assert_eq!(read(&assignments, "scraper"), None);
        let traffic = Traffic {
            connections: 3,
            failures: 1,
            p95_connect_ms: Some(42),
            since: 7,
        };
        let started = Running {
            route: "home".into(),
            on_down: super::super::WhenDown::Fail,
            since: 7,
        };
        write(&assignments, "scraper", &traffic, Some(&started)).unwrap();
        assert_eq!(read(&assignments, "scraper"), Some(traffic.clone()));
        assert_eq!(running(&assignments, "scraper"), Some(started));
        write(&assignments, "scraper", &traffic, None).unwrap();
        assert_eq!(running(&assignments, "scraper"), None, "stopped");
        assert_eq!(read(&assignments, "scraper"), Some(traffic));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            let file = path(&assignments, "scraper");
            assert_eq!(mode(&file), 0o600);
            assert_eq!(mode(file.parent().unwrap()), 0o700);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
