//! `tailscale egress-run`: starts a worker where its egress assignment says.
//!
//! Compose starts every worker as `sh -c <run line>`, and a deployment's definition wraps every run
//! line ([`wrap`]) as `tailscale egress-run --assignments <file> -- '<run line>'`: the whole run
//! line as ONE argument, run with `sh -c` (`sh` from `PATH`) as Compose would. The tailscale worker's own run
//! line is wrapped with `--self` instead, and a worker that is never routed and must start
//! before the file exists (one the tailscale worker starts after) with `--unrouted
//! --assignments <file>`; both run in place without waiting for the file. `--unrouted` still
//! reads the file when it is there, and refuses (exit 78) a worker it has any assignment for but
//! one listed in `egress.unroutable` ([`unrouted`]), which it records for `assignments::list`.
//! The launcher reads the worker's name from `III_WORKER_NAME` and its assignment from the file
//! the tailscale worker writes ([`crate::egress::assignments::file`]):
//!
//! - No assignment: the run line replaces the launcher (`exec`), with the same pid, environment,
//!   process tree and signal mask as without it ([`sigmask`]).
//! - No file yet, or, for a routed worker, a file that does not record the routes' state folder
//!   it finds (`state_root_id` missing, or another device and inode): it waits up to 120 s for
//!   the tailscale worker to write one that does, reading it again four times a second, then
//!   exits 75 (the second recorded for `assignments::list`).
//! - A file it cannot read (a symlink, not this uid's own, a mode other than `0600`), an
//!   assignment it cannot follow, no `III_WORKER_NAME`: it refuses to start (exit 78), and never
//!   starts the worker unrouted ([`checks`]).
//! - Assigned: the run line runs in user, network, mount, IPC, UTS and pid namespaces of its own
//!   ([`netns`], Linux, made by the `netns-run` crate), whose only reachable addresses are the
//!   engine's port and the worker's proxy front, which sends each connection to an allowed
//!   destination or the route's gate ([`front`]).

pub(crate) mod checks;
pub mod front;
mod gate_owner;
#[cfg(target_os = "linux")]
mod netns;
#[cfg(unix)]
mod sigmask;
mod unrouted;
mod wait;
pub mod wrap;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use wait::file_wait;
pub use wait::{FILE_WAIT, FILE_WAIT_ENV, NoFile, Waited, wait_for_file, wait_for_route};

use crate::egress::assignments::file::{AssignmentsFile, WayOut};
use crate::egress::assignments::traffic;

/// The wrap line is wrong: no `--assignments`, or the run line in several arguments (EX_USAGE).
pub const EXIT_USAGE: u8 = 64;
/// The namespace could not be set up (EX_SOFTWARE).
pub const EXIT_SETUP: u8 = 70;
/// The assignments file did not appear in time, or did not record the routes' state folder the
/// launcher finds (EX_TEMPFAIL).
pub const EXIT_NO_FILE: u8 = 75;
/// Refused: the worker's assignment cannot be followed (EX_CONFIG).
pub const EXIT_REFUSED: u8 = 78;
/// The command could not be run, as a shell answers.
pub const EXIT_CANNOT_RUN: u8 = 126;
pub const EXIT_NOT_FOUND: u8 = 127;

/// The engine's address when `III_URL` is not set, as the SDK has it.
const DEFAULT_ENGINE_URL: &str = "ws://127.0.0.1:49134";

#[derive(clap::Args, Debug)]
pub struct RunArgs {
    /// The assignments file the tailscale worker writes. Required, except with `--self`, and
    /// with `--unrouted`, where it is read only if it is there (and the default path is guessed
    /// without it, more leniently: see `--unrouted`).
    #[arg(long, value_name = "FILE", conflicts_with = "own")]
    pub assignments: Option<PathBuf>,
    /// The tailscale worker's own run line: run it in place, reading nothing.
    #[arg(long = "self", id = "own", conflicts_with = "unrouted")]
    pub own: bool,
    /// A worker that is never routed and must start even before the tailscale worker has written
    /// the file (one it starts after): run it in place without waiting for the file, but refused
    /// when the file is there and has an assignment for it, unless that assignment's error is
    /// that it is listed in `egress.unroutable`. With `--assignments`, a file there that cannot
    /// be read is refused too; without it, at the guessed path, it is not.
    #[arg(long, conflicts_with = "masks")]
    pub unrouted: bool,
    /// A path to hide inside a routed worker's namespace, under an empty folder (or `/dev/null`
    /// for a file). Repeatable; it must exist.
    #[arg(long = "mask", value_name = "PATH")]
    pub masks: Vec<PathBuf>,
    /// The run line, as ONE argument, run with `sh -c`.
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

/// What the launcher does for a worker.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// Not routed: run the command in place.
    Exec,
    /// Routed this way.
    Route(WayOut),
    /// Not started, for this reason.
    Refuse(String),
}

