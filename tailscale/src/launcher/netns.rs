//! A routed worker's namespaces (Linux). `unshare --user --map-root-user --net --mount --ipc
//! --uts --pid --fork --mount-proc --kill-child` (util-linux) starts this binary inside as
//! `egress-run-inner`, the first process of a new pid namespace, with its own network (nothing
//! but a loopback), its own mounts and `/proc`, its own System V IPC and POSIX message queues,
//! and its own host name.
//!
//! Inside, the launcher masks what a same-user process could open by path ([`super::confine`]),
//! serves the engine's port and the worker's two proxy ports on its loopback, gives up every
//! capability, reports in, and starts the worker in a process group of its own. Each connection
//! it accepts crosses to the outer launcher as a descriptor ([`super::channel`]); outside, the
//! engine's connections go to the engine's port, and the proxies' to the worker's proxy front
//! ([`super::front`]). Nothing else crosses, so a program that ignores the proxy variables
//! fails instead of leaving directly.

use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::process::{ExitCode, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::signal::unix::{SignalKind, signal};

use super::channel::{self, Message};
use super::front::Front;
use super::process::{Signals, child_setup, exit_code, send, send_group};
use super::{
    EXIT_CANNOT_RUN, EXIT_NOT_FOUND, EXIT_REFUSED, EXIT_SETUP, InnerArgs, Routed, command_for,
    confine, one_line, proxy_env, say, sigmask, under_mask,
};
use crate::egress::assignments::file::Ports;
use crate::egress::assignments::traffic::{self, Running};

/// The ports served inside, by the index their connections cross with.
const ENGINE: u8 = 0;
const SOCKS5: u8 = 1;
const HTTP: u8 = 2;

/// How often the outer launcher writes the worker's counts when they changed.
const COUNTS_EVERY: Duration = Duration::from_secs(5);

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    // One thread: the children are started from it, and the parent-death signal they get is
    // tied to the thread that started them, which lives as long as the launcher.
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

/// What the outer launcher's connections need.
struct Outside {
    engine: u16,
    gates: Ports,
    front: Front,
}

/// One connection that crossed: to the engine's port, or through the worker's proxy front.
async fn serve(outside: Arc<Outside>, index: u8, socket: OwnedFd) {
    let mut kind: libc::c_int = 0;
    let mut len = size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: getsockopt(2) writes an int into `kind`.
    let stream = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&raw mut kind).cast(),
            &raw mut len,
        )
    } == 0
        && kind == libc::SOCK_STREAM;
    if !stream {
        return;
    }
    let socket = std::net::TcpStream::from(socket);
    if socket.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(client) = TcpStream::from_std(socket) else {
        return;
    };
    match index {
        ENGINE => {
            let mut client = client;
            if let Ok(mut engine) = TcpStream::connect(("127.0.0.1", outside.engine)).await {
                let _ = tokio::io::copy_bidirectional(&mut client, &mut engine).await;
            }
        }
        SOCKS5 => {
            outside
                .front
                .socks5(client, outside.gates.socks5_port)
                .await
        }
        HTTP => outside.front.http(client, outside.gates.http_port).await,
        // An index the outer launcher never set up: dropped.
        _ => {}
    }
}

enum Event {
    Ready { pid: libc::pid_t, uid: libc::uid_t },
    Gone,
}

