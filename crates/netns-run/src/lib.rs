//! Runs a command inside new, unprivileged user, network, mount, pid, IPC and UTS namespaces
//! whose only network is their own loopback, with chosen `127.0.0.1` ports forwarded out.
//!
//! ```no_run
//! use netns_run::{Forward, NetnsSpec, Target};
//!
//! fn main() -> std::process::ExitCode {
//!     // First thing in `main`: the launcher's half inside the namespace is this same binary.
//!     if let Some(code) = netns_run::inner_main() {
//!         return code;
//!     }
//!     let spec = NetnsSpec {
//!         forwards: vec![Forward {
//!             inner_port: 8080,
//!             target: Target::Unix("/run/my-service.sock".into()),
//!         }],
//!         ..NetnsSpec::default()
//!     };
//!     let argv = ["curl".into(), "http://127.0.0.1:8080/".into()];
//!     match netns_run::run(&spec, &argv, &[]) {
//!         Ok(status) => netns_run::exit_code(status),
//!         Err(error) => {
//!             eprintln!("{error}");
//!             std::process::ExitCode::from(70)
//!         }
//!     }
//! }
//! ```
//!
//! What it guarantees, and what it needs, is in the crate's README. In short:
//!
//! - [`run`] refuses a caller that is root or holds a capability, then makes new user, network,
//!   mount, IPC, UTS and pid namespaces itself (`unshare(2)` and `fork(2)`, the caller's uid as
//!   their root) and starts this binary again inside ([`inner_main`]). No helper program, no
//!   setuid binary, no capability.
//! - Before it trusts the namespace, and before the child may start, it checks for itself that
//!   the process which reported in is in user, network, mount and pid namespaces other than its
//!   own, and that `lo` is the only network interface there.
//! - Inside, the launcher mounts the namespace's `/proc`, makes mounts private, covers
//!   [`BUILT_IN_MASKS`] and [`NetnsSpec::masks`] with empty private folders, gives `/dev/pts` and
//!   `/dev/mqueue` fresh instances, covers `/sys/fs/cgroup`, brings `lo` up, listens on
//!   `127.0.0.1:<inner_port>` (and `[::1]` where it can) for each [`Forward`], caps nested
//!   namespaces ([`NetnsSpec::nested_userns`]), gives up every capability, and runs the child in
//!   a session of its own, behind a socket filter that lets it make only Unix, IPv4, IPv6 and
//!   netlink sockets.
//! - Each connection accepted inside crosses to the launcher outside as a descriptor over a
//!   socket pair the two inherited, so no socket path is visible inside; outside, it goes to the
//!   forward's [`Target`].
//! - It fails closed: when any step fails, the child is never run, in the namespace or out of it,
//!   and [`run`] returns the error; the one error after the child may have started (its first
//!   process lost) says so ([`may_have_run`]).
//! - Off Linux, [`run`] returns [`std::io::ErrorKind::Unsupported`] and runs nothing.

pub mod cli;
#[cfg(unix)]
mod dynamic;
#[cfg(unix)]
mod handoff;
// What only the Linux launcher uses is still checked by the tests everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod spec;

#[cfg(target_os = "linux")]
mod channel;
#[cfg(target_os = "linux")]
mod confine;
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
mod forward;
#[cfg(target_os = "linux")]
mod handover;
#[cfg(target_os = "linux")]
mod inner;
#[cfg(target_os = "linux")]
mod links;
#[cfg(target_os = "linux")]
mod listen;
#[cfg(target_os = "linux")]
mod namespaces;
#[cfg(target_os = "linux")]
mod nested;
#[cfg(target_os = "linux")]
mod nofollow;
#[cfg(target_os = "linux")]
mod outer;
#[cfg(target_os = "linux")]
mod verify;
// Its program is checked by the tests everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod seccomp;
// Their tests run on any Unix.
#[cfg(all(unix, any(target_os = "linux", test)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod process;
#[cfg(all(unix, any(target_os = "linux", test)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod sigmask;

use std::ffi::{OsStr, OsString};
use std::process::{ExitCode, ExitStatus};

#[cfg(unix)]
pub use dynamic::{
    ForwardError, Handed, PROTOCOL_VERSION, add_forward, receive_handoff, remove_forward,
};
#[cfg(unix)]
pub use handoff::{handoff_pair, receive_connection};
pub use spec::{BUILT_IN_MASKS, Forward, MAX_FORWARDS, NESTED_LIMIT, NetnsSpec, RawFd, Target};

