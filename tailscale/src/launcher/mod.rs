//! `tailscale egress-run`: starts a worker where its egress assignment says.
//!
//! Compose starts every worker as `sh -c <run line>`, and a deployment's definition wraps every run
//! line ([`wrap`]) as `tailscale egress-run --assignments <file> -- '<run line>'`: the whole run
//! line as ONE argument, run with `sh -c` (`sh` from `PATH`) as Compose would. The tailscale worker's own run
//! line is wrapped with `--self` instead, and runs in place without reading anything. The
//! launcher reads the worker's name from `III_WORKER_NAME` and its assignment from the file the
//! tailscale worker writes ([`crate::egress::assignments::file`]):
//!
//! - No assignment: the run line replaces the launcher (`exec`), with the same pid, environment,
//!   process tree and signal mask as without it ([`sigmask`]).
//! - No file yet: it waits up to 120 s for the tailscale worker to write one, then exits 75.
//! - A file it cannot read, an assignment it cannot follow, no `III_WORKER_NAME`: it refuses to
//!   start (exit 78), and never starts the worker unrouted.
//! - Assigned: the run line runs in user, network, mount, IPC, UTS and pid namespaces of its own
//!   ([`netns`], Linux), whose only reachable addresses are the engine's port and the worker's
//!   proxy front, which sends each connection to an allowed destination or the route's gate
//!   ([`front`]).

#[cfg(target_os = "linux")]
mod channel;
#[cfg(target_os = "linux")]
mod confine;
pub mod front;
mod gate_owner;
#[cfg(target_os = "linux")]
mod netns;
// Its tests run on any Unix.
#[cfg(all(unix, any(target_os = "linux", test)))]
mod process;
#[cfg(unix)]
mod sigmask;
pub mod wrap;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crate::egress::assignments::file::{self, AssignmentsFile, WayOut};

/// The wrap line is wrong: no `--assignments`, or the run line in several arguments (EX_USAGE).
pub const EXIT_USAGE: u8 = 64;
/// The namespace could not be set up (EX_SOFTWARE).
pub const EXIT_SETUP: u8 = 70;
/// The assignments file did not appear in time (EX_TEMPFAIL).
pub const EXIT_NO_FILE: u8 = 75;
/// Refused: the worker's assignment cannot be followed (EX_CONFIG).
pub const EXIT_REFUSED: u8 = 78;
/// The command could not be run, as a shell answers.
pub const EXIT_CANNOT_RUN: u8 = 126;
pub const EXIT_NOT_FOUND: u8 = 127;

/// The engine's address when `III_URL` is not set, as the SDK has it.
const DEFAULT_ENGINE_URL: &str = "ws://127.0.0.1:49134";

/// How long the launcher waits for the assignments file.
pub const FILE_WAIT: Duration = Duration::from_secs(120);
/// For tests only: waits this many seconds instead (at most 120).
pub const FILE_WAIT_ENV: &str = "III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS";

