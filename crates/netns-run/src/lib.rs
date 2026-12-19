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
//! - [`run`] starts `unshare --user --map-root-user --net --mount --ipc --uts --pid --fork
//!   --mount-proc --kill-child` (util-linux), which starts this binary again inside
//!   ([`inner_main`]). No setuid helper, no capability, no `ip` or `mount` binary.
//! - Inside, the launcher makes mounts private, covers [`BUILT_IN_MASKS`] and
//!   [`NetnsSpec::masks`] with empty private folders, brings `lo` up, listens on
//!   `127.0.0.1:<inner_port>` (and `[::1]` where it can) for each [`Forward`], caps nested
//!   namespaces ([`NetnsSpec::nested_userns`]), gives up every capability, and runs the child in
//!   a process group of its own.
//! - Each connection accepted inside crosses to the launcher outside as a descriptor over a
//!   socket pair the two inherited, so no socket path is visible inside; outside, it goes to the
//!   forward's [`Target`].
//! - It fails closed: when any step fails, the child is never run, in the namespace or out of it,
//!   and [`run`] returns the error.
//! - Off Linux, [`run`] returns [`std::io::ErrorKind::Unsupported`] and runs nothing.

pub mod cli;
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
mod forward;
#[cfg(target_os = "linux")]
mod handover;
#[cfg(target_os = "linux")]
mod inner;
#[cfg(target_os = "linux")]
mod nested;
#[cfg(target_os = "linux")]
mod outer;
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
/// Errors, none of which ran the child:
///
/// - [`std::io::ErrorKind::InvalidInput`]: the spec or `argv` cannot be followed (no argv, a
///   port twice or 0, a mask that does not exist or is `/`, a working folder that is a mask or
///   under one, a target that is not a socket);
/// - [`std::io::ErrorKind::NotFound`]: util-linux `unshare` is not on `PATH`;
/// - [`std::io::ErrorKind::Unsupported`]: not Linux;
/// - any other kind: a step of making the namespace failed; the message says which (`unshare`'s
///   own message when it refused, such as user namespaces being off).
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
/// A binary that calls [`run`] without this gets its own `main` started inside, which [`run`]
/// reports as the namespace failing to start; the child never runs.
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
