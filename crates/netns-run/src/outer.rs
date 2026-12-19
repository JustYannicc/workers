//! Outside the namespace: refuses a privileged caller, checks the spec, starts the namespace's
//! first process ([`crate::namespaces`]), checks for itself that the process which reports in is
//! in namespaces of its own ([`crate::verify`]), serves what crosses, passes each signal on (once
//! per signal within a second) to the inner launcher once it has reported in, and returns as it
//! ends.

use std::ffi::OsString;
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::signal::unix::{SignalKind, signal};

use crate::channel::{self, Message};
use crate::control::{self, Shared, Table};
use crate::forward::{prepare, serve};
use crate::handover::Handover;
use crate::namespaces::{self, Maps};
use crate::process::{Signals, send};
use crate::seccomp::Filter;
use crate::spec::{self, NetnsSpec, Target};
use crate::{INNER_ARG, after_start, handoff, sigmask, verify};

fn setup(what: &str, error: &dyn std::fmt::Display) -> std::io::Error {
    std::io::Error::other(format!("{what}: {error}"))
}

/// One thread: the children are started from it, and the parent-death signal they get is tied
/// to the thread that started them, which is the caller's and lives as long as [`run`].
fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

/// A copy of `fd`, close-on-exec, numbered above standard error.
fn duplicate(fd: RawFd) -> std::io::Result<OwnedFd> {
    // SAFETY: fcntl(2) F_DUPFD_CLOEXEC returns a new descriptor, owned from here on.
    let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
    if copy < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `copy` is a descriptor this process just made.
    Ok(unsafe { OwnedFd::from_raw_fd(copy) })
}

enum Event {
    Ready { pid: libc::pid_t, uid: libc::uid_t },
    Failed(String),
}

