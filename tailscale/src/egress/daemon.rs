//! A route's `tailscaled` left running by a worker that was killed.
//!
//! The worker stops a route's daemon when it stops the route, but a worker killed outright
//! (SIGKILL, a crash) leaves it running, holding the route's socket and proxy ports, so the
//! next daemon cannot start. Each daemon's pid is kept in its state folder; before a route
//! starts, a daemon still running under that pid for that same folder is stopped.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn pidfile(dir: &Path) -> PathBuf {
    dir.join("tailscaled.pid")
}

/// Keeps the pid of the daemon just started for the route in `dir`.
pub fn remember(dir: &Path, pid: u32) {
    let _ = std::fs::write(pidfile(dir), pid.to_string());
}

/// The arguments of `pid`: from `/proc` where there is one, else from `ps` (split on spaces).
fn arguments(pid: u32) -> Vec<String> {
    if let Ok(bytes) = std::fs::read(format!("/proc/{pid}/cmdline")) {
        return bytes
            .split(|b| *b == 0)
            .map(|arg| String::from_utf8_lossy(arg).into_owned())
            .collect();
    }
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `pid` is the daemon of the route in `dir`: a reused pid is someone else's process,
/// and another route's folder (`/x/ab` beside `/x/a`) is another route's daemon.
fn is_ours(pid: u32, dir: &Path) -> bool {
    let wanted = format!("--statedir={}", dir.display());
    arguments(pid).contains(&wanted)
}

/// Stops the daemon named in `dir`'s pidfile, if it still runs for `dir`.
pub async fn stop_stale(dir: &Path) {
    let file = pidfile(dir);
    let Some(pid) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        return;
    };
    if is_ours(pid, dir) {
        tracing::warn!(pid, dir = %dir.display(), "stopping a route daemon left from before");
        let _ = Command::new("kill").arg(pid.to_string()).status();
        for _ in 0..20 {
            if !is_ours(pid, dir) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if is_ours(pid, dir) {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
    }
    let _ = std::fs::remove_file(file);
}
