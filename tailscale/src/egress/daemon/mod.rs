//! A route's `tailscaled`: started so it cannot outlive the worker, stopped in order, and one
//! left running by a worker that was killed.
//!
//! The worker stops a route's daemon when it stops the route or shuts down ([`stop_all`]). Every
//! daemon it started and has not reaped is also kept in one process-wide list ([`Daemon`]), so a
//! shutdown that cannot reach the daemons' handles in time ([`stop_listed`]) and a worker ending at
//! once on a second stop signal ([`kill_listed_and_exit`]) still stop them. A worker killed
//! outright (SIGKILL, a crash) gets no say: on Linux each daemon is started with a parent-death
//! SIGKILL ([`Spawner`]), so the kernel stops it with the worker. Elsewhere, and as a last
//! resort, each daemon's pid is kept in its state folder; before a route starts, a daemon still
//! running under that pid for that same folder is stopped ([`stop_stale`]).

mod spawner;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub use spawner::Spawner;

/// How long the daemons being stopped have, together, to exit after SIGTERM before they are
/// killed.
pub const GRACE: Duration = Duration::from_secs(3);

/// How long the daemons killed after [`GRACE`] have, together, to be reaped.
pub const REAP: Duration = Duration::from_secs(1);

/// How often [`stop_all`] looks whether the daemons have exited.
const POLL: Duration = Duration::from_millis(20);

/// How often [`stop_listed`] looks, which asks `ps` off Linux.
const LISTED_POLL: Duration = Duration::from_millis(100);

fn pidfile(dir: &Path) -> PathBuf {
    dir.join("tailscaled.pid")
}

/// Every route daemon this process started and has not reaped, by pid, with its state folder.
/// A pid is added under this lock as its daemon is started and removed under it as the daemon
/// is reaped, so a pid listed here is always a child of this process (dead or alive, never
/// someone else's): a signal sent to it while the lock is held cannot reach a reused pid.
static LISTED: Mutex<BTreeMap<u32, PathBuf>> = Mutex::new(BTreeMap::new());

fn listed() -> MutexGuard<'static, BTreeMap<u32, PathBuf>> {
    LISTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A route daemon this worker started. Listed in [`LISTED`] until it is reaped; one dropped
/// unreaped is killed first.
pub struct Daemon {
    dir: PathBuf,
    /// `None` once reaped.
    pid: Option<u32>,
    child: tokio::process::Child,
}

/// Starts `command` as the daemon of the route in `dir`: listed, and its pid kept in `dir`'s
/// pidfile, before anyone else can take [`LISTED`]'s lock, so nothing that stops every listed
/// daemon misses one that has just started.
fn start(dir: &Path, command: &mut tokio::process::Command) -> std::io::Result<Daemon> {
    let mut listed = listed();
    let child = command.spawn()?;
    let pid = child.id();
    if let Some(pid) = pid {
        listed.insert(pid, dir.to_path_buf());
        let _ = std::fs::write(pidfile(dir), pid.to_string());
    }
    Ok(Daemon {
        dir: dir.to_path_buf(),
        pid,
        child,
    })
}

impl Daemon {
    /// Reaps the daemon if it has exited (`Some`), and unlists it as it does.
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        let mut listed = listed();
        let status = self.child.try_wait();
        if matches!(status, Ok(Some(_)))
            && let Some(pid) = self.pid.take()
        {
            listed.remove(&pid);
        }
        status
    }

    fn signal(&mut self, signal: libc::c_int) {
        match self.pid {
            // SAFETY: kill(2) on the positive pid of a child this handle has not reaped, so it
            // is still this process's child.
            Some(pid) if pid > 0 => unsafe {
                libc::kill(pid as libc::pid_t, signal);
            },
            _ => {}
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // Killed before it is unlisted, so a worker exiting now cannot miss it.
        let _ = self.child.start_kill();
        if let Some(pid) = self.pid.take() {
            listed().remove(&pid);
        }
    }
}

