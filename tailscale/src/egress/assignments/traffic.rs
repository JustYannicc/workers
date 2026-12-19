//! What a routed worker's proxy front counted, and the way out its launcher applied: its
//! launcher writes them as a small file of its own, `egress-traffic/<worker>.json` beside the
//! assignments file, readable by this user only, in a folder every routed worker's namespace
//! masks, and `assignments::list` reads it. `running` is written as the launcher starts the
//! worker and set to null as it exits normally; a launcher that is killed outright (SIGKILL, a
//! host that stops) leaves it, which [`Running::stale`] tells by its launcher's pid being gone.
//! The gate ports a running launcher relays to stay reserved for its route while it runs.
//! `refused` says why the worker's last launcher refused to start it: an `--unrouted` launcher
//! whose worker the file has an assignment for, or whose named file it could not read, or a
//! routed one whose file did not appear within its wait, could not be read, or never recorded
//! the routes' state folder it found (`assignments::list` shows it as the assignment's `error`, or under `refused` for a
//! worker with no assignment). Beside it: which kind of launcher refused (`refused_by`), the
//! assignments file it saw then (`refused_seen`: device, inode and change time), and whether the
//! tailscale worker has had it restarted since (`restart_asked`). The next launcher that starts
//! the worker clears all of it.
//!
//! A file rather than a call over the engine: the launcher would otherwise have to connect to
//! the engine as a worker of its own, for every routed worker, to report four numbers. A file
//! the host side writes and reads is the least that is honest: a routed worker cannot see or
//! write it, and a missing or stale one shows as `null` or by its `since`. An unrouted worker of
//! the same user could still write one. The counts are a report, never a control. A refusal
//! does one thing: the tailscale worker asks Compose to restart the worker it names (a valid
//! worker name, never its own), at most once per refusal, when the assignments file has
//! changed since the refusal and would not repeat it ([`super::sync`]); a restart that keeps
//! failing is given up after a few tries, and it holds no gate port.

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
    /// The gate ports its proxy front relays to: the SOCKS5 one, then the HTTP one (its route's
    /// own gates with `on_down: fail`, its fallback gates with `direct`).
    #[serde(default)]
    pub ports: Vec<u16>,
    /// The pid of its launcher on the host, outside the namespace.
    #[serde(default)]
    pub pid: Option<u32>,
}

impl Running {
    /// Its launcher is gone without saying so: the pid it recorded runs nothing now.
    pub fn stale(&self) -> bool {
        self.pid.is_some_and(|pid| !alive(pid))
    }
}

/// Whether a process `pid` exists (of any user).
pub fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        if pid <= 0 {
            return false;
        }
        // SAFETY: kill(2) with signal 0 only checks that the process exists.
        let sent = unsafe { libc::kill(pid, 0) } == 0;
        sent || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// The file: the counts, what the launcher applied while the worker runs, and why its last
/// launcher refused to start it.
#[derive(Default, Serialize, Deserialize)]
struct Written {
    /// None for a launcher that refused before it counted anything.
    #[serde(flatten)]
    traffic: Option<Traffic>,
    #[serde(default)]
    running: Option<Running>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
    /// Which kind of launcher refused; left out: an `--unrouted` one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused_by: Option<Launcher>,
    /// The assignments file as it was when the launcher refused; null when there was none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused_seen: Option<FileStamp>,
    /// Compose restarted the worker for this refusal, at the tailscale worker's asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    restart_asked: bool,
}

/// Which kind of launcher refused a worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    /// `egress-run --unrouted`.
    #[default]
    Unrouted,
    /// `egress-run --assignments`.
    Routed,
}

/// Which file is at a path, and how it stands: its device, inode, mode, size and change time. A
/// file written again (renamed over) is another inode; one changed by hand has another change
/// time, and for a `chmod` another mode, even within one tick of a coarse clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileStamp {
    pub dev: u64,
    pub ino: u64,
    pub mode: u32,
    pub size: u64,
    pub ctime_ns: i128,
}

/// The stamp of what is at `path` (a symlink itself, not followed); `None` when nothing is.
pub fn stamp(path: &Path) -> Option<FileStamp> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(path).ok()?;
        Some(FileStamp {
            dev: meta.dev(),
            ino: meta.ino(),
            mode: meta.mode(),
            size: meta.size(),
            ctime_ns: i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec()),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// A launcher's refusal of a worker, as its file records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub worker: String,
    pub reason: String,
    pub by: Launcher,
    /// The assignments file the launcher saw.
    pub seen: Option<FileStamp>,
    /// Compose restarted the worker for it, at the tailscale worker's asking.
    pub restart_asked: bool,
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
    if !super::valid_worker_name(worker) {
        return None;
    }
    let text = std::fs::read_to_string(path(assignments, worker)).ok()?;
    serde_json::from_str(&text).ok()
}

