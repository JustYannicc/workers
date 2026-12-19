//! Inside the namespace, as its first process: mounts its `/proc`, masks, brings `lo` up,
//! listens on the forwarded ports, caps nested namespaces, gives up every capability, reports in,
//! runs the child in a session of its own behind the socket filter ([`crate::seccomp`]), passes
//! signals on to the child's process group, reaps every orphan, and ends with the child. A step
//! that fails is reported to the outer launcher, and the child never runs: one before the outer
//! launcher's go, and one between the child's fork and its exec, after it. With the nested
//! profile the child is forked earlier and waits ([`crate::nested`]).

use std::ffi::OsString;
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::process::{ExitCode, ExitStatus};
use std::sync::Arc;

use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::signal::unix::{SignalKind, signal};

use crate::handover::Handover;
use crate::listen::Listeners;
use crate::nested::{self, Waiting};
use crate::process::{Signals, child_setup, send_group};
use crate::seccomp::Filter;
use crate::{EXIT_SETUP, channel, confine, exit_code, sigmask, spec};

/// Takes the inherited descriptor `fd`, which must be a socket, and makes it close-on-exec.
fn inherited_socket(fd: RawFd) -> std::io::Result<OwnedFd> {
    // SAFETY: fstat(2) into a zeroed struct, and fcntl(2), on a descriptor number; the
    // descriptor is owned from here on only once it is known to be an open socket.
    unsafe {
        let mut stat: libc::stat = std::mem::zeroed();
        if libc::fstat(fd, &raw mut stat) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if stat.st_mode & libc::S_IFMT != libc::S_IFSOCK {
            return Err(std::io::Error::other("not a socket"));
        }
        if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(OwnedFd::from_raw_fd(fd))
    }
}

/// Every descriptor above standard error becomes close-on-exec: the child gets 0, 1 and 2 only,
/// never a socket of the host's network that this process inherited.
fn close_inherited() -> std::io::Result<()> {
    let open: Vec<RawFd> = std::fs::read_dir("/proc/self/fd")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in open {
        // SAFETY: fcntl(2) on a descriptor number; one already closed (the folder's own) fails
        // harmlessly.
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    Ok(())
}

/// What a failed step says: what it was, and the error.
fn step(what: &str) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |error| format!("{what}: {error}")
}

/// What the steps before the child made.
struct Prepared {
    /// The listeners, by forward index.
    listeners: Vec<(u8, std::net::TcpListener)>,
    /// The nested profile's waiting child.
    waiting: Option<Waiting>,
    /// The default profile's child's socket filter.
    filter: Filter,
}

/// Every step before the child starts.
fn prepare(args: &Handover) -> Result<Prepared, String> {
    close_inherited().map_err(step("could not close the inherited descriptors"))?;
    let here = std::env::current_dir().map_err(step("no working folder"))?;
    confine::private_mounts().map_err(step("could not make the mounts private"))?;
    confine::proc().map_err(step("could not mount the namespace's own /proc"))?;
    let masks = spec::masks(&args.masks).map_err(|error| error.to_string())?;
    // The outer launcher refused this already; checked again where it matters.
    spec::check_working_folder(&here, &masks).map_err(|error| error.to_string())?;
    for mask in &masks {
        confine::mask(mask).map_err(step(&format!("could not mask {}", mask.path.display())))?;
    }
    confine::mqueue().map_err(step("could not mount the namespace's own /dev/mqueue"))?;
    confine::devpts().map_err(step("could not mount the namespace's own /dev/pts"))?;
    confine::cgroups().map_err(step("could not mask /sys/fs/cgroup"))?;
    std::env::set_current_dir(&here)
        .map_err(step(&format!("the working folder {}", here.display())))?;
    confine::loopback_up().map_err(step("could not bring the namespace's loopback up"))?;
    confine::unprivileged_ports().map_err(step(
        "could not open the ports below 1024 to the namespace's uids",
    ))?;
    confine::namespace_limits(args.nested.is_some())
        .map_err(step("could not cap the namespaces made inside"))?;
    let mut listeners = Vec::new();
    for (index, port) in args.ports.iter().enumerate() {
        let index = u8::try_from(index).map_err(|_| "too many forwards".to_string())?;
        let v4 = std::net::TcpListener::bind(("127.0.0.1", *port))
            .map_err(step(&format!("could not listen on 127.0.0.1:{port}")))?;
        listeners.push((index, v4));
        // `localhost` may resolve to ::1 first; served there too where IPv6 is on.
        if let Ok(v6) = std::net::TcpListener::bind(("::1", *port)) {
            listeners.push((index, v6));
        }
    }
    for (_, listener) in &listeners {
        listener.set_nonblocking(true).map_err(step("a listener"))?;
    }
    // Forked while this process still holds its capabilities and has one thread.
    let waiting = match args.nested {
        Some((uid, gid)) => Some(nested::fork(nested::Plan {
            argv: args.argv.clone(),
            uid,
            gid,
            sigmask: args.sigmask,
            ignored: args.ignored,
            filter: Filter::new()?,
        })?),
        None => None,
    };
    // Every capability goes before any other thread exists: capabilities belong to threads.
    // Should this fail, the waiting child sees its pipe close and runs nothing.
    confine::drop_privileges()
        .map_err(|reason| format!("could not give up capabilities: {reason}"))?;
    Ok(Prepared {
        listeners,
        waiting,
        filter: Filter::new()?,
    })
}

