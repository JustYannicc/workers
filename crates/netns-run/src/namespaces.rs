//! Makes the namespaces with no helper program: between fork and exec, the child the outer
//! launcher starts calls `unshare(2)` for new user, network, mount, IPC, UTS and pid namespaces,
//! writes its own id maps (the namespace's root is the caller's uid and gid, as
//! `unshare --map-root-user` writes them), and forks again, since only the children of a process
//! that made a pid namespace are in it. The second child is the namespace's first process: it
//! execs the inner launcher. The first stays outside it, waits for the second and exits as it
//! did, as `unshare --fork --kill-child` does.
//!
//! Nothing is looked up on `PATH` and no other program runs, so nothing the child or another
//! process of the same user can write decides what makes the namespaces. The inner launcher
//! mounts the namespace's `/proc` itself ([`crate::confine::proc`]).
//!
//! What dies with what: the first child gets SIGKILL when the thread that called [`crate::run`]
//! ends, and the second gets it when the first ends, which takes every process of the pid
//! namespace with it. A second child whose parent died before that took effect finds the end of a
//! pipe only the first held, and exits.

use std::ffi::CStr;
use std::os::fd::RawFd;

use crate::process::child_setup;

/// The namespaces made: user (which owns the rest), network, mount, IPC, UTS and pid.
const FLAGS: libc::c_int = libc::CLONE_NEWUSER
    | libc::CLONE_NEWNET
    | libc::CLONE_NEWNS
    | libc::CLONE_NEWIPC
    | libc::CLONE_NEWUTS
    | libc::CLONE_NEWPID;

/// The exit code of the first child when it cannot follow the second.
const EXIT_LOST: libc::c_int = crate::EXIT_SETUP as libc::c_int;

/// What the forked child writes, formatted before the fork.
pub struct Maps {
    uid_map: Vec<u8>,
    gid_map: Vec<u8>,
}

impl Maps {
    /// The namespace's root is this process's effective uid and gid, and no other id is mapped.
    pub fn own() -> Self {
        // SAFETY: geteuid(2) and getegid(2) cannot fail.
        let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
        Self {
            uid_map: format!("0 {uid} 1\n").into_bytes(),
            gid_map: format!("0 {gid} 1\n").into_bytes(),
        }
    }
}

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

/// Writes `data` to a file of `/proc/self`. Async-signal-safe.
fn write_proc(path: &CStr, data: &[u8]) -> std::io::Result<()> {
    // SAFETY: open(2), write(2) and close(2) on a static path and a buffer that outlives them.
    unsafe {
        let fd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if fd < 0 {
            return Err(last_error());
        }
        let written = libc::write(fd, data.as_ptr().cast(), data.len());
        let failed = (written != data.len() as isize).then(last_error);
        libc::close(fd);
        failed.map_or(Ok(()), Err)
    }
}

/// Closes every descriptor above standard error but `keep`. Async-signal-safe.
fn close_all_but(keep: RawFd) {
    // SAFETY: close_range(2) and close(2) on descriptor numbers; getrlimit(2) into a struct.
    unsafe {
        let ranges = [(3, keep - 1), (keep + 1, libc::c_int::MAX)];
        for (low, high) in ranges {
            if low > high {
                continue;
            }
            if libc::syscall(
                libc::SYS_close_range,
                low as libc::c_uint,
                high as libc::c_uint,
                0,
            ) != 0
            {
                // Before Linux 5.9: one by one, up to the limit.
                let mut limit: libc::rlimit = std::mem::zeroed();
                let top = if libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) == 0 {
                    limit.rlim_cur.min(1 << 20) as libc::c_int
                } else {
                    4096
                };
                for fd in low..=high.min(top) {
                    libc::close(fd);
                }
            }
        }
    }
}

/// The first child, outside the pid namespace: waits for the second and exits as it did.
fn follow(second: libc::pid_t, alive: RawFd) -> ! {
    // SAFETY: async-signal-safe calls only; this process is a fork that never returns to Rust.
    unsafe {
        // Nothing of the caller's stays open here: the error pipe of the `Command` that forked
        // this must close when the second child execs, or `spawn` would wait for this one.
        close_all_but(alive);
        // A signal for the launcher's group is passed on by the outer launcher; this one must
        // not end before the namespace does.
        for signal in crate::sigmask::HANDLED {
            libc::signal(signal, libc::SIG_IGN);
        }
        libc::signal(libc::SIGCHLD, libc::SIG_DFL);
        let mut status = 0;
        loop {
            if libc::waitpid(second, &raw mut status, 0) == second {
                break;
            }
            if last_error().raw_os_error() != Some(libc::EINTR) {
                libc::_exit(EXIT_LOST);
            }
        }
        if libc::WIFSIGNALED(status) {
            let signal = libc::WTERMSIG(status);
            libc::signal(signal, libc::SIG_DFL);
            libc::kill(libc::getpid(), signal);
            libc::_exit(128 + signal);
        }
        libc::_exit(libc::WEXITSTATUS(status))
    }
}

/// Between fork and exec, in the child the outer launcher starts: makes the namespaces and forks
/// their first process, which returns here to exec with `keep` inherited. The process it forked
/// from never returns ([`follow`]). `parent` is the outer launcher. Async-signal-safe.
pub fn enter(parent: libc::pid_t, maps: &Maps, keep: &[RawFd]) -> std::io::Result<()> {
    child_setup(parent, false)?;
    // SAFETY: unshare(2), pipe2(2), fork(2), prctl(2), poll(2), close(2) and fcntl(2) with
    // integer arguments and buffers on this stack; this process has one thread.
    unsafe {
        if libc::unshare(FLAGS) != 0 {
            return Err(last_error());
        }
        write_proc(c"/proc/self/setgroups", b"deny")?;
        write_proc(c"/proc/self/uid_map", &maps.uid_map)?;
        write_proc(c"/proc/self/gid_map", &maps.gid_map)?;
        let mut pipe = [0; 2];
        if libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(last_error());
        }
        let [watch, alive] = pipe;
        match libc::fork() {
            -1 => return Err(last_error()),
            0 => {}
            second => {
                libc::close(watch);
                follow(second, alive)
            }
        }
        // The namespace's first process.
        libc::close(alive);
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
            return Err(last_error());
        }
        let mut gone = libc::pollfd {
            fd: watch,
            events: libc::POLLIN,
            revents: 0,
        };
        if libc::poll(&raw mut gone, 1, 0) != 0 {
            libc::_exit(EXIT_LOST);
        }
        libc::close(watch);
        for fd in keep {
            if libc::fcntl(*fd, libc::F_SETFD, 0) != 0 {
                return Err(last_error());
            }
        }
    }
    Ok(())
}