/// Whether `pid` is the daemon of the route in `dir`, alive: a reused pid is someone else's
/// process, another route's folder (`/x/ab` beside `/x/a`) is another route's daemon, and an
/// exited one waiting to be reaped has no arguments left.
fn is_ours(pid: u32, dir: &Path) -> bool {
    let wanted = format!("--statedir={}", dir.display());
    // `/proc` keeps each argument whole.
    if let Ok(bytes) = std::fs::read(format!("/proc/{pid}/cmdline")) {
        return bytes.split(|b| *b == 0).any(|arg| arg == wanted.as_bytes());
    }
    // `ps` joins them with spaces, which a folder may contain too: match it between spaces.
    Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .is_ok_and(|out| {
            format!(" {} ", String::from_utf8_lossy(&out.stdout).trim_end())
                .contains(&format!(" {wanted} "))
        })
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
        let _ = Command::new("/bin/kill").arg(pid.to_string()).status();
        for _ in 0..20 {
            if !is_ours(pid, dir) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if is_ours(pid, dir) {
            let _ = Command::new("/bin/kill")
                .args(["-9", &pid.to_string()])
                .status();
        }
    }
    let _ = std::fs::remove_file(file);
}

/// Stops the daemons all at once: SIGTERM to every one, up to [`GRACE`] in all for them to exit,
/// then SIGKILL to the rest and up to [`REAP`] in all to reap them. Each one's pidfile goes, so
/// the next start finds nothing to stop. Bounded by `GRACE + REAP` however many there are.
pub async fn stop_all(mut running: Vec<Daemon>) {
    reap_exited(&mut running);
    for daemon in &mut running {
        daemon.signal(libc::SIGTERM);
    }
    reap_within(&mut running, GRACE).await;
    for daemon in &mut running {
        tracing::warn!(pid = daemon.pid, dir = %daemon.dir.display(), "a route daemon ignored SIGTERM; killing it");
        daemon.signal(libc::SIGKILL);
    }
    reap_within(&mut running, REAP).await;
    for daemon in running {
        tracing::error!(pid = daemon.pid, dir = %daemon.dir.display(), "a killed route daemon was not reaped in time");
        let _ = std::fs::remove_file(pidfile(&daemon.dir));
    }
}

/// Reaps those of `running` that have exited, and removes their pidfiles.
fn reap_exited(running: &mut Vec<Daemon>) {
    running.retain_mut(|daemon| {
        let exited = daemon.pid.is_none() || !matches!(daemon.try_wait(), Ok(None));
        if exited {
            let _ = std::fs::remove_file(pidfile(&daemon.dir));
        }
        !exited
    });
}

/// Reaps `running` as they exit, for up to `limit`.
async fn reap_within(running: &mut Vec<Daemon>, limit: Duration) {
    let until = tokio::time::Instant::now() + limit;
    loop {
        reap_exited(running);
        if running.is_empty() || tokio::time::Instant::now() >= until {
            return;
        }
        tokio::time::sleep_until(until.min(tokio::time::Instant::now() + POLL)).await;
    }
}

/// Signals every listed daemon that still runs for its folder, and names those.
fn signal_listed(signal: libc::c_int) -> Vec<(u32, PathBuf)> {
    let listed = listed();
    let running: Vec<(u32, PathBuf)> = listed
        .iter()
        .filter(|(pid, dir)| **pid > 0 && is_ours(**pid, dir))
        .map(|(pid, dir)| (*pid, dir.clone()))
        .collect();
    for (pid, _) in &running {
        // SAFETY: kill(2) on a positive pid listed in LISTED, whose lock is held: a child of
        // this process not yet reaped.
        unsafe { libc::kill(*pid as libc::pid_t, signal) };
    }
    running
}

/// Waits up to `limit` for the daemons in `running` to exit, and names those that have not.
async fn exit_within(mut running: Vec<(u32, PathBuf)>, limit: Duration) -> Vec<(u32, PathBuf)> {
    let until = tokio::time::Instant::now() + limit;
    loop {
        {
            let listed = listed();
            running.retain(|(pid, dir)| listed.contains_key(pid) && is_ours(*pid, dir));
        }
        if running.is_empty() || tokio::time::Instant::now() >= until {
            return running;
        }
        tokio::time::sleep_until(until.min(tokio::time::Instant::now() + LISTED_POLL)).await;
    }
}

/// Stops every listed daemon, for a shutdown that cannot reach their handles (a pass holds them
/// and did not end in time): SIGTERM to every one, up to [`GRACE`] in all for them to exit, then
/// SIGKILL to the rest and up to [`REAP`] in all for them to go. It cannot reap them, since
/// their handles are elsewhere, so it watches them instead. Bounded by `GRACE + REAP`.
pub async fn stop_listed() {
    let running = signal_listed(libc::SIGTERM);
    let ignored = exit_within(running, GRACE).await;
    if ignored.is_empty() {
        return;
    }
    kill_still_listed(&ignored);
    for (pid, dir) in exit_within(ignored, REAP).await {
        tracing::error!(pid, dir = %dir.display(), "a killed route daemon did not go in time");
    }
}