/// Why the child did not start.
enum NotStarted {
    /// A step between fork and exec failed (its session, its signals, its socket filter): a
    /// setup failure, reported as one.
    Setup(String),
    /// The exec itself failed, as a shell reports it: 127 not found, 126 otherwise.
    Exec(ExitCode),
}

/// The steps between fork and exec, by the byte the child writes when one fails.
const STEPS: [&str; 4] = [
    "own session",
    "ignored signals",
    "socket filter",
    "signal mask",
];

/// A pipe, both ends close-on-exec: the child writes a failed step's byte into it before
/// failing, and an exec closes it with nothing written.
fn report_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors, owned from here on.
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])))
    }
}

/// Starts the child of the default profile, which inherits no capability, and `no_new_privs`
/// from this process, so its socket filter goes on without one.
fn spawn(args: &Handover, filter: Filter) -> Result<libc::pid_t, NotStarted> {
    let mut command = std::process::Command::new(&args.argv[0]);
    command.args(&args.argv[1..]);
    let (mask, ignored) = (args.sigmask, args.ignored);
    let (report, reporting) = report_pipe()
        .map_err(|error| NotStarted::Setup(format!("no pipe for the child: {error}")))?;
    let to = reporting.as_raw_fd();
    // SAFETY: child_setup, sigmask::restore, sigmask::ignore, Filter::install and write(2) are
    // async-signal-safe; this process is pid 1 here.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
            let said = |step: u8, result: std::io::Result<()>| {
                if result.is_err() {
                    libc::write(to, [step].as_ptr().cast(), 1);
                }
                result
            };
            said(0, child_setup(1, true))?;
            said(1, sigmask::ignore(ignored))?;
            said(2, filter.install())?;
            said(3, sigmask::restore(mask))
        });
    }
    let spawned = command.spawn();
    drop(reporting);
    match spawned {
        Ok(child) => Ok(child.id() as libc::pid_t),
        Err(error) => {
            let mut byte = [0u8; 1];
            let read = std::fs::File::from(report).read(&mut byte);
            if let Ok(1) = read {
                let what = STEPS.get(usize::from(byte[0])).copied().unwrap_or("a step");
                return Err(NotStarted::Setup(format!("the child's {what}: {error}")));
            }
            eprintln!("netns-run: could not run {:?}: {error}", args.argv[0]);
            let code = if error.kind() == std::io::ErrorKind::NotFound {
                127
            } else {
                126
            };
            Err(NotStarted::Exec(ExitCode::from(code)))
        }
    }
}

/// Names this process after its binary (`tailscale`, `netns-run`) rather than `exe`, which an
/// exec of `/proc/self/exe` leaves as its name in `ps` and `/proc/<pid>/comm`. A binary replaced
/// or removed since it started reads as `<path> (deleted)`; that suffix is not its name.
fn name_after_binary() {
    let Ok(exe) = std::fs::read_link("/proc/self/exe") else {
        return;
    };
    use std::os::unix::ffi::OsStrExt;
    let path = exe.as_os_str().as_bytes();
    let path = path.strip_suffix(b" (deleted)").unwrap_or(path);
    let Some(name) = std::path::Path::new(std::ffi::OsStr::from_bytes(path)).file_name() else {
        return;
    };
    let mut bytes: Vec<u8> = name.as_bytes().iter().copied().take(15).collect();
    bytes.push(0);
    // SAFETY: prctl(2) PR_SET_NAME with a NUL-terminated buffer of at most 16 bytes.
    unsafe { libc::prctl(libc::PR_SET_NAME, bytes.as_ptr(), 0, 0, 0) };
}

