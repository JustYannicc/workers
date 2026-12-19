//! `egress-run --unrouted`: a worker the definition says is never routed, started without
//! waiting for the assignments file (one the tailscale worker starts after), but never against
//! a file that has an assignment for it.

use std::path::Path;
use std::process::ExitCode;

use super::{EXIT_REFUSED, Plan, checks, exec, plan, say};
use crate::egress::assignments::{file, traffic};

/// `--unrouted`: runs the line in place, without waiting for the file. When the file is there
/// and has an assignment for this worker (`III_WORKER_NAME`), it refuses instead (exit 78), and
/// records the refusal where `assignments::list` reads it: a route, or one that cannot be
/// followed (a held-back or removed route among them), since the definition says the worker is
/// never routed and the file says it should be. The one assignment it starts is one whose
/// error is that the worker is listed in `egress.unroutable` (by its `error_kind`), which is
/// what an unrouted worker's assignment becomes.
///
/// `assignments` is the file the generated wrap names. A file missing there runs (and clears an
/// earlier refusal), so a lost file never holds up the boot; one there that cannot be read (damaged, a symlink, another
/// owner, a mode other than `0600`) is refused, since that is tampering or an accident to
/// surface, not a lost file. Without it, the default path is guessed, and a file there that
/// cannot be read runs, saying why. A worker with no name runs as before. Having recorded a
/// refusal, it reads the file once more, and starts the worker if that one lets it: the
/// tailscale worker may have written it after it looked for refusals to restart.
pub fn run(assignments: Option<&Path>, line: &str, mask: u64) -> ExitCode {
    let path = assignments.map_or_else(file::path, Path::to_path_buf);
    let worker = std::env::var("III_WORKER_NAME")
        .ok()
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty());
    let Some(worker) = worker else {
        return exec(line, mask);
    };
    match decide(&path, &worker, assignments.is_some()) {
        Decision::Run => {}
        Decision::Refuse(reason) => {
            let recorded = || {
                let _ = traffic::refused(&path, &worker, &reason);
            };
            if after_refusal(&path, &worker, assignments.is_some(), recorded) != Decision::Run {
                say(&reason);
                return ExitCode::from(EXIT_REFUSED);
            }
        }
    }
    // Started: whatever an earlier launcher recorded no longer holds.
    traffic::not_running(&path, &worker);
    exec(line, mask)
}

/// What an `--unrouted` launcher does once it has refused `worker`: `record` the refusal first,
/// then read the file once more, since one the tailscale worker wrote meanwhile (after it looked
/// for refusals to restart) may let the worker start after all.
pub(super) fn after_refusal(
    path: &Path,
    worker: &str,
    explicit: bool,
    record: impl FnOnce(),
) -> Decision {
    record();
    decide(path, worker, explicit)
}

/// What an `--unrouted` launcher does for `worker` from the file at `path`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Run,
    Refuse(String),
}

/// Reads the file at `path` and decides; `explicit` when the wrap named it with
/// `--assignments`.
pub(super) fn decide(path: &Path, worker: &str, explicit: bool) -> Decision {
    let file = match checks::read(path) {
        Ok(Some(file)) => file,
        Ok(None) => return Decision::Run,
        Err(reason) if explicit => {
            return Decision::Refuse(format!(
                "{reason}; {worker} is started with --unrouted --assignments naming that file, so it is not started without knowing whether it is assigned a route"
            ));
        }
        Err(reason) => {
            say(&format!(
                "{reason}; --unrouted starts {worker} without checking it is not assigned a route"
            ));
            return Decision::Run;
        }
    };
    match plan(worker, &file) {
        Plan::Exec => Decision::Run,
        Plan::Route(way) => Decision::Refuse(format!(
            "{worker} is started with --unrouted, but {} assigns it egress route `{}`; refusing to start it unrouted (take its assignment out, or wrap its run line with --assignments instead of --unrouted)",
            path.display(),
            way.route
        )),
        Plan::Refuse(_) if file.listed_unroutable(worker) => Decision::Run,
        Plan::Refuse(reason) => {
            let why = file
                .assignments
                .get(worker)
                .and_then(|a| a.error.clone())
                .unwrap_or(reason);
            Decision::Refuse(format!(
                "{worker} is started with --unrouted, but {} has an assignment for it, which cannot be followed ({why}); refusing to start it unrouted (take its assignment out, or list it in egress.unroutable)",
                path.display()
            ))
        }
    }
}