/// SIGKILLs those of `daemons` still listed.
fn kill_still_listed(daemons: &[(u32, PathBuf)]) {
    let listed = listed();
    for (pid, dir) in daemons {
        if *pid > 0 && listed.contains_key(pid) {
            tracing::warn!(pid, dir = %dir.display(), "a route daemon ignored SIGTERM; killing it");
            // SAFETY: kill(2) on a positive pid listed in LISTED, whose lock is held.
            unsafe { libc::kill(*pid as libc::pid_t, libc::SIGKILL) };
        }
    }
}

/// SIGKILLs every listed daemon and ends the process with `code`, at once. The list stays locked
/// until the process has gone, so no daemon starts in between.
pub fn kill_listed_and_exit(code: i32) -> ! {
    let listed = listed();
    for pid in listed.keys() {
        if *pid > 0 {
            // SAFETY: kill(2) on a positive pid listed in LISTED, whose lock is held: a child
            // of this process not yet reaped.
            unsafe { libc::kill(*pid as libc::pid_t, libc::SIGKILL) };
        }
    }
    std::process::exit(code)
}

/// Serializes the tests that start daemons in this process: [`stop_listed`] stops every listed
/// one, another test's included.
#[cfg(test)]
pub static SERIAL: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

#[cfg(test)]
mod tests {
    use super::*;

    /// A `sh` that runs until it is killed, named as a daemon of `dir`, and writes `dir/ready`
    /// once it runs; with `ignore_term`, it ignores SIGTERM from then on.
    fn stand_in(dir: &Path, ignore_term: bool) -> tokio::process::Command {
        let trap = if ignore_term { "trap '' TERM; " } else { "" };
        let mut command = tokio::process::Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(format!("{trap}: > \"$1\"; while :; do sleep 0.05; done"))
            .arg("sh")
            .arg(dir.join("ready"))
            .arg(format!("--statedir={}", dir.display()))
            .kill_on_drop(true);
        command
    }

    async fn ready(dir: &Path) {
        for _ in 0..500 {
            if dir.join("ready").exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{} never ran", dir.display());
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ts-daemon-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn signalled(status: std::process::ExitStatus) -> Option<i32> {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }

    async fn exited(daemon: &mut Daemon) -> std::process::ExitStatus {
        for _ in 0..200 {
            if let Some(status) = daemon.try_wait().unwrap() {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the daemon {:?} did not exit", daemon.pid);
    }

    #[tokio::test]
    async fn listed_daemons_get_their_grace_and_are_then_killed() {
        let _serial = SERIAL.lock().await;
        let (term, ignores) = (folder("listed-term"), folder("listed-ignores"));
        let mut leaves = start(&term, &mut stand_in(&term, false)).unwrap();
        let mut stays = start(&ignores, &mut stand_in(&ignores, true)).unwrap();
        let (leaves_pid, stays_pid) = (leaves.pid.unwrap(), stays.pid.unwrap());
        assert!(listed().contains_key(&leaves_pid) && listed().contains_key(&stays_pid));
        ready(&term).await;
        ready(&ignores).await;

        let begun = std::time::Instant::now();
        stop_listed().await;
        let took = begun.elapsed();
        assert!(
            took >= GRACE,
            "the one that ignores SIGTERM had its grace: {took:?}"
        );
        assert!(took < GRACE + REAP + Duration::from_secs(1), "{took:?}");
        assert_eq!(signalled(exited(&mut leaves).await), Some(libc::SIGTERM));
        assert_eq!(signalled(exited(&mut stays).await), Some(libc::SIGKILL));
        assert!(!listed().contains_key(&leaves_pid) && !listed().contains_key(&stays_pid));
        let _ = std::fs::remove_dir_all(term);
        let _ = std::fs::remove_dir_all(ignores);
    }

    #[tokio::test]
    async fn a_daemon_dropped_unreaped_is_killed_and_unlisted() {
        let _serial = SERIAL.lock().await;
        let dir = folder("dropped");
        let daemon = start(&dir, &mut stand_in(&dir, true)).unwrap();
        let pid = daemon.pid.unwrap();
        assert!(is_ours(pid, &dir));
        drop(daemon);
        assert!(!listed().contains_key(&pid));
        let mut gone = false;
        for _ in 0..200 {
            if !is_ours(pid, &dir) {
                gone = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(gone, "the dropped daemon {pid} still runs");
        let _ = std::fs::remove_dir_all(dir);
    }
}