/// What the launcher of `worker` last counted; `None` when it wrote nothing that can be read.
pub fn read(assignments: &Path, worker: &str) -> Option<Traffic> {
    read_file(assignments, worker).and_then(|w| w.traffic)
}

/// Why the last launcher of `worker` refused to start it, when it said so; `None` once a
/// launcher has started it since.
pub fn refusal(assignments: &Path, worker: &str) -> Option<String> {
    read_file(assignments, worker).and_then(|w| w.refused)
}

/// What the launcher of `worker` applied, while it runs the worker; `None` when it is not
/// running it routed (or wrote nothing that can be read).
pub fn running(assignments: &Path, worker: &str) -> Option<Running> {
    read_file(assignments, worker).and_then(|w| w.running)
}

/// Every worker whose launcher says it runs it routed and is still there (not [`Running::stale`]),
/// in name order.
pub fn all_running(assignments: &Path) -> Vec<(String, Running)> {
    let dir = assignments
        .parent()
        .unwrap_or(Path::new("."))
        .join(DIR_NAME);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, Running)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let worker = name.strip_suffix(".json")?.to_string();
            let running = read_file(assignments, &worker)?.running?;
            (!running.stale()).then_some((worker, running))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// Every worker whose last launcher refused to start it, with why, in name order.
pub fn all_refused(assignments: &Path) -> Vec<(String, String)> {
    refusals(assignments)
        .into_iter()
        .map(|refusal| (refusal.worker, refusal.reason))
        .collect()
}

/// Every refusal recorded, in worker order: only files named for a valid worker name
/// ([`super::valid_worker_name`]), so nothing else in the folder is taken for a worker.
pub fn refusals(assignments: &Path) -> Vec<Refusal> {
    let dir = assignments
        .parent()
        .unwrap_or(Path::new("."))
        .join(DIR_NAME);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<Refusal> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let worker = name.strip_suffix(".json")?.to_string();
            if !super::valid_worker_name(&worker) {
                return None;
            }
            let written = read_file(assignments, &worker)?;
            Some(Refusal {
                reason: written.refused?,
                by: written.refused_by.unwrap_or_default(),
                seen: written.refused_seen,
                restart_asked: written.restart_asked,
                worker,
            })
        })
        .collect();
    found.sort_by(|a, b| a.worker.cmp(&b.worker));
    found
}

/// Notes in `worker`'s file that Compose restarted it for its refusal `reason`, recorded over
/// the file `seen`, so it is not asked again for that refusal. Nothing when the file now says
/// something else (a launcher refused again, even for the same reason, or started the worker).
pub fn restart_asked(
    assignments: &Path,
    worker: &str,
    reason: &str,
    seen: Option<FileStamp>,
) -> std::io::Result<()> {
    if let Some(mut written) = read_file(assignments, worker)
        && written.refused.as_deref() == Some(reason)
        && written.refused_seen == seen
        && !written.restart_asked
    {
        written.restart_asked = true;
        return write_file(assignments, worker, &written);
    }
    Ok(())
}

/// Says, in an existing file, that no launcher runs `worker` routed and none refused it: for a
/// launcher that starts it unrouted, after an earlier one that ran it routed was stopped without
/// saying so, or one that refused it.
pub fn not_running(assignments: &Path, worker: &str) {
    if let Some(written) = read_file(assignments, worker)
        && (written.running.is_some() || written.refused.is_some())
    {
        let cleared = Written {
            traffic: written.traffic,
            ..Written::default()
        };
        let _ = write_file(assignments, worker, &cleared);
    }
}

/// Says that the `--unrouted` launcher of `worker` refused to start it, and why, with the
/// assignments file it saw; nothing runs it routed.
pub fn refused(assignments: &Path, worker: &str, reason: &str) -> std::io::Result<()> {
    refused_by(assignments, worker, Launcher::Unrouted, reason)
}

/// Says that `by`, the launcher of `worker`, refused to start it, and why, with the assignments
/// file it saw; nothing runs it routed.
pub fn refused_by(
    assignments: &Path,
    worker: &str,
    by: Launcher,
    reason: &str,
) -> std::io::Result<()> {
    let traffic = read_file(assignments, worker).and_then(|w| w.traffic);
    let written = Written {
        traffic,
        refused: Some(reason.to_string()),
        refused_by: Some(by),
        refused_seen: stamp(assignments),
        ..Written::default()
    };
    write_file(assignments, worker, &written)
}

