//! Inside the namespace, as its first process: mounts its `/proc`, masks, brings `lo` up,
//! listens on the forwarded ports, caps nested namespaces, gives up every capability, reports in,
//! runs the child in a session of its own behind the socket filter ([`crate::seccomp`]), passes
//! signals on to the child's process group, reaps every orphan, and ends with the child. A step
//! that fails is reported to the outer launcher, and the child never runs. With the nested
//! profile the child is forked earlier and waits ([`crate::nested`]).

use std::ffi::OsString;
use std::os::fd::{AsFd, FromRawFd, OwnedFd, RawFd};
use std::process::{ExitCode, ExitStatus};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::handoff::HANDOFF_WAIT;
use crate::handover::Handover;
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

/// Starts the child of the default profile, which inherits no capability, and `no_new_privs`
/// from this process, so its socket filter goes on without one.
fn spawn(args: &Handover, filter: Filter) -> Result<libc::pid_t, ExitCode> {
    let mut command = std::process::Command::new(&args.argv[0]);
    command.args(&args.argv[1..]);
    let (mask, ignored) = (args.sigmask, args.ignored);
    // SAFETY: child_setup, sigmask::restore, sigmask::ignore and Filter::install are
    // async-signal-safe; this process is pid 1 here.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
            child_setup(1, true)?;
            sigmask::ignore(ignored)?;
            filter.install()?;
            sigmask::restore(mask)
        });
    }
    match command.spawn() {
        Ok(child) => Ok(child.id() as libc::pid_t),
        Err(error) => {
            eprintln!("netns-run: could not run {:?}: {error}", args.argv[0]);
            let code = if error.kind() == std::io::ErrorKind::NotFound {
                127
            } else {
                126
            };
            Err(ExitCode::from(code))
        }
    }
}

/// Passes `connection` across. A full channel (a burst the outer launcher has not read yet) is
/// waited on for up to [`HANDOFF_WAIT`] without holding the other listeners or the reaping up;
/// after that the connection is closed.
async fn pass_across(
    channel: &AsyncFd<Arc<OwnedFd>>,
    index: u8,
    connection: &std::net::TcpStream,
) -> std::io::Result<()> {
    let send = async {
        loop {
            let mut ready = channel.writable().await?;
            if let Ok(sent) = ready.try_io(|fd| {
                channel::send_connection(fd.get_ref().as_fd(), index, connection.as_fd())
            }) {
                return sent;
            }
        }
    };
    tokio::time::timeout(HANDOFF_WAIT, send)
        .await
        .unwrap_or_else(|_| Err(std::io::ErrorKind::WouldBlock.into()))
}

/// The launcher's half inside the namespace; `args` follow [`crate::INNER_ARG`].
pub fn main(args: Vec<OsString>) -> ExitCode {
    let say = |message: &str| eprintln!("netns-run: {message}");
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
        let registered =
            unsafe { AsyncFd::register_with_interest(channel.clone(), Interest::WRITABLE) };
        let writable = match registered {
            Ok(writable) => Arc::new(writable),
            Err(error) => return fail(&channel, &format!("the channel: {error}")),
        };
        if let Err(error) = channel::send_ready(channel.as_fd()) {
            say(&format!("could not report to the outer launcher: {error}"));
            return ExitCode::from(EXIT_SETUP);
        }
        for (index, listener) in listeners {
            let Ok(listener) = TcpListener::from_std(listener) else {
                continue;
            };
            let writable = writable.clone();
            tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((connection, _)) => {
                            if let Ok(connection) = connection.into_std() {
                                let _ = pass_across(&writable, index, &connection).await;
                            }
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                    }
                }
            });
        }
        let child = match waiting {
            Some(waiting) => {
                let pid = waiting.pid;
                waiting.go();
                pid
            }
            None => match spawn(&args, filter) {
                Ok(pid) => pid,
                Err(code) => return code,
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