/// What the file says for `worker`.
pub fn plan(worker: &str, file: &AssignmentsFile) -> Plan {
    // The tailscale worker serves the routes and is never routed.
    if worker == crate::api::WORKER_NAME {
        return Plan::Exec;
    }
    match file.way_out(worker) {
        None => Plan::Exec,
        Some(Err(reason)) => Plan::Refuse(reason),
        Some(Ok(way)) => Plan::Route(way),
    }
}

/// The engine's port from `III_URL`, which must be on loopback: inside the namespace only
/// its own loopback exists.
pub fn engine_port(url: Option<&str>) -> Result<u16, String> {
    let raw = url
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .unwrap_or(DEFAULT_ENGINE_URL);
    let parsed = url::Url::parse(raw).map_err(|error| format!("III_URL `{raw}`: {error}"))?;
    if !matches!(parsed.host_str(), Some("127.0.0.1" | "localhost")) {
        return Err(format!(
            "III_URL `{raw}` is not on this host's loopback; a routed worker reaches the engine only at 127.0.0.1"
        ));
    }
    parsed
        .port_or_known_default()
        .ok_or_else(|| format!("III_URL `{raw}` has no port"))
}

/// The variables a routed command gets: its proxies are its proxy front, the engine (on
/// loopback) stays direct.
pub fn proxy_env(socks5: u16, http: u16) -> Vec<(&'static str, String)> {
    let socks = format!("socks5h://127.0.0.1:{socks5}");
    let http = format!("http://127.0.0.1:{http}");
    let direct = "127.0.0.1,localhost".to_string();
    vec![
        ("ALL_PROXY", socks.clone()),
        ("all_proxy", socks),
        ("HTTP_PROXY", http.clone()),
        ("http_proxy", http.clone()),
        ("HTTPS_PROXY", http.clone()),
        ("https_proxy", http),
        ("NO_PROXY", direct.clone()),
        ("no_proxy", direct),
        ("NODE_USE_ENV_PROXY", "1".to_string()),
    ]
}

/// The run line through `sh -c`, as Compose runs it: `sh` from `PATH`, as Compose names it.
pub fn command_for(line: &str) -> std::process::Command {
    let mut shell = std::process::Command::new("sh");
    shell.arg("-c").arg(line);
    shell
}

/// The mask that covers `here`: one of `masks` (real paths) that is `here` or a folder above it.
/// `here` is taken by its real path when it has one.
pub fn under_mask<'a>(here: &Path, masks: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let real = here.canonicalize().unwrap_or_else(|_| here.to_path_buf());
    masks.iter().find(|mask| real.starts_with(mask))
}

/// The one argument that is the run line; several are refused with the quoting rule.
pub fn one_line(command: &[String]) -> Result<&str, String> {
    match command {
        [line] => Ok(line),
        _ => Err(format!(
            "the run line must be ONE argument after `--`, quoted for the shell ({} given): {}",
            command.len(),
            wrap::QUOTING_RULE
        )),
    }
}

pub(crate) fn say(message: &str) {
    eprintln!("tailscale egress-run: {message}");
}

/// Everything a routed start needs.
pub struct Routed {
    pub worker: String,
    pub way: WayOut,
    pub engine: u16,
    pub assignments: PathBuf,
    /// The built-in masks aside: the routes' state, the assignments file's folder, `--mask`.
    pub masks: Vec<PathBuf>,
    pub line: String,
}

