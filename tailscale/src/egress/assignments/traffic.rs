//! What a routed worker's proxy front counted: its launcher writes it as a small file of its
//! own, `egress-traffic/<worker>.json` beside the assignments file, readable by this user only,
//! in a folder every routed worker's namespace masks, and `assignments::list` reads it.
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

/// Where the launcher of `worker` writes its counts, beside the assignments file at
/// `assignments`.
pub fn path(assignments: &Path, worker: &str) -> PathBuf {
    assignments
        .parent()
        .unwrap_or(Path::new("."))
        .join(DIR_NAME)
        .join(format!("{worker}.json"))
}

/// What the launcher of `worker` last wrote; `None` when it wrote nothing that can be read.
pub fn read(assignments: &Path, worker: &str) -> Option<Traffic> {
    let text = std::fs::read_to_string(path(assignments, worker)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Writes the counts in one step, readable by this user only, in a folder only it can open.
pub fn write(assignments: &Path, worker: &str, traffic: &Traffic) -> std::io::Result<()> {
    let path = path(assignments, worker);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    super::file::write_private_json(&path, traffic)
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
        write(&assignments, "scraper", &traffic).unwrap();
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