#[derive(clap::Args, Debug)]
pub struct RunArgs {
    /// The assignments file the tailscale worker writes. Required, except with `--self`.
    #[arg(long, value_name = "FILE", conflicts_with = "own")]
    pub assignments: Option<PathBuf>,
    /// The tailscale worker's own run line: run it in place, reading nothing.
    #[arg(long = "self", id = "own")]
    pub own: bool,
    /// A path to hide inside a routed worker's namespace, under an empty folder (or `/dev/null`
    /// for a file). Repeatable; it must exist.
    #[arg(long = "mask", value_name = "PATH")]
    pub masks: Vec<PathBuf>,
    /// The run line, as ONE argument, run with `sh -c`.
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

/// What the outer launcher hands the one inside the namespace.
#[derive(clap::Args, Debug)]
pub struct InnerArgs {
    /// The inherited socket to the outer launcher.
    #[arg(long)]
    pub channel: i32,
    /// The inherited standard error the worker writes to.
    #[arg(long)]
    pub stderr: i32,
    /// The engine's port, served on the namespace's loopback.
    #[arg(long)]
    pub engine: u16,
    /// The worker's SOCKS5 proxy port, served on the namespace's loopback.
    #[arg(long)]
    pub socks5: u16,
    /// The worker's HTTP proxy port, served on the namespace's loopback.
    #[arg(long)]
    pub http: u16,
    /// Paths to hide besides the built-in ones.
    #[arg(long = "mask")]
    pub masks: Vec<PathBuf>,
    /// The signal mask the outer launcher was started with, as bits, for the worker.
    #[arg(long, default_value_t = 0)]
    pub sigmask: u64,
    /// Which of SIGTERM, SIGINT, SIGHUP and SIGQUIT the outer launcher was started ignoring, as
    /// bits, ignored again in the worker.
    #[arg(long, default_value_t = 0)]
    pub ignored: u64,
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

/// Why the file could not be read.
#[derive(Debug, PartialEq, Eq)]
pub enum NoFile {
    /// It did not appear within the wait.
    Missing(String),
    /// It cannot be read, or is not an assignments file.
    Damaged(String),
}

/// Reads the file at `path`, waiting up to `wait` for it to appear.
pub fn wait_for_file(path: &Path, wait: Duration) -> Result<AssignmentsFile, NoFile> {
    let deadline = Instant::now() + wait;
    loop {
        match file::read(path) {
            Ok(Some(file)) => return Ok(file),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Ok(None) => {
                return Err(NoFile::Missing(format!(
                    "{} does not exist after {} s; the tailscale worker writes it",
                    path.display(),
                    wait.as_secs()
                )));
            }
            Err(error) => return Err(NoFile::Damaged(error)),
        }
    }
}

fn file_wait() -> Duration {
    std::env::var(FILE_WAIT_ENV)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map_or(FILE_WAIT, |s| Duration::from_secs(s).min(FILE_WAIT))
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

fn say(message: &str) {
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
    /// The signal mask the launcher was started with, for the worker ([`sigmask`]).
    pub sigmask: u64,
    /// The handled signals the launcher was started ignoring, for the worker ([`sigmask`]).
    pub ignored: u64,
}

/// `tailscale egress-run`.
pub fn run(args: RunArgs) -> ExitCode {
    // Read first, while they are what the launcher was started with.
    #[cfg(unix)]
    let (mask, ignored) = (sigmask::current(), sigmask::ignored());
    #[cfg(not(unix))]
    let (mask, ignored) = (0, 0);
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
    let Some(path) = args.assignments else {
        say(
            "--assignments <file> is required (the file the tailscale worker writes); only the tailscale worker's own run line says --self instead",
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
    let file = match wait_for_file(&path, file_wait()) {
        Ok(file) => file,
        Err(NoFile::Missing(reason)) => {
            say(&format!(
                "{reason}; refusing to start {worker} without knowing its way out"
            ));
            return ExitCode::from(EXIT_NO_FILE);
        }
        Err(NoFile::Damaged(reason)) => {
            return refuse(&format!(
                "{reason}; refusing to start {worker} without knowing its way out"
            ));
        }
    };
    let way = match plan(&worker, &file) {
        Plan::Exec => {
            crate::egress::assignments::traffic::not_running(&path, &worker);
            return exec(&line, mask);
        }
        Plan::Refuse(reason) => return refuse(&reason),
        Plan::Route(way) => way,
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
    let mut masks = vec![file.state_root.clone()];
    masks.extend(path.parent().map(Path::to_path_buf));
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
        sigmask: mask,
        ignored,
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

/// `tailscale egress-run-inner`, which the outer launcher starts inside the namespace.
#[cfg(target_os = "linux")]
pub fn run_inner(args: InnerArgs) -> ExitCode {
    netns::run_inner(args)
}

#[cfg(not(target_os = "linux"))]
pub fn run_inner(_: InnerArgs) -> ExitCode {
    say("egress-run-inner runs only inside the namespace egress-run makes on Linux");
    ExitCode::from(EXIT_SETUP)
}

/// Replaces this process with the run line, with the signal mask the launcher was started with
/// (`Command` empties it before the exec; [`sigmask::restore`] sets it again after).
#[cfg(unix)]
fn exec(line: &str, mask: u64) -> ExitCode {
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
fn exec(line: &str, _: u64) -> ExitCode {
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
