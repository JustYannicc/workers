//! `egress-run --unrouted`: a worker the definition says is never routed, started without
//! waiting for the assignments file (one the tailscale worker starts after), but never against
//! a file that routes it.

use std::path::Path;
use std::process::ExitCode;

use super::{EXIT_REFUSED, Plan, checks, exec, plan, say};
use crate::egress::assignments::{file, traffic};

/// `--unrouted`: runs the line in place, without waiting for the file. When the file is there
/// (`assignments`, else the default path) and gives this worker (`III_WORKER_NAME`) a route, it
/// refuses instead (exit 78), and records the refusal where `assignments::list` reads it: the
/// definition says the worker is never routed, the file says it is, and starting it unrouted
/// would let its traffic out without its route. A file that cannot be read, or a worker with no
/// name, runs as before, saying why it could not check.
pub fn run(assignments: Option<&Path>, line: &str, mask: u64) -> ExitCode {
    let path = assignments.map_or_else(file::path, Path::to_path_buf);
    let worker = std::env::var("III_WORKER_NAME")
        .ok()
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty());
    let Some(worker) = worker else {
        return exec(line, mask);
    };
    let file = match checks::read(&path) {
        Ok(Some(file)) => file,
        Ok(None) => return exec(line, mask),
        Err(reason) => {
            say(&format!(
                "{reason}; --unrouted starts {worker} without checking it is not assigned a route"
            ));
            return exec(line, mask);
        }
    };
    if let Plan::Route(way) = plan(&worker, &file) {
        let reason = format!(
            "{worker} is started with --unrouted, but {} assigns it egress route `{}`; refusing to start it unrouted (take its assignment out, or wrap its run line with --assignments instead of --unrouted)",
            path.display(),
            way.route
        );
        say(&reason);
        let _ = traffic::refused(&path, &worker, &reason);
        return ExitCode::from(EXIT_REFUSED);
    }
    traffic::not_running(&path, &worker);
    exec(line, mask)
}