/// `tailscale egress-run`.
pub fn run(args: RunArgs) -> ExitCode {
    // Read first, while it is what the launcher was started with. A routed worker gets it, and
    // the ignored signals, from `netns-run`, which reads both as it starts.
    #[cfg(unix)]
    let mask = sigmask::current();
    #[cfg(not(unix))]
    let mask = 0;
    let line = match one_line(&args.command) {
        Ok(line) => line.to_string(),
        Err(reason) => {
            say(&reason);
            return ExitCode::from(EXIT_USAGE);
        }
    };
    if args.own {
        return exec(&line, mask);
    }
    if args.unrouted {
        return unrouted::run(args.assignments.as_deref(), &line, mask);
    }
    let Some(path) = args.assignments else {
        say(
            "--assignments <file> is required (the file the tailscale worker writes); only the tailscale worker's own run line says --self instead, and a worker that is never routed --unrouted",
        );
        return ExitCode::from(EXIT_USAGE);
    };
    let refuse = |reason: &str| {
        say(reason);
        ExitCode::from(EXIT_REFUSED)
    };
    let Some(worker) = std::env::var("III_WORKER_NAME")
        .ok()
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty())
    else {
        return refuse(
            "III_WORKER_NAME is not set, so this worker's assignment cannot be known; refusing to start it",
        );
    };
    // A refusal over the file (missing after the wait, unreadable, or not recording the
    // routes' state folder) is recorded, so the tailscale worker restarts the worker once the
    // file lets it start: nothing else starts it again. Then the file is read once more, since
    // the tailscale worker may have written it after it looked for refusals to restart.
    let record = |reason: &str| {
        let _ = traffic::refused_by(&path, &worker, traffic::Launcher::Routed, reason);
    };
    // Each outcome with the whole reason the launcher gives for it.
    let explained = |outcome: NoFile| match outcome {
        NoFile::Missing(reason) => NoFile::Missing(format!(
            "{reason}; refusing to start {worker} without knowing its way out"
        )),
        NoFile::Damaged(reason) => NoFile::Damaged(format!(
            "{reason}; refusing to start {worker} without knowing its way out"
        )),
        NoFile::StateRoot(reason) => NoFile::StateRoot(format!(
            "{reason}; no file recording the folder there came within {} s, so {worker} is not started (the tailscale worker writes the file again when it starts, and restarts each routed worker whose file changed)",
            file_wait().as_secs()
        )),
        refused @ NoFile::Refused(_) => refused,
    };
    let reason_of = |outcome: &NoFile| match outcome {
        NoFile::Missing(reason)
        | NoFile::Damaged(reason)
        | NoFile::StateRoot(reason)
        | NoFile::Refused(reason) => reason.clone(),
    };
    let waited = match wait_for_route(&path, &worker, file_wait()).map_err(explained) {
        Err(first @ (NoFile::Missing(_) | NoFile::Damaged(_) | NoFile::StateRoot(_))) => {
            record(&reason_of(&first));
            // What the file says now: the first outcome when it is the same kind (its reason
            // names the whole wait), else the new one, with its own code and reason, recorded.
            wait_for_route(&path, &worker, Duration::ZERO).map_err(|now| {
                if std::mem::discriminant(&now) == std::mem::discriminant(&first) {
                    return first;
                }
                let now = explained(now);
                record(&reason_of(&now));
                now
            })
        }
        other => other,
    };
    let (file, way) = match waited {
        Ok(Waited::Exec) => return exec(&line, mask),
        Ok(Waited::Route(file, way)) => (file, way),
        Err(NoFile::Missing(reason) | NoFile::StateRoot(reason)) => {
            say(&reason);
            return ExitCode::from(EXIT_NO_FILE);
        }
        Err(NoFile::Damaged(reason) | NoFile::Refused(reason)) => return refuse(&reason),
    };
    let engine = match engine_port(std::env::var("III_URL").ok().as_deref()) {
        Ok(port) => port,
        Err(reason) => return refuse(&format!("{reason}; refusing to start {worker} unrouted")),
    };
    if [way.ports.socks5_port, way.ports.http_port].contains(&engine) {
        return refuse(&format!(
            "the engine's port {engine} is one of route `{}`'s gate ports; refusing to start {worker} unrouted",
            way.route
        ));
    }
    // The assignments file's folder by its real path: a mask is never followed through a link.
    let folder = match path.canonicalize() {
        Ok(real) => real.parent().map(Path::to_path_buf),
        Err(error) => {
            return refuse(&format!(
                "{}: {error}; refusing to start {worker} unrouted",
                path.display()
            ));
        }
    };
    let mut masks = vec![file.state_root.clone()];
    masks.extend(folder);
    for mask in &args.masks {
        if mask.parent().is_none() {
            say("--mask / would hide everything; name the paths to hide");
            return ExitCode::from(EXIT_USAGE);
        }
    }
    masks.extend(args.masks);
    for mask in &masks {
        if std::fs::symlink_metadata(mask).is_err() {
            return refuse(&format!(
                "{} does not exist, so it cannot be hidden from {worker}; refusing to start it unrouted",
                mask.display()
            ));
        }
    }
    routed(Routed {
        worker,
        way,
        engine,
        assignments: path,
        masks,
        line,
    })
}

#[cfg(target_os = "linux")]
fn routed(routed: Routed) -> ExitCode {
    netns::run_outer(routed)
}

#[cfg(not(target_os = "linux"))]
fn routed(routed: Routed) -> ExitCode {
    say(&format!(
        "{} is assigned to egress route `{}`, and routing a worker needs Linux (user, network, mount and pid namespaces); refusing to start it unrouted",
        routed.worker, routed.way.route
    ));
    ExitCode::from(EXIT_REFUSED)
}

/// Replaces this process with the run line, with the signal mask the launcher was started with
/// (`Command` empties it before the exec; [`sigmask::restore`] sets it again after).
#[cfg(unix)]
pub(crate) fn exec(line: &str, mask: u64) -> ExitCode {
    use std::os::unix::process::CommandExt;
    let mut command = command_for(line);
    // SAFETY: restore is async-signal-safe.
    unsafe {
        command.pre_exec(move || sigmask::restore(mask));
    }
    let error = command.exec();
    say(&format!("could not run sh: {error}"));
    ExitCode::from(if error.kind() == std::io::ErrorKind::NotFound {
        EXIT_NOT_FOUND
    } else {
        EXIT_CANNOT_RUN
    })
}

#[cfg(not(unix))]
pub(crate) fn exec(line: &str, _: u64) -> ExitCode {
    match command_for(line).status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            say(&format!("could not run sh: {error}"));
            ExitCode::from(EXIT_NOT_FOUND)
        }
    }
}

#[cfg(test)]
mod tests;