/// Writes the counts and what the launcher applied (`None` once the worker has stopped) in one
/// step, readable by this user only, in a folder only it can open.
pub fn write(
    assignments: &Path,
    worker: &str,
    traffic: &Traffic,
    running: Option<&Running>,
) -> std::io::Result<()> {
    let written = Written {
        traffic: Some(traffic.clone()),
        running: running.cloned(),
        ..Written::default()
    };
    write_file(assignments, worker, &written)
}

fn write_file(assignments: &Path, worker: &str, written: &Written) -> std::io::Result<()> {
    // The name comes from the worker's environment: one that is no worker name (`../x`) would
    // name a file outside the folder, so nothing is written for it.
    if !super::valid_worker_name(worker) {
        eprintln!(
            "tailscale egress-run: `{worker}` is not a worker name, so nothing is recorded for it beside the assignments file"
        );
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("`{worker}` is not a worker name"),
        ));
    }
    let path = path(assignments, worker);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    super::file::write_private_json(&path, written)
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
            ports: vec![1055, 1056],
            pid: Some(std::process::id()),
        };
        write(&assignments, "scraper", &traffic, Some(&started)).unwrap();
        assert_eq!(read(&assignments, "scraper"), Some(traffic.clone()));
        assert_eq!(running(&assignments, "scraper"), Some(started.clone()));
        assert_eq!(
            all_running(&assignments),
            [("scraper".to_string(), started)]
        );
        write(&assignments, "scraper", &traffic, None).unwrap();
        assert!(all_running(&assignments).is_empty());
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

    #[test]
    fn a_refusal_is_kept_until_a_launcher_starts_the_worker() {
        let dir = std::env::temp_dir().join(format!("ts-refused-{}", std::process::id()));
        let assignments = dir.join("egress-assignments.json");
        refused(&assignments, "cache", "started with --unrouted").unwrap();
        assert_eq!(
            refusal(&assignments, "cache").as_deref(),
            Some("started with --unrouted")
        );
        assert_eq!(read(&assignments, "cache"), None, "no count yet");
        assert_eq!(running(&assignments, "cache"), None);
        not_running(&assignments, "cache");
        assert_eq!(
            refusal(&assignments, "cache"),
            None,
            "started unrouted since"
        );
        refused(&assignments, "cache", "again").unwrap();
        let traffic = Traffic {
            connections: 0,
            failures: 0,
            p95_connect_ms: None,
            since: 9,
        };
        assert_eq!(
            all_refused(&assignments),
            [("cache".to_string(), "again".to_string())]
        );
        let recorded = refusals(&assignments);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].by, Launcher::Unrouted);
        assert!(!recorded[0].restart_asked);
        // Asked for another reason than the one recorded: nothing; for it: noted.
        let seen = recorded[0].seen;
        restart_asked(&assignments, "cache", "not this one", seen).unwrap();
        assert!(!refusals(&assignments)[0].restart_asked);
        // The same reason over another file: a fresh refusal, not the one restarted.
        let other = Some(FileStamp {
            dev: 1,
            ino: 1,
            mode: 0,
            size: 0,
            ctime_ns: 1,
        });
        assert_ne!(seen, other);
        restart_asked(&assignments, "cache", "again", other).unwrap();
        assert!(!refusals(&assignments)[0].restart_asked);
        restart_asked(&assignments, "cache", "again", seen).unwrap();
        assert!(refusals(&assignments)[0].restart_asked);
        // A name that is no worker name forms no path, and records nothing.
        assert!(refused(&assignments, "../outside", "x").is_err());
        assert!(!dir.join("outside.json").exists());
        refused_by(&assignments, "cache", Launcher::Routed, "routed").unwrap();
        let recorded = refusals(&assignments);
        assert_eq!(recorded[0].by, Launcher::Routed);
        assert!(!recorded[0].restart_asked, "a new refusal is asked anew");
        // A file named for no worker is not taken for one.
        std::fs::write(path(&assignments, ""), r#"{"refused":"x"}"#).unwrap();
        std::fs::write(path(&assignments, "-x"), r#"{"refused":"x"}"#).unwrap();
        assert_eq!(refusals(&assignments).len(), 1);
        write(&assignments, "cache", &traffic, None).unwrap();
        assert_eq!(refusal(&assignments, "cache"), None, "started routed since");
        assert!(all_refused(&assignments).is_empty());
        assert_eq!(read(&assignments, "cache"), Some(traffic));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_running_entry_whose_launcher_is_gone_is_stale() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let gone = child.id();
        child.wait().unwrap();
        let applied = |pid| Running {
            route: "home".into(),
            on_down: super::super::WhenDown::Fail,
            since: 7,
            ports: vec![1055, 1056],
            pid,
        };
        assert!(applied(Some(gone)).stale());
        assert!(!applied(Some(std::process::id())).stale());
        assert!(
            !applied(None).stale(),
            "a launcher that did not say cannot be judged"
        );
    }
}
