//! `tailscale egress-run -- <command…>`: starts a worker where its egress assignment says.
//!
//! Compose starts every worker as `sh -c <run line>`, and the run line is wrapped as
//! `tailscale egress-run -- <original command>`. The launcher reads the worker's name from
//! `III_WORKER_NAME` and its assignment from the worker's file
//! (`egress-assignments.json`, [`crate::egress::assignments::file`]):
//!
//! - No assignment (no name, no file, the name not in it): the command replaces the launcher
//!   (`exec`), with the same pid, environment and process tree as without it.
//! - Assigned, but its route is not in the file, or the file cannot be read: it refuses to start
//!   (exit 78), and never starts the worker unrouted.
//! - Assigned: the command runs in a user and network namespace of its own ([`netns`], Linux),
//!   whose only reachable addresses are the engine's port and the route's gates, on its own
//!   loopback at the same port numbers, with the proxy variables set ([`proxy_env`]).
//!
//! A single argument is a shell command line, run with `/bin/sh -c`, as Compose would; several
//! are a program and its arguments, run as they are.

// The bridges and the process helpers run only on Linux, in the namespace; their tests run on
// any Unix.
#[cfg(all(unix, any(target_os = "linux", test)))]
mod bridge;
#[cfg(target_os = "linux")]
mod netns;
#[cfg(all(unix, any(target_os = "linux", test)))]
mod process;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::egress::assignments::file::{self, Ports};

/// Refused: the worker's assignment cannot be followed (EX_CONFIG).
pub const EXIT_REFUSED: u8 = 78;
/// The namespace could not be set up (EX_SOFTWARE).
pub const EXIT_SETUP: u8 = 70;
/// The command could not be run, as a shell answers.
pub const EXIT_CANNOT_RUN: u8 = 126;
pub const EXIT_NOT_FOUND: u8 = 127;

/// The engine's address when `III_URL` is not set, as the SDK has it.
const DEFAULT_ENGINE_URL: &str = "ws://127.0.0.1:49134";

#[derive(clap::Args, Debug)]
pub struct RunArgs {
    /// The assignments file. Default: `$III_TAILSCALE_EGRESS_ASSIGNMENTS`, else
    /// `egress-assignments.json` in the tailscale worker's state folder.
    #[arg(long)]
    pub assignments: Option<PathBuf>,
    /// The command. One argument runs with `/bin/sh -c`; several run as they are.
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

/// What the outer launcher hands the one inside the namespace.
#[derive(clap::Args, Debug)]
pub struct InnerArgs {
    /// The private folder of the outer launcher's sockets, one `<port>.sock` per port.
    #[arg(long)]
    pub sockets: PathBuf,
    /// The ports to serve on the namespace's loopback.
    #[arg(long, value_delimiter = ',', required = true)]
    pub ports: Vec<u16>,
    /// The SOCKS5 gate's port.
    #[arg(long)]
    pub socks5: u16,
    /// The HTTP proxy gate's port.
    #[arg(long)]
    pub http: u16,
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

/// What the launcher does for a worker.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// Not routed: run the command in place.
    Exec,
    /// Routed through `route`'s gates at `ports`.
    Route { route: String, ports: Ports },
    /// Not started, for this reason.
    Refuse(String),
}

/// Reads the plan for `worker` from the file at `path`.
pub fn plan(worker: Option<&str>, path: &Path) -> Plan {
    let Some(worker) = worker.map(str::trim).filter(|w| !w.is_empty()) else {
        return Plan::Exec;
    };
    // The tailscale worker serves the routes and is never routed; it starts even when the file
    // it writes is damaged.
    if worker == crate::api::WORKER_NAME {
        return Plan::Exec;
    }
    let file = match file::read(path) {
        Ok(Some(file)) => file,
        Ok(None) => return Plan::Exec,
        Err(error) => {
            return Plan::Refuse(format!(
                "{error}; refusing to start {worker} without knowing its way out"
            ));
        }
    };
    match file.way_out(worker) {
        None => Plan::Exec,
        Some(Err(reason)) => Plan::Refuse(reason),
        Some(Ok((assignment, ports))) => Plan::Route {
            route: assignment.route.clone(),
            ports,
        },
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

/// The variables a routed command gets: its proxies are the route's gates, the engine (on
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

/// The command to run: one argument through `/bin/sh -c`, several as they are.
pub fn command_for(command: &[String]) -> std::process::Command {
    match command {
        [line] => {
            let mut shell = std::process::Command::new("/bin/sh");
            shell.arg("-c").arg(line);
            shell
        }
        [program, args @ ..] => {
            let mut direct = std::process::Command::new(program);
            direct.args(args);
            direct
        }
        [] => std::process::Command::new("/bin/sh"),
    }
}

fn say(message: &str) {
    eprintln!("tailscale egress-run: {message}");
}

/// `tailscale egress-run`.
pub fn run(args: RunArgs) -> ExitCode {
    let worker = std::env::var("III_WORKER_NAME").ok();
    let path = args.assignments.unwrap_or_else(file::path);
    match plan(worker.as_deref(), &path) {
        Plan::Exec => exec(&args.command),
        Plan::Refuse(reason) => {
            say(&reason);
            ExitCode::from(EXIT_REFUSED)
        }
        Plan::Route { route, ports } => {
            let worker = worker.unwrap_or_default();
            let engine = match engine_port(std::env::var("III_URL").ok().as_deref()) {
                Ok(port) => port,
                Err(reason) => {
                    say(&format!("{reason}; refusing to start {worker} unrouted"));
                    return ExitCode::from(EXIT_REFUSED);
                }
            };
            routed(&worker, &route, ports, engine, &args.command)
        }
    }
}

#[cfg(target_os = "linux")]
fn routed(worker: &str, route: &str, ports: Ports, engine: u16, command: &[String]) -> ExitCode {
    netns::run_outer(worker, route, ports, engine, command)
}

#[cfg(not(target_os = "linux"))]
fn routed(worker: &str, route: &str, _: Ports, _: u16, _: &[String]) -> ExitCode {
    say(&format!(
        "{worker} is assigned to egress route `{route}`, and routing a worker needs Linux (user and network namespaces); refusing to start it unrouted"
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

/// Replaces this process with the command.
#[cfg(unix)]
fn exec(command: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt;
    let error = command_for(command).exec();
    say(&format!("could not run `{}`: {error}", command[0]));
    ExitCode::from(if error.kind() == std::io::ErrorKind::NotFound {
        EXIT_NOT_FOUND
    } else {
        EXIT_CANNOT_RUN
    })
}

#[cfg(not(unix))]
fn exec(command: &[String]) -> ExitCode {
    match command_for(command).status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            say(&format!("could not run `{}`: {error}", command[0]));
            ExitCode::from(EXIT_NOT_FOUND)
        }
    }
}

#[cfg(test)]
mod tests;
