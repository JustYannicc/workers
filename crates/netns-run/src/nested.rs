//! The child of the nested-user-namespace profile ([`crate::NetnsSpec::nested_userns`]).
//!
//! Since Linux 5.12 a process may write a user namespace's id map that includes its parent
//! namespace's uid 0 only if it held `CAP_SETFCAP` in that parent when it made the namespace.
//! Inside the launcher's namespace the child is uid 0 with no capability, so any map it wrote of
//! its own uid would be refused; and Chromium will not keep its sandbox running as root anyway.
//!
//! So the launcher forks the child while it still holds its capabilities, before it gives them up
//! and before any other thread exists, and the child at once makes a user namespace of its own
//! whose only id is the launcher's own uid and gid outside (65534 for a 0), mapped to the
//! launcher namespace's root. From then on it holds capabilities in that namespace only, which
//! owns no network, mount, pid, IPC or UTS namespace, so they reach none of those; it sets
//! `no_new_privs`, waits until the launcher says the namespace is ready, and execs as a non-root
//! uid, which drops even those. It is in a session of its own, behind the same socket filter as
//! the default profile's child ([`crate::seccomp`]). Its own nested namespaces map its uid (not its parent's uid 0),
//! which needs no capability, so `unshare -Ur` and a browser's sandbox both work. If the launcher
//! fails or dies first, the child sees the end of its pipe and exits without running anything.
//! When one of its own steps fails, before or after the go, it says why down a second pipe,
//! which the launcher reads as it reaps it and reports as a setup failure.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;

use crate::process::child_setup;
use crate::{EXIT_SETUP, sigmask};

/// The forked child, waiting for [`Waiting::go`].
pub struct Waiting {
    pub pid: libc::pid_t,
    go: OwnedFd,
    report: OwnedFd,
}

impl Waiting {
    /// Lets the child exec, and returns the pipe it says down why it did not, for [`reported`]
    /// once it is reaped. Dropping this without calling it ends the child unrun.
    pub fn go(self) -> OwnedFd {
        let _ = std::fs::File::from(self.go).write_all(b"g");
        self.report
    }
}

/// What the reaped child said down `report` when a step before its exec failed; `None` when it
/// exec'd (which closed its end with nothing said) or failed only to exec.
pub fn reported(report: OwnedFd) -> Option<String> {
    let mut said = Vec::new();
    let _ = std::fs::File::from(report).read_to_end(&mut said);
    (!said.is_empty()).then(|| String::from_utf8_lossy(&said).into_owned())
}

/// A pipe, both ends close-on-exec.
fn pipe() -> Result<(OwnedFd, OwnedFd), String> {
    let mut fds = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors into `fds`, owned from here on.
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(format!(
                "no pipe to the child: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])))
    }
}

/// What a forked child is handed: everything formatted before the fork.
pub struct Plan {
    pub argv: Vec<OsString>,
    pub uid: libc::uid_t,
    pub gid: libc::gid_t,
    pub sigmask: u64,
    pub ignored: u64,
    /// Installed once `no_new_privs` is set, before the child waits.
    pub filter: crate::seccomp::Filter,
}

/// A non-root id for the child's own namespace: the launcher's, or 65534 for a 0.
fn non_root(id: u32) -> u32 {
    if id == 0 { 65534 } else { id }
}

/// Forks the child. Call it only while this process has one thread.
pub fn fork(plan: Plan) -> Result<Waiting, String> {
    let (read, write) = pipe()?;
    let (report, reporting) = pipe()?;
    // SAFETY: this process has one thread, so the forked copy may run ordinary code.
    match unsafe { libc::fork() } {
        -1 => Err(format!(
            "could not fork the child: {}",
            std::io::Error::last_os_error()
        )),
        0 => {
            drop(write);
            drop(report);
            let code = match child(&plan, read) {
                Ok(code) => code,
                // Said to the launcher, which reports it as the setup failure it is.
                Err(reason) => {
                    let _ = std::fs::File::from(reporting).write_all(reason.as_bytes());
                    i32::from(EXIT_SETUP)
                }
            };
            // SAFETY: _exit(2) ends this forked copy without running the parent's exit handlers.
            unsafe { libc::_exit(code) }
        }
        pid => Ok(Waiting {
            pid,
            go: write,
            report,
        }),
    }
}

fn write_file(path: &str, text: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// The forked child: returns only when it does not exec: `Err` with why a step before the exec
/// failed, or the code to exit with (the launcher gone, or the exec itself failing).
fn child(plan: &Plan, go: OwnedFd) -> Result<i32, String> {
    child_setup(1, true).map_err(|error| format!("the child: {error}"))?;
    // SAFETY: unshare(2) with a flag; this process has one thread.
    if unsafe { libc::unshare(libc::CLONE_NEWUSER) } != 0 {
        return Err(format!(
            "the child's own user namespace: {}",
            std::io::Error::last_os_error()
        ));
    }
    let maps = [
        ("/proc/self/setgroups", "deny".to_string()),
        (
            "/proc/self/gid_map",
            format!("{} 0 1\n", non_root(plan.gid)),
        ),
        (
            "/proc/self/uid_map",
            format!("{} 0 1\n", non_root(plan.uid)),
        ),
    ];
    for (path, text) in maps {
        write_file(path, &text).map_err(|error| format!("the child's {path}: {error}"))?;
    }
    // SAFETY: prctl(2) with integer arguments.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        return Err("the child's no_new_privs did not take".to_string());
    }
    plan.filter
        .install()
        .map_err(|error| format!("the child's socket filter: {error}"))?;
    // The end of the pipe without a byte: the launcher failed, and said why.
    let mut byte = [0u8; 1];
    if !matches!(std::fs::File::from(go).read(&mut byte), Ok(1)) {
        return Ok(i32::from(EXIT_SETUP));
    }
    let mut command = std::process::Command::new(&plan.argv[0]);
    command.args(&plan.argv[1..]);
    let (mask, ignored) = (plan.sigmask, plan.ignored);
    let signals_failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failed = signals_failed.clone();
    // SAFETY: sigmask::ignore and sigmask::restore are async-signal-safe. `exec` empties the
    // signal mask before this runs.
    unsafe {
        command.pre_exec(move || {
            let set = sigmask::ignore(ignored).and_then(|()| sigmask::restore(mask));
            failed.store(set.is_err(), std::sync::atomic::Ordering::Relaxed);
            set
        });
    }
    let error = command.exec();
    if signals_failed.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(format!("the child's signals: {error}"));
    }
    // The exec itself: as a shell reports a command it could not run.
    eprintln!("netns-run: could not run {:?}: {error}", plan.argv[0]);
    Ok(if error.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    })
}