/// Outside the namespace: starts `unshare`, serves what crosses, passes each signal on (once per
/// signal within a second) to the inner launcher once it has reported in, and exits as it does.
pub fn run_outer(routed: Routed) -> ExitCode {
    let Routed {
        worker,
        way,
        engine,
        assignments,
        masks,
        line,
        sigmask,
        ignored,
    } = routed;
    let setup = |what: &str, error: &dyn std::fmt::Display| {
        say(&format!(
            "{what}: {error}; refusing to start {worker} unrouted"
        ));
        ExitCode::from(EXIT_SETUP)
    };
    let front = match Front::new(&way.allow_direct) {
        Ok(front) => front,
        Err(reason) => {
            say(&format!(
                "allow_direct: {reason}; refusing to start {worker} unrouted"
            ));
            return ExitCode::from(EXIT_REFUSED);
        }
    };
    // A working folder under a mask would be empty or gone inside: refused before anything
    // starts, as an assignment that cannot be followed.
    let here = std::env::current_dir().ok();
    let covered = confine::masks(&masks).map(|all| {
        let paths: Vec<_> = all.into_iter().map(|m| m.path).collect();
        here.as_deref()
            .and_then(|here| under_mask(here, &paths).map(|m| (here.to_path_buf(), m.clone())))
    });
    match covered {
        Ok(Some((here, mask))) => {
            say(&format!(
                "the working folder {} is {} a masked path ({}), which is empty inside the namespace; refusing to start {worker} unrouted",
                here.display(),
                if here == mask { "itself" } else { "under" },
                mask.display()
            ));
            return ExitCode::from(EXIT_REFUSED);
        }
        Ok(None) => {}
        Err(reason) => {
            say(&format!(
                "masks: {reason}; refusing to start {worker} unrouted"
            ));
            return ExitCode::from(EXIT_REFUSED);
        }
    }
    let (outer, inner) = match channel::pair() {
        Ok(pair) => pair,
        Err(error) => return setup("no channel into the namespace", &error),
    };
    let stderr = match duplicate(2) {
        Ok(fd) => fd,
        Err(error) => return setup("no standard error for the namespace", &error),
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return setup("this launcher's own path", &error),
    };
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return setup("no runtime", &error),
    };
    let outside = Arc::new(Outside {
        engine,
        gates: way.ports,
        front,
    });
    runtime.block_on(async {
        let mut unshare = tokio::process::Command::new("unshare");
        unshare
            .args([
                "--user",
                "--map-root-user",
                "--net",
                "--mount",
                "--ipc",
                "--uts",
                "--pid",
                "--fork",
                "--mount-proc",
                "--kill-child",
                "--",
            ])
            .arg(exe)
            .arg("egress-run-inner")
            .args(["--channel", &inner.as_raw_fd().to_string()])
            .args(["--stderr", &stderr.as_raw_fd().to_string()])
            .args(["--engine", &engine.to_string()])
            .args(["--socks5", &way.ports.socks5_port.to_string()])
            .args(["--http", &way.ports.http_port.to_string()])
            .args(["--sigmask", &sigmask.to_string()])
            .args(["--ignored", &ignored.to_string()]);
        for mask in &masks {
            unshare.arg("--mask").arg(mask);
        }
        unshare.arg("--").arg(&line).stderr(Stdio::piped());
        // SAFETY: getpid(2) cannot fail.
        let parent = unsafe { libc::getpid() };
        let keep = [inner.as_raw_fd(), stderr.as_raw_fd()];
        // SAFETY: child_setup and fcntl(2) are async-signal-safe.
        unsafe {
            unshare.pre_exec(move || {
                child_setup(parent, false)?;
                for fd in keep {
                    if libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let mut child = match unshare.spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                say(&format!(
                    "routing {worker} through egress route `{}` needs util-linux `unshare` on PATH; refusing to start it unrouted",
                    way.route
                ));
                return ExitCode::from(EXIT_SETUP);
            }
            Err(error) => return setup("could not start `unshare`", &error),
        };
        drop(inner);
        drop(stderr);
        let unshare_pid = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());

        // `unshare`'s own complaints are held until the namespace reports in: if it never
        // does, they are why.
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
        let serving = outside.clone();
        std::thread::spawn(move || {
            loop {
                match channel::receive(outer.as_fd()) {
                    Ok(Message::Ready { pid, uid }) => {
                        let _ = events_in.send(Event::Ready { pid, uid });
                    }
                    Ok(Message::Connection { index, socket }) => {
                        handle.spawn(serve(serving.clone(), index, socket));
                    }
                    Ok(Message::Malformed) => {}
                    Ok(Message::Closed) | Err(_) => {
                        let _ = events_in.send(Event::Gone);
                        return;
                    }
                }
            }
        });

        // What this launcher applied, the gate ports it relays to and its own pid, written with
        // the counts from the first tick on: `assignments::list` sets it beside the assignment,
        // and the tailscale worker gives those ports to no other route or gate while it runs.
        let applied = Running {
            route: way.route.clone(),
            on_down: way.on_down,
            since: outside.front.stats.snapshot().since,
            ports: vec![way.ports.socks5_port, way.ports.http_port],
            pid: Some(std::process::id()),
        };
        let counts = {
            let (outside, assignments, worker, applied) = (
                outside.clone(),
                assignments.clone(),
                worker.clone(),
                applied.clone(),
            );
            tokio::spawn(async move {
                let mut every = tokio::time::interval(COUNTS_EVERY);
                loop {
                    every.tick().await;
                    if let Some(now) = outside.front.stats.changed() {
                        let _ = traffic::write(&assignments, &worker, &now, Some(&applied));
                    }
                }
            })
        };

        // A hang-up or a quit is passed on like a termination, then waited out, instead of
        // ending the launcher and with it (by its parent-death signal) the worker at once. Each
        // passes once within a second, so a later, different one still gets through.
        let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hangup), Ok(mut quit)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::hangup()),
            signal(SignalKind::quit()),
        ) else {
            let _ = child.start_kill();
            return setup("no signal handling", &"");
        };
        let mut signals = Signals::default();
        let mut inner_pid: Option<libc::pid_t> = None;
        let mut pass = |signal: libc::c_int, inner_pid: Option<libc::pid_t>| {
            if !signals.take(signal, std::time::Instant::now()) {
                return;
            }
            match inner_pid {
                Some(pid) => {
                    send(pid, signal);
                }
                // Not in yet: stop `unshare`, which stops what it started.
                None => {
                    if let Some(pid) = unshare_pid {
                        send(pid, libc::SIGKILL);
                    }
                }
            }
        };
        // SAFETY: getuid(2) cannot fail.
        let own_uid = unsafe { libc::getuid() };
        let status: std::io::Result<ExitStatus> = loop {
            tokio::select! {
                status = child.wait() => break status,
                Some(event) = events.recv() => {
                    if let Event::Ready { pid, uid } = event
                        && inner_pid.is_none()
                        && pid > 1
                        && uid == own_uid
                    {
                        inner_pid = Some(pid);
                        let held = early.lock().unwrap().take().unwrap_or_default();
                        let _ = std::io::stderr().write_all(&held);
                    }
                }
                _ = terminate.recv() => pass(libc::SIGTERM, inner_pid),
                _ = interrupt.recv() => pass(libc::SIGINT, inner_pid),
                _ = hangup.recv() => pass(libc::SIGHUP, inner_pid),
                _ = quit.recv() => pass(libc::SIGQUIT, inner_pid),
            }
        };
        counts.abort();
        // The worker has stopped: nothing runs routed for it now.
        let _ = traffic::write(&assignments, &worker, &outside.front.stats.snapshot(), None);
        if let Some(relay) = relay {
            let _ = tokio::time::timeout(Duration::from_secs(2), relay).await;
        }
        let status = match status {
            Ok(status) => status,
            Err(error) => return setup("lost `unshare`", &error),
        };
        if inner_pid.is_none() {
            let held = early.lock().unwrap().take().unwrap_or_default();
            let said = String::from_utf8_lossy(&held).trim().to_string();
            let why = if said.is_empty() {
                format!("the namespace's launcher stopped before it was ready ({status})")
            } else {
                format!("`unshare` failed ({status}): {said}")
            };
            return setup("the namespace could not be made", &why);
        }
        exit_code(status)
    })
}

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

