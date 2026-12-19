//! A routed worker's namespaces (Linux), made by [`netns_run`]: user, network, mount, IPC, UTS
//! and pid namespaces of its own, whose loopback serves three forwards and nothing else.
//!
//! - The engine's port goes to the engine's port on the host.
//! - The worker's SOCKS5 and HTTP proxy ports are handed, connection by connection, to this
//!   process over a socket pair ([`netns_run::Target::Fd`]), where the worker's proxy front
//!   ([`super::front`]) serves them.
//!
//! Nothing else crosses, so a program that ignores the proxy variables fails instead of leaving
//! directly. The masks are the built-in ones of `netns-run`, the routes' state, the assignments
//! file's folder and every `--mask`. The launcher counts what the front carries and writes it,
//! with the way out it applied, beside the assignments file while the worker runs.

use std::ffi::OsString;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use netns_run::{Forward, NetnsSpec, Target};
use tokio::net::TcpStream;

use super::front::Front;
use super::{EXIT_REFUSED, EXIT_SETUP, Routed, command_for, proxy_env, say, under_mask};
use crate::egress::assignments::file::Ports;
use crate::egress::assignments::traffic::{self, Running};

/// How often the launcher writes the worker's counts when they changed.
const COUNTS_EVERY: Duration = Duration::from_secs(5);

/// One proxy connection handed over, accepted inside on `port`: served by the front, to the
/// route's gate of the same number (the namespace serves the route's ports as they are).
async fn serve(front: Arc<Front>, ports: Ports, port: u16, socket: OwnedFd) {
    let socket = std::net::TcpStream::from(socket);
    if socket.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(client) = TcpStream::from_std(socket) else {
        return;
    };
    if port == ports.socks5_port {
        front.socks5(client, port).await;
    } else if port == ports.http_port {
        front.http(client, port).await;
    }
}

/// The masks that cover `here`, checked before anything starts, as an assignment that cannot be
/// followed: the built-in ones that exist and `masks`, by their real paths.
fn covered(here: &Path, masks: &[PathBuf]) -> Result<Option<PathBuf>, String> {
    let mut all: Vec<PathBuf> = netns_run::BUILT_IN_MASKS
        .iter()
        .filter_map(|path| Path::new(path).canonicalize().ok())
        .collect();
    for mask in masks {
        all.push(
            mask.canonicalize()
                .map_err(|error| format!("{} cannot be masked: {error}", mask.display()))?,
        );
    }
    Ok(under_mask(here, &all).cloned())
}

/// Starts the worker in its namespaces, serves its proxies, and exits as it does.
pub fn run_outer(routed: Routed) -> ExitCode {
    let Routed {
        worker,
        way,
        engine,
        assignments,
        masks,
        line,
    } = routed;
    let refuse = |reason: &dyn std::fmt::Display| {
        say(&format!("{reason}; refusing to start {worker} unrouted"));
        ExitCode::from(EXIT_REFUSED)
    };
    let setup = |what: &str, error: &dyn std::fmt::Display| {
        say(&format!(
            "{what}: {error}; refusing to start {worker} unrouted"
        ));
        ExitCode::from(EXIT_SETUP)
    };
    let front = match Front::new(&way.allow_direct) {
        Ok(front) => Arc::new(front),
        Err(reason) => return refuse(&format!("allow_direct: {reason}")),
    };
    // A working folder under a mask would be empty or gone inside: refused before anything
    // starts, as an assignment that cannot be followed. `netns-run` checks it again.
    if let Ok(here) = std::env::current_dir() {
        match covered(&here, &masks) {
            Ok(Some(mask)) => {
                return refuse(&format!(
                    "the working folder {} is {} a masked path ({}), which is empty inside the namespace",
                    here.display(),
                    if here == mask { "itself" } else { "under" },
                    mask.display()
                ));
            }
            Ok(None) => {}
            Err(reason) => return refuse(&format!("masks: {reason}")),
        }
    }
    let (handoff, handed) = match netns_run::handoff_pair() {
        Ok(pair) => pair,
        Err(error) => return setup("no socket for the proxies' connections", &error),
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return setup("no runtime for the proxy front", &error),
    };
    let ports = way.ports;
    let receiving = {
        let (front, handle) = (front.clone(), runtime.handle().clone());
        std::thread::spawn(move || {
            while let Ok(Some((port, socket))) = netns_run::receive_connection(handed.as_fd()) {
                handle.spawn(serve(front.clone(), ports, port, socket));
            }
        })
    };

    // What this launcher applied, the gate ports it relays to and its own pid, written with
    // the counts from the first tick on: `assignments::list` sets it beside the assignment,
    // and the tailscale worker gives those ports to no other route or gate while it runs.
    let applied = Running {
        route: way.route.clone(),
        on_down: way.on_down,
        since: front.stats.snapshot().since,
        ports: vec![way.ports.socks5_port, way.ports.http_port],
        pid: Some(std::process::id()),
    };
    let counts = {
        let (front, assignments, worker, applied) = (
            front.clone(),
            assignments.clone(),
            worker.clone(),
            applied.clone(),
        );
        runtime.spawn(async move {
            let mut every = tokio::time::interval(COUNTS_EVERY);
            loop {
                every.tick().await;
                if let Some(now) = front.stats.changed() {
                    let _ = traffic::write(&assignments, &worker, &now, Some(&applied));
                }
            }
        })
    };

    let engine_target = Target::Tcp(([127, 0, 0, 1], engine).into());
    let spec = NetnsSpec {
        forwards: vec![
            Forward {
                inner_port: engine,
                target: engine_target,
            },
            Forward {
                inner_port: way.ports.socks5_port,
                target: Target::Fd(handoff.as_raw_fd()),
            },
            Forward {
                inner_port: way.ports.http_port,
                target: Target::Fd(handoff.as_raw_fd()),
            },
        ],
        masks,
        nested_userns: false,
        dynamic_forwards: None,
    };
    let shell = command_for(&line);
    let argv: Vec<OsString> = std::iter::once(shell.get_program())
        .chain(shell.get_args())
        .map(OsString::from)
        .collect();
    let env: Vec<(OsString, OsString)> = proxy_env(way.ports.socks5_port, way.ports.http_port)
        .into_iter()
        .map(|(key, value)| (key.into(), value.into()))
        .collect();
    let result = netns_run::run(&spec, &argv, &env);

    // The worker has stopped: nothing runs routed for it now. The counts stop first (their
    // writes do not wait, so an aborted task that was awaited wrote its last), then that is said.
    let _ = runtime.block_on(async {
        counts.abort();
        counts.await
    });
    drop(handoff);
    let _ = receiving.join();
    let _ = traffic::write(&assignments, &worker, &front.stats.snapshot(), None);
    runtime.shutdown_background();
    match result {
        Ok(status) => netns_run::exit_code(status),
        // Two gate ports the same, a mask that is not there, or a launcher that runs as root or
        // with a capability: an assignment this launcher cannot follow.
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::InvalidInput | std::io::ErrorKind::PermissionDenied
            ) =>
        {
            refuse(&error)
        }
        Err(error) if netns_run::may_have_run(&error) => {
            say(&format!(
                "{error}; {worker} may have started in its namespace, and was stopped"
            ));
            ExitCode::from(EXIT_SETUP)
        }
        Err(error) => {
            say(&format!("{error}; refusing to start {worker} unrouted"));
            ExitCode::from(EXIT_SETUP)
        }
    }
}