/// The launcher's half inside the namespace; `args` follow [`crate::INNER_ARG`].
pub fn main(args: Vec<OsString>) -> ExitCode {
    let say = |message: &str| eprintln!("netns-run: {message}");
    name_after_binary();
    let args = match Handover::parse(args) {
        Ok(args) => args,
        Err(reason) => {
            say(&format!("{}: {reason}", crate::INNER_ARG));
            return ExitCode::from(EXIT_SETUP);
        }
    };
    // Standard error first, so everything below shows where the child's does.
    // SAFETY: dup2(2) and close(2) on descriptor numbers this process was handed.
    unsafe {
        if args.stderr > 2 && libc::dup2(args.stderr, 2) >= 0 {
            libc::close(args.stderr);
        }
    }
    // SAFETY: getpid(2) cannot fail.
    if unsafe { libc::getpid() } != 1 {
        say("it runs only as the first process of the namespace `run` makes");
        return ExitCode::from(EXIT_SETUP);
    }
    let channel = match inherited_socket(args.channel) {
        Ok(fd) => Arc::new(fd),
        Err(error) => {
            say(&format!("no channel to the outer launcher: {error}"));
            return ExitCode::from(EXIT_SETUP);
        }
    };
    let fail = move |channel: &OwnedFd, reason: &str| {
        if channel::send_failed(channel.as_fd(), reason).is_err() {
            say(reason);
        }
        ExitCode::from(EXIT_SETUP)
    };
    let Prepared {
        listeners,
        waiting,
        filter,
    } = match prepare(&args) {
        Ok(prepared) => prepared,
        Err(reason) => return fail(&channel, &reason),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return fail(&channel, &format!("no runtime: {error}")),
    };
    runtime.block_on(async move {
        // Handlers before reporting in: the first process of a pid namespace ignores a signal
        // it has no handler for.
        let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hangup), Ok(mut quit), Ok(mut children)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::hangup()),
            signal(SignalKind::quit()),
            signal(SignalKind::child()),
        ) else {
            return fail(&channel, "signal handling could not be set up");
        };
        // Registered before reporting in, so a channel that cannot be waited on fails here.
        // SAFETY: the channel stays open while any clone of its `Arc` lives, which the
        // `AsyncFd` holds one of, and its number does not change.
        let registered = unsafe {
            AsyncFd::register_with_interest(
                channel.clone(),
                Interest::READABLE | Interest::WRITABLE,
            )
        };
        let registered = match registered {
            Ok(registered) => Arc::new(registered),
            Err(error) => return fail(&channel, &format!("the channel: {error}")),
        };
        if let Err(error) = channel::send_ready(channel.as_fd()) {
            say(&format!("could not report to the outer launcher: {error}"));
            return ExitCode::from(EXIT_SETUP);
        }
        // Nothing runs until the outer launcher has checked this namespace for itself.
        if let Err(error) = channel::wait_go(channel.as_fd()) {
            say(&format!("the outer launcher did not let the child start: {error}"));
            return ExitCode::from(EXIT_SETUP);
        }
        let mut serving = Listeners::new(registered);
        serving.start_static(listeners);
        tokio::spawn(serving.serve_controls());
        // The nested child says why it did not exec down a pipe of its own, read when it is
        // reaped; the default one's steps fail its spawn.
        let (child, mut report) = match waiting {
            Some(waiting) => {
                let pid = waiting.pid;
                (pid, Some(waiting.go()))
            }
            None => match spawn(&args, filter) {
                Ok(pid) => (pid, None),
                Err(NotStarted::Setup(reason)) => return fail(&channel, &reason),
                Err(NotStarted::Exec(code)) => return code,
            },
        };
        // As the namespace's first process, it reaps every orphan, and ends with the child.
        let mut signals = Signals::default();
        let mut pass = |signal: libc::c_int| {
            if signals.take(signal, std::time::Instant::now()) {
                send_group(child, signal);
            }
        };
        loop {
            loop {
                let mut raw = 0;
                // SAFETY: waitpid(2) without blocking, into an int.
                let pid = unsafe { libc::waitpid(-1, &raw mut raw, libc::WNOHANG) };
                if pid <= 0 {
                    break;
                }
                if pid == child {
                    use std::os::unix::process::ExitStatusExt;
                    // A nested child that failed a step before its exec said which.
                    if let Some(reason) = report.take().and_then(nested::reported) {
                        return fail(&channel, &reason);
                    }
                    return exit_code(ExitStatus::from_raw(raw));
                }
            }
            tokio::select! {
                _ = children.recv() => {}
                _ = terminate.recv() => pass(libc::SIGTERM),
                _ = interrupt.recv() => pass(libc::SIGINT),
                _ = hangup.recv() => pass(libc::SIGHUP),
                _ = quit.recv() => pass(libc::SIGQUIT),
            }
        }
    })
}

// The test the CI proof also runs against the launcher before this fix, to show it failing
// there; it uses only what that launcher had.
#[cfg(test)]
#[path = "inner_proof.rs"]
mod proof;