/// Inside the namespace: masks, brings `lo` up, binds the ports, gives up every capability,
/// reports in, and runs the worker.
pub fn run_inner(args: InnerArgs) -> ExitCode {
    // Standard error first, so everything below shows where the worker's does.
    // SAFETY: dup2(2) and close(2) on descriptor numbers this process was handed.
    unsafe {
        if args.stderr > 2 && libc::dup2(args.stderr, 2) >= 0 {
            libc::close(args.stderr);
        }
    }
    let fail = |what: &str, error: &dyn std::fmt::Display| {
        say(&format!(
            "{what}: {error}; refusing to start the worker unrouted"
        ));
        ExitCode::from(EXIT_SETUP)
    };
    // SAFETY: getpid(2) cannot fail.
    if unsafe { libc::getpid() } != 1 {
        return fail(
            "egress-run-inner",
            &"it runs only as the first process of the namespace egress-run makes",
        );
    }
    let channel = match inherited_socket(args.channel) {
        Ok(fd) => Arc::new(fd),
        Err(error) => return fail("no channel to the outer launcher", &error),
    };
    let line = match one_line(&args.command) {
        Ok(line) => line.to_string(),
        Err(reason) => return fail("the run line", &reason),
    };
    let here = match std::env::current_dir() {
        Ok(here) => here,
        Err(error) => return fail("no working folder", &error),
    };
    if let Err(error) = confine::private_mounts() {
        return fail("could not make the mounts private", &error);
    }
    let masks = match confine::masks(&args.masks) {
        Ok(masks) => masks,
        Err(reason) => return fail("masks", &reason),
    };
    // The outer launcher refused this already (exit 78); checked again where it matters.
    let paths: Vec<_> = masks.iter().map(|m| m.path.clone()).collect();
    if let Some(mask) = under_mask(&here, &paths) {
        return fail(
            &format!("the working folder {}", here.display()),
            &format!("it is a masked path or under one ({})", mask.display()),
        );
    }
    for mask in &masks {
        if let Err(error) = confine::mask(mask) {
            return fail(&format!("could not mask {}", mask.path.display()), &error);
        }
    }
    if let Err(error) = confine::mqueue() {
        return fail("could not mount the namespace's own /dev/mqueue", &error);
    }
    if let Err(error) = std::env::set_current_dir(&here) {
        return fail(&format!("the working folder {}", here.display()), &error);
    }
    if let Err(error) = confine::loopback_up() {
        return fail("could not bring the namespace's loopback up", &error);
    }
    if let Err(error) = confine::no_more_namespaces() {
        return fail("could not forbid namespaces inside", &error);
    }
    let mut listeners = Vec::new();
    for (index, port) in [
        (ENGINE, args.engine),
        (SOCKS5, args.socks5),
        (HTTP, args.http),
    ] {
        let v4 = match std::net::TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => listener,
            Err(error) => return fail(&format!("could not bind 127.0.0.1:{port}"), &error),
        };
        listeners.push((index, v4));
        // `localhost` may resolve to ::1 first; serve it there too where IPv6 is on.
        if let Ok(v6) = std::net::TcpListener::bind(("::1", port)) {
            listeners.push((index, v6));
        }
    }
    for (_, listener) in &listeners {
        if let Err(error) = listener.set_nonblocking(true) {
            return fail("a listener", &error);
        }
    }
    // Every capability goes before any other thread exists: capabilities belong to threads.
    if let Err(reason) = confine::drop_privileges() {
        return fail("could not give up capabilities", &reason);
    }
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return fail("no runtime", &error),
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
            return fail("signal handling", &"could not be set up");
        };
        if let Err(error) = channel::send_ready(channel.as_fd()) {
            return fail("could not report to the outer launcher", &error);
        }
        for (index, listener) in listeners {
            let Ok(listener) = TcpListener::from_std(listener) else {
                continue;
            };
            let channel = channel.clone();
            tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((connection, _)) => {
                            if let Ok(connection) = connection.into_std() {
                                let _ = channel::send_connection(
                                    channel.as_fd(),
                                    index,
                                    connection.as_fd(),
                                );
                            }
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                    }
                }
            });
        }
        let mut command = command_for(&line);
        command.envs(proxy_env(args.socks5, args.http));
        let (mask, ignored) = (args.sigmask, args.ignored);
        // SAFETY: child_setup, sigmask::restore and sigmask::ignore are async-signal-safe; this
        // process is pid 1 here.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
                child_setup(1, true)?;
                sigmask::ignore(ignored)?;
                sigmask::restore(mask)
            });
        }
        let worker = match command.spawn() {
            Ok(child) => child.id() as libc::pid_t,
            Err(error) => {
                say(&format!("could not run sh: {error}"));
                return ExitCode::from(if error.kind() == std::io::ErrorKind::NotFound {
                    EXIT_NOT_FOUND
                } else {
                    EXIT_CANNOT_RUN
                });
            }
        };
        // As the namespace's first process, it reaps every orphan, and ends with the worker.
        let mut signals = Signals::default();
        let mut pass = |signal: libc::c_int| {
            if signals.take(signal, std::time::Instant::now()) {
                send_group(worker, signal);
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
                if pid == worker {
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