/// [`crate::run`] on Linux.
pub fn run(
    spec: &NetnsSpec,
    argv: &[OsString],
    env: &[(OsString, OsString)],
) -> std::io::Result<ExitStatus> {
    verify::caller()?;
    // Read first, while they are what the caller has.
    let (sigmask, ignored) = (sigmask::current(), sigmask::ignored());
    spec::check(spec, argv)?;
    // The child's filter is built inside; an architecture it does not know is refused here.
    Filter::new().map_err(|reason| setup("no socket filter", &reason))?;
    let masks = spec::masks(&spec.masks)?;
    let here = std::env::current_dir().map_err(|error| setup("no working folder", &error))?;
    spec::check_working_folder(&here, &masks)?;
    for forward in &spec.forwards {
        prepare(&forward.target)?;
    }
    if let Some(fd) = spec.dynamic_forwards {
        prepare_dynamic(fd)?;
    }
    let (outer, inner) =
        channel::pair().map_err(|error| setup("no channel into the namespace", &error))?;
    let outer = Arc::new(outer);
    let stderr =
        duplicate(2).map_err(|error| setup("no standard error for the namespace", &error))?;
    let runtime = runtime().map_err(|error| setup("no runtime", &error))?;

    let nested = spec.nested_userns.then(|| {
        // SAFETY: getuid(2) and getgid(2) cannot fail.
        unsafe { (libc::getuid(), libc::getgid()) }
    });
    let handover = Handover {
        channel: inner.as_raw_fd(),
        stderr: stderr.as_raw_fd(),
        sigmask,
        ignored,
        nested,
        masks: spec.masks.clone(),
        ports: spec.forwards.iter().map(|f| f.inner_port).collect(),
        argv: argv.to_vec(),
    };
    // This very binary, by the kernel's own link to it, never by a path that could be replaced
    // since it started.
    let mut first = tokio::process::Command::new("/proc/self/exe");
    first
        .arg(INNER_ARG)
        .args(handover.args())
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stderr(Stdio::piped());
    // SAFETY: getpid(2) cannot fail.
    let parent = unsafe { libc::getpid() };
    let keep = [inner.as_raw_fd(), stderr.as_raw_fd()];
    let maps = Maps::own();
    // SAFETY: namespaces::enter is async-signal-safe.
    unsafe {
        first.pre_exec(move || namespaces::enter(parent, &maps, &keep));
    }

    let shared = Shared {
        table: Arc::new(Mutex::new(Table::new(
            spec.forwards
                .iter()
                .map(|f| (f.inner_port, f.target.clone())),
        ))),
        pending: Arc::new(Mutex::new(None)),
        target: spec.dynamic_forwards,
    };
    // The thread that takes the caller's dynamic forwards starts at once and waits for the
    // namespace to be ready (`go`); it ends when woken, or when the namespace never was.
    let (wake_read, wake_write) =
        control::wake_pipe().map_err(|error| setup("no pipe for the controls", &error))?;
    let (go, gone) = std::sync::mpsc::channel::<()>();
    let (done, done_wait) = std::sync::mpsc::channel::<()>();
    let controls = {
        let (shared, channel) = (shared.clone(), outer.clone());
        std::thread::spawn(move || {
            if gone.recv().is_ok() {
                control::serve(
                    &shared,
                    &channel,
                    &wake_read,
                    &done_wait,
                    control::CONTROL_WAIT,
                );
            }
        })
    };
    let routing = shared.clone();
    let going = outer.clone();
    let receiving = outer.clone();
    let (result, receiver) = runtime.block_on(async move {
        // A hang-up or a quit is passed on like a termination, then waited out, instead of
        // ending the launcher and with it (by its parent-death signal) the child at once. Each
        // passes once within a second, so a later, different one still gets through. Set up
        // before anything starts, so a failure here ran nothing.
        let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hangup), Ok(mut quit)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::hangup()),
            signal(SignalKind::quit()),
        ) else {
            return (Err(setup("no signal handling", &"")), None);
        };
        let mut child = match first.spawn() {
            Ok(child) => child,
            Err(error) => {
                return (
                    Err(setup(
                        "the namespaces could not be made (new user, network, mount, IPC, UTS and pid namespaces with the caller's uid as their root)",
                        &error,
                    )),
                    None,
                );
            }
        };
        drop(inner);
        drop(stderr);
        let first_pid = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());

        // What the namespace's processes say before it reports in is held: if it never does,
        // that is why.
        let early: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(Some(Vec::new())));
        let relay = child.stderr.take().map(|mut pipe| {
            let early = early.clone();
            tokio::spawn(async move {
                let mut chunk = [0u8; 4096];
                while let Ok(read) = pipe.read(&mut chunk).await
                    && read > 0
                {
                    let mut held = early.lock().unwrap();
                    match held.as_mut() {
                        Some(held) => held.extend_from_slice(&chunk[..read]),
                        None => {
                            let _ = std::io::stderr().write_all(&chunk[..read]);
                        }
                    }
                }
            })
        });

        let (events_in, mut events) = tokio::sync::mpsc::unbounded_channel();
        let handle = tokio::runtime::Handle::current();
        let receiver = std::thread::spawn(move || {
            loop {
                match channel::receive(receiving.as_fd()) {
                    Ok(Message::Ready { pid, uid }) => {
                        let _ = events_in.send(Event::Ready { pid, uid });
                    }
                    Ok(Message::Failed(reason)) => {
                        let _ = events_in.send(Event::Failed(reason));
                    }
                    Ok(Message::Connection { index, socket }) => {
                        let route = routing.table.lock().unwrap().route(index);
                        match route {
                            Some((port, Target::Fd(fd))) => {
                                // SAFETY: the caller keeps `fd` open while `run` runs, and
                                // `run` joins this thread before it returns.
                                let to = unsafe { BorrowedFd::borrow_raw(fd) };
                                let _ = handoff::send_connection(to, port, socket.as_fd());
                            }
                            Some((_, target)) => {
                                handle.spawn(serve(target, socket));
                            }
                            // An index the outer launcher never set up: dropped.
                            None => {}
                        }
                    }
                    Ok(Message::Answer { control, status }) => {
                        routing.answered(control, status, &done);
                    }
                    Ok(Message::Malformed) => {}
                    Ok(Message::Closed) | Err(_) => return,
                }
            }
        });

        let mut signals = Signals::default();
        let mut inner_pid: Option<libc::pid_t> = None;
        let mut failed: Option<String> = None;
        let mut refused: Option<String> = None;
        let mut pass = |signal: libc::c_int, inner_pid: Option<libc::pid_t>| {
            if !signals.take(signal, std::time::Instant::now()) {
                return;
            }
            match inner_pid {
                Some(pid) => {
                    send(pid, signal);
                }
                // Not in yet: stop the first child, which takes the namespace with it.
                None => {
                    if let Some(pid) = first_pid {
                        send(pid, libc::SIGKILL);
                    }
                }
            }
        };
        // SAFETY: geteuid(2) cannot fail.
        let own_uid = unsafe { libc::geteuid() };
        let status: std::io::Result<ExitStatus> = loop {
            tokio::select! {
                status = child.wait() => break status,
                Some(event) = events.recv() => match event {
                    Event::Ready { pid, uid }
                        if inner_pid.is_none() && failed.is_none() && refused.is_none() =>
                    {
                        let checked = if uid != own_uid {
                            Err(format!("it runs as uid {uid}, not {own_uid}"))
                        } else if pid <= 1 {
                            Err(format!("it claims pid {pid}"))
                        } else {
                            verify::namespace(pid, first_pid.unwrap_or(0))
                        };
                        match checked {
                            Ok(()) => {
                                inner_pid = Some(pid);
                                let _ = channel::send_go(going.as_fd());
                                let _ = go.send(());
                                let held = early.lock().unwrap().take().unwrap_or_default();
                                let _ = std::io::stderr().write_all(&held);
                            }
                            // Nothing that cannot be shown to be the namespace is trusted: the
                            // first child is stopped, which takes the namespace with it, before
                            // the child was let start. The pid that reported is not signalled:
                            // it was not shown to be the launcher's own.
                            Err(reason) => {
                                if let Some(first) = first_pid {
                                    send(first, libc::SIGKILL);
                                }
                                refused = Some(reason);
                            }
                        }
                    }
                    // Before the child started, or after: the inner launcher says a step failed
                    // only before the child could exec, so the child never ran either way.
                    Event::Failed(reason) if failed.is_none() => failed = Some(reason),
                    _ => {}
                },
                _ = terminate.recv() => pass(libc::SIGTERM, inner_pid),
                _ = interrupt.recv() => pass(libc::SIGINT, inner_pid),
                _ = hangup.recv() => pass(libc::SIGHUP, inner_pid),
                _ = quit.recv() => pass(libc::SIGQUIT, inner_pid),
            }
        };
        if let Some(relay) = relay {
            let _ = tokio::time::timeout(Duration::from_secs(2), relay).await;
        }
        // The namespace ended before it was ready, or with the setup code after it: why it said
        // so may still be crossing, behind the end the wait saw first. It is read until the
        // channel closes, which it does once nothing inside is left.
        let setup_code = matches!(&status, Ok(status) if status.code() == Some(i32::from(crate::EXIT_SETUP)));
        if failed.is_none() && refused.is_none() && (inner_pid.is_none() || setup_code) {
            while let Ok(Some(event)) =
                tokio::time::timeout(Duration::from_secs(2), events.recv()).await
            {
                if let Event::Failed(reason) = event {
                    failed = Some(reason);
                    break;
                }
            }
        }
        if let Some(reason) = refused {
            return (
                Err(setup(
                    "the namespace could not be made",
                    &format!(
                        "the process that reported it ready was refused: {reason}; it and the namespace were stopped before the child started"
                    ),
                )),
                Some(receiver),
            );
        }
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                if let Some(first) = first_pid {
                    send(first, libc::SIGKILL);
                }
                return (
                    Err(after_start(format!(
                        "lost the namespace's first child: {error}; it was stopped"
                    ))),
                    Some(receiver),
                );
            }
        };
        if inner_pid.is_some() {
            let result = match failed {
                // A step between the go and the child's exec: the child never ran.
                Some(reason) => Err(setup("the child could not be started", &reason)),
                None => Ok(status),
            };
            return (result, Some(receiver));
        }
        let held = early.lock().unwrap().take().unwrap_or_default();
        let said = String::from_utf8_lossy(&held).trim().to_string();
        let why = match (failed, said.is_empty()) {
            (Some(reason), true) => reason,
            (Some(reason), false) => format!("{reason} (also said: {said})"),
            (None, true) => {
                format!("its launcher inside stopped before it was ready ({status})")
            }
            (None, false) => format!("it stopped before it was ready ({status}): {said}"),
        };
        (
            Err(setup("the namespace could not be made", &why)),
            Some(receiver),
        )
    });
    // Everything inside has ended: what is still queued is read, then the thread ends, before
    // the caller may close a target's descriptor.
    // SAFETY: shutdown(2) on a socket this owns.
    unsafe { libc::shutdown(outer.as_raw_fd(), libc::SHUT_RDWR) };
    if let Some(receiver) = receiver {
        let _ = receiver.join();
    }
    // SAFETY: write(2) of one byte to a pipe this owns.
    unsafe { libc::write(wake_write.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
    let _ = controls.join();
    drop(runtime);
    result
}

/// Checks the socket that takes dynamic forwards: an open Unix socket above standard error that
/// keeps messages whole, made close-on-exec.
fn prepare_dynamic(fd: RawFd) -> std::io::Result<()> {
    prepare(&Target::Fd(fd))?;
    if crate::forward::socket_option(fd, libc::SO_TYPE) != Some(libc::SOCK_SEQPACKET) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "dynamic forwards to fd:{fd}: not a SOCK_SEQPACKET socket (make it with handoff_pair)"
            ),
        ));
    }
    Ok(())
}
