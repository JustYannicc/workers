//! A route's `tailscaled`: started so it cannot outlive the worker, stopped in order, and one
//! left running by a worker that was killed.
//!
//! The worker stops a route's daemon when it stops the route or shuts down ([`stop_all`]). A worker
//! killed outright (SIGKILL, a crash) gets no say: on Linux each daemon is started with a
//! parent-death signal ([`Spawner`]), so the kernel stops it with the worker. Elsewhere, and as
//! a last resort, each daemon's pid is kept in its state folder; before a route starts, a daemon
//! still running under that pid for that same folder is stopped ([`stop_stale`]).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// How long the daemons being stopped have, together, to exit after SIGTERM before they are
/// killed.
pub const GRACE: Duration = Duration::from_secs(3);

/// How long the daemons killed after [`GRACE`] have, together, to be reaped.
pub const REAP: Duration = Duration::from_secs(1);

fn pidfile(dir: &Path) -> PathBuf {
    dir.join("tailscaled.pid")
}

/// Keeps the pid of the daemon just started for the route in `dir`.
pub fn remember(dir: &Path, pid: u32) {
    let _ = std::fs::write(pidfile(dir), pid.to_string());
}

/// Whether `pid` is the daemon of the route in `dir`: a reused pid is someone else's process,
/// and another route's folder (`/x/ab` beside `/x/a`) is another route's daemon.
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

/// SIGKILLs the daemon named in `dir`'s pidfile if it still runs for `dir`, without waiting:
/// the last resort of a shutdown that could not reach the daemon's own handle in time.
pub fn kill_recorded(dir: &Path) {
    let Some(pid) = std::fs::read_to_string(pidfile(dir))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        return;
    };
    if is_ours(pid, dir) {
        tracing::warn!(pid, dir = %dir.display(), "killing a route daemon by its pidfile");
        let _ = Command::new("/bin/kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

/// Stops the daemons, each with its route's state folder, all at once: SIGTERM to every one,
/// up to [`GRACE`] in all for them to exit, then SIGKILL to the rest and up to [`REAP`] in all
/// to reap them. Each one's pidfile goes, so the next start finds nothing to stop. Bounded by
/// `GRACE + REAP` however many there are.
pub async fn stop_all(daemons: Vec<(PathBuf, tokio::process::Child)>) {
    let mut running = Vec::new();
    for (dir, child) in daemons {
        match child.id() {
            Some(pid) => running.push((dir, child, pid)),
            None => {
                // Already reaped.
                let _ = std::fs::remove_file(pidfile(&dir));
            }
        }
    }
    for (_, _child, _pid) in &mut running {
        #[cfg(unix)]
        // SAFETY: kill(2) on the positive pid of a child not yet reaped, so it is still ours.
        unsafe {
            libc::kill(*_pid as libc::pid_t, libc::SIGTERM);
        }
        #[cfg(not(unix))]
        let _ = _child.start_kill();
    }
    let until = tokio::time::Instant::now() + GRACE;
    loop {
        running.retain_mut(|(dir, child, _)| {
            let exited = !matches!(child.try_wait(), Ok(None));
            if exited {
                let _ = std::fs::remove_file(pidfile(dir));
            }
            !exited
        });
        if running.is_empty() || tokio::time::Instant::now() >= until {
            break;
        }
        tokio::time::sleep_until(until.min(tokio::time::Instant::now() + POLL)).await;
    }
    for (dir, child, pid) in &mut running {
        tracing::warn!(pid = *pid, dir = %dir.display(), "a route daemon ignored SIGTERM; killing it");
        let _ = child.start_kill();
    }
    let until = tokio::time::Instant::now() + REAP;
    for (dir, mut child, pid) in running {
        if tokio::time::timeout_at(until, child.wait()).await.is_err() {
            tracing::error!(pid, dir = %dir.display(), "a killed route daemon was not reaped in time");
        }
        let _ = std::fs::remove_file(pidfile(&dir));
    }
}

/// How often [`stop_all`] looks whether the daemons have exited.
const POLL: Duration = Duration::from_millis(20);

/// Starts route daemons so they cannot outlive the worker.
///
/// On Linux each daemon asks, between fork and exec, for SIGTERM when its parent goes
/// (`PR_SET_PDEATHSIG`). The kernel sends that when the *thread* that forked it ends, not the
/// process, so the fork happens on a thread of the spawner's own that lives as long as the
/// spawner (the [`super::Egress`] that owns it, the life of the worker): never on a runtime
/// thread, which a `block_in_place` anywhere in the process can retire early. Elsewhere it
/// starts the daemon in place.
#[derive(Default)]
pub struct Spawner {
    #[cfg(target_os = "linux")]
    thread: std::sync::Mutex<Option<std::sync::mpsc::Sender<linux::Request>>>,
}

impl Spawner {
    /// Starts `command`, which runs as long as the worker and no longer.
    pub async fn spawn(
        &self,
        command: tokio::process::Command,
    ) -> std::io::Result<tokio::process::Child> {
        #[cfg(target_os = "linux")]
        {
            linux::spawn(&self.thread, command).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let mut command = command;
            command.spawn()
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Mutex;
    use std::sync::mpsc::Sender;

    use tokio::process::{Child, Command};
    use tokio::sync::oneshot;

    pub type Request = (Command, oneshot::Sender<std::io::Result<Child>>);

    /// The spawner's thread, started on first use with the caller's runtime, which reaps what
    /// it starts. It ends when the spawner is dropped.
    fn thread(slot: &Mutex<Option<Sender<Request>>>) -> std::io::Result<Sender<Request>> {
        let mut slot = slot.lock().unwrap();
        if let Some(sender) = slot.as_ref() {
            return Ok(sender.clone());
        }
        let runtime = tokio::runtime::Handle::current();
        let (sender, requests) = std::sync::mpsc::channel::<Request>();
        std::thread::Builder::new()
            .name("egress-daemons".to_string())
            .spawn(move || {
                let _runtime = runtime.enter();
                while let Ok((mut command, answer)) = requests.recv() {
                    let _ = answer.send(command.spawn());
                }
            })?;
        *slot = Some(sender.clone());
        Ok(sender)
    }

    pub async fn spawn(
        slot: &Mutex<Option<Sender<Request>>>,
        mut command: Command,
    ) -> std::io::Result<Child> {
        // SAFETY: getpid(2) takes nothing.
        let parent = unsafe { libc::getpid() };
        // SAFETY: the hook calls only prctl(2) and getppid(2), which are async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // A worker that died before the request took effect sends nothing.
                if libc::getppid() != parent {
                    return Err(std::io::Error::other("the worker is gone"));
                }
                Ok(())
            });
        }
        let (answer, answered) = oneshot::channel();
        thread(slot)?
            .send((command, answer))
            .map_err(|_| std::io::Error::other("the daemon spawner stopped"))?;
        answered
            .await
            .map_err(|_| std::io::Error::other("the daemon spawner stopped"))?
    }
}
