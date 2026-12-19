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
}

impl Waiting {
    /// Lets the child exec. Dropping this without calling it ends the child unrun.
    pub fn go(self) {
        let _ = std::fs::File::from(self.go).write_all(b"g");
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
    let mut fds = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors into `fds`, owned from here on.
    let (read, write) = unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(format!(
                "no pipe to the child: {}",
                std::io::Error::last_os_error()
            ));
        }
        (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1]))
    };
    // SAFETY: this process has one thread, so the forked copy may run ordinary code.
    match unsafe { libc::fork() } {
        -1 => Err(format!(
            "could not fork the child: {}",
            std::io::Error::last_os_error()
        )),
        0 => {
            drop(write);
            let code = child(&plan, read);
            // SAFETY: _exit(2) ends this forked copy without running the parent's exit handlers.
            unsafe { libc::_exit(code) }
        }
        pid => Ok(Waiting { pid, go: write }),
    }
}

fn write_file(path: &str, text: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// The forked child: returns only when it does not exec, with the code to exit with.
fn child(plan: &Plan, go: OwnedFd) -> i32 {
    let say = |message: &str| eprintln!("netns-run: {message}");
    if let Err(error) = child_setup(1, true) {
        say(&format!("the child: {error}"));
        return i32::from(EXIT_SETUP);
    }
    // SAFETY: unshare(2) with a flag; this process has one thread.
    if unsafe { libc::unshare(libc::CLONE_NEWUSER) } != 0 {
        say(&format!(
            "the child's own user namespace: {}",
            std::io::Error::last_os_error()
        ));
        return i32::from(EXIT_SETUP);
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
        if let Err(error) = write_file(path, &text) {
            say(&format!("the child's {path}: {error}"));
            return i32::from(EXIT_SETUP);
        }
    }
    // SAFETY: prctl(2) with integer arguments.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        say("the child's no_new_privs did not take");
        return i32::from(EXIT_SETUP);
    }
    if let Err(error) = plan.filter.install() {
        say(&format!("the child's socket filter: {error}"));
        return i32::from(EXIT_SETUP);
    }
    // The end of the pipe without a byte: the launcher failed, and said why.
    let mut byte = [0u8; 1];
    if !matches!(std::fs::File::from(go).read(&mut byte), Ok(1)) {
        return i32::from(EXIT_SETUP);
    }
    let mut command = std::process::Command::new(&plan.argv[0]);
    command.args(&plan.argv[1..]);
    let (mask, ignored) = (plan.sigmask, plan.ignored);
    // SAFETY: sigmask::ignore and sigmask::restore are async-signal-safe. `exec` empties the
    // signal mask before this runs.
    unsafe {
        command.pre_exec(move || {
            sigmask::ignore(ignored)?;
            sigmask::restore(mask)
        });
    }
    let error = command.exec();
    say(&format!("could not run {:?}: {error}", plan.argv[0]));
    if error.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    }
}