/// The exit code for a process that ends as `status` says its child did: the child's code, or 128
/// plus the signal that ended it, as a shell reports one.
pub fn exit_code(status: ExitStatus) -> ExitCode {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        match (status.code(), status.signal()) {
            (Some(code), _) => ExitCode::from(code as u8),
            (None, Some(signal)) => ExitCode::from(128u8.wrapping_add(signal as u8)),
            (None, None) => ExitCode::FAILURE,
        }
    }
    #[cfg(not(unix))]
    {
        status
            .code()
            .map_or(ExitCode::FAILURE, |code| ExitCode::from(code as u8))
    }
}

/// An error [`run`] returns after the child may have started: the namespace's first process
/// could not be waited for. The namespace is stopped before [`run`] returns.
#[derive(Debug)]
struct MayHaveRun(String);

impl std::fmt::Display for MayHaveRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MayHaveRun {}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn after_start(message: String) -> std::io::Error {
    std::io::Error::other(MayHaveRun(message))
}

/// Whether `error`, returned by [`run`], came after the child may have started. Every other
/// error [`run`] returns ran nothing.
pub fn may_have_run(error: &std::io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<MayHaveRun>())
}

/// The first argument that makes [`inner_main`] take over: the launcher passes it to itself.
pub const INNER_ARG: &str = "__netns-run-inner";

/// The exit code of the launcher's half inside the namespace when a step there fails (EX_SOFTWARE);
/// [`run`] returns that step's error instead of this code.
pub const EXIT_SETUP: u8 = 70;

/// Runs `argv` in the namespace `spec` describes and returns how it ended.
///
/// - `argv[0]` is found on the `PATH` the child gets, as [`std::process::Command`] finds it.
/// - `env` is set on top of the environment this process has; the child inherits the rest.
/// - The child gets the signal mask the calling thread has, and SIGTERM, SIGINT, SIGHUP or
///   SIGQUIT ignored when this process ignores it now, as an exec in place would have left them.
/// - The child gets descriptors 0, 1 and 2 as this process has them, and no other.
///
/// The calling thread blocks until the child ends; it must not be inside a Tokio runtime (this
/// starts one of its own), and must live until `run` returns, since `unshare` gets SIGKILL when
/// the thread that started it ends. While it runs, SIGTERM, SIGINT, SIGHUP and SIGQUIT sent to
/// this process are passed on to the child's process group, each once within a second; the
/// handlers stay installed after `run` returns. Run it in a process whose job is to run the
/// child.
///
/// Errors, none of which ran the child unless [`may_have_run`] says so:
///
/// - [`std::io::ErrorKind::PermissionDenied`]: this process runs as root (effective uid 0) or
///   holds a capability;
/// - [`std::io::ErrorKind::InvalidInput`]: the spec or `argv` cannot be followed (no argv, a
///   port twice or 0, a mask that does not exist or is `/`, a working folder that is a mask or
///   under one, a target that is not a socket);
/// - [`std::io::ErrorKind::Unsupported`]: not Linux;
/// - any other kind: a step of making the namespace failed; the message says which (the
///   kernel's own error when it refused, such as user namespaces being off). [`may_have_run`]
///   is true for the one that comes after the child may have started.
///
/// `Ok` carries the child's status. A child that could not be executed (not found, not
/// executable) is reported as a shell does: status 127 or 126, after a line on standard error.
pub fn run(
    spec: &NetnsSpec,
    argv: &[OsString],
    env: &[(OsString, OsString)],
) -> std::io::Result<ExitStatus> {
    #[cfg(target_os = "linux")]
    {
        outer::run(spec, argv, env)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (spec, argv, env);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!(
                "a network namespace needs Linux (user, network, mount and pid namespaces); this is {}, so nothing was run",
                std::env::consts::OS
            ),
        ))
    }
}

/// Call first in `main`, before any thread starts: when this process is the launcher's half
/// inside a namespace [`run`] made (its first argument is [`INNER_ARG`]), it does that half's
/// work and returns the exit code to end with; otherwise `None`, and nothing was done.
///
/// A binary that calls [`run`] without this gets its own `main` started inside the namespace,
/// as its root with every capability over it, until whatever it does fails or ends; [`run`]
/// then reports the namespace failing to start, and the child never runs.
pub fn inner_main() -> Option<ExitCode> {
    let mut args = std::env::args_os();
    args.next();
    if args.next().as_deref() != Some(OsStr::new(INNER_ARG)) {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        Some(inner::main(args.collect()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("netns-run: {INNER_ARG} runs only inside the namespace `run` makes on Linux");
        Some(ExitCode::from(EXIT_SETUP))
    }
}
