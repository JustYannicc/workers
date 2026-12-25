//! The script a project runs when a chat is done (`on_done: true`).
//!
//! `session::archive` marks a root conversation with `metadata.archived_at` and
//! calls `session::on-meta-updated`. The harness observes that and runs the
//! script once in the chat's folder, when that folder is in a git worktree of
//! its own; a chat in the main checkout is left alone. While another open chat
//! works in the same worktree, the script waits for the last one: archiving
//! that one runs it. While an agent still works in that folder, whichever
//! chat's it is, the script waits for the end.
//!
//! The command is the project record's, never a file's in the repository, and
//! runs only when a person said yes to it (`confirmed_scripts`). Its output can hold secrets: the harness
//! neither reads nor logs it. Whatever the script does, the chat is archived.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{Capture, IIIClient, Source};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::chat_folders::{CALL_TIMEOUT_MS, archived_at, call, rev_parse, turn_runs};
use crate::clients::session::SessionSummary;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::projects::{is_root, session_root, with_descendants};
use crate::observed::{Delivered, delivered_event};
use crate::observers::Kept;
use crate::projects::{METADATA_KEY, Project, folder_contains, project_and_folder_of};

mod claims;
pub(crate) use claims::{SCOPE, forget};

pub const ON_ARCHIVED_ID: &str = "harness::on-session-archived";
const ON_ARCHIVED_DESC: &str =
    "Internal: run a project's on_done script when a chat of it is archived. Not called directly.";
pub const ON_FINISHED_ID: &str = "harness::on-done-script-finished";
const ON_FINISHED_DESC: &str =
    "Internal: log how a project's on_done script ended. Not called directly.";

const ON_META_UPDATED_FN: &str = "session::on-meta-updated";
const ON_JOB_FINISHED_FN: &str = "shell::on-job-finished";
const EXEC_BG_FN: &str = "shell::exec_bg";
pub(crate) const JOBS_FN: &str = "shell::list";
/// The start of each run's job id, by which its end is told from other jobs'.
const JOB_PREFIX: &str = "done-script-";
/// The folders a script is told, named as the console's scripts have them.
const WORKTREE_DIR_ENV: &str = "III_WORKTREE_DIR";
const PROJECT_DIR_ENV: &str = "III_PROJECT_DIR";
/// How soon a chat that still works is looked at again. Each pause is twice the
/// one before, up to the longest, and all of them together have an end.
const LOOK_AGAIN: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 5_000 });
const LONGEST_PAUSE: Duration = Duration::from_millis(if cfg!(test) { 40 } else { 60_000 });
const WAIT_AT_MOST: Duration = Duration::from_millis(if cfg!(test) { 800 } else { 1_800_000 });

/// What is read of `session::on-meta-updated`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct MetaUpdatedEvent {
    pub session_id: String,
    #[serde(default)]
    pub metadata: Option<Map<String, Value>>,
    /// When the write was made, epoch ms.
    pub timestamp: i64,
}

/// What is read of `shell::on-job-finished`: never the command.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct JobFinishedEvent {
    pub job_id: String,
    pub status: String,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DoneScriptAck {
    /// Whether a chat was archived just now, or a script's end logged.
    pub ok: bool,
}

pub(crate) fn register(iii: &Arc<IIIClient>, deps: &Arc<Deps>) {
    use crate::functions::register_internal;
    register_internal(
        iii,
        deps,
        ON_ARCHIVED_ID,
        ON_ARCHIVED_DESC,
        |d, r| async move { Ok::<_, HarnessError>(on_meta_updated(&d, r)) },
    );
    register_internal(
        iii,
        deps,
        ON_FINISHED_ID,
        ON_FINISHED_DESC,
        |_, r| async move { Ok::<_, HarnessError>(on_job_finished(r)) },
    );
}

/// Observe both events for the worker's lifetime.
pub fn observe(iii: &IIIClient) -> [Kept; 2] {
    let archived = json!({ "input.session_metadata.archived_at": { "$exists": true } });
    let ended = json!({ "input.job_id": { "$prefix": JOB_PREFIX } });
    [
        (ON_META_UPDATED_FN, archived, ON_ARCHIVED_ID),
        (ON_JOB_FINISHED_FN, ended, ON_FINISHED_ID),
    ]
    .map(|(source, filters, target)| {
        let iii = iii.clone();
        crate::observers::keep(move || {
            let handle = iii.observe(
                Source::function(source)
                    .filters(filters.clone())
                    .capture([Capture::Output]),
                target,
            );
            crate::configuration::log_failure(&handle, source);
            handle
        })
    })
}

/// The write that archives a chat. Every later write to it (a new title, say)
/// says it is archived too. Only the one that archived it carries that very
/// time; an import, which names an earlier one, runs nothing.
fn archiving(delivered: Delivered<MetaUpdatedEvent>) -> Option<MetaUpdatedEvent> {
    delivered_event(delivered)
        .filter(|event| archived_at(event.metadata.as_ref()) == Some(event.timestamp))
}

fn on_meta_updated(deps: &Deps, delivered: Delivered<MetaUpdatedEvent>) -> DoneScriptAck {
    let Some(event) = archiving(delivered) else {
        return DoneScriptAck { ok: false };
    };
    // On its own: a chat that still works is waited for.
    let deps = deps.clone();
    tokio::spawn(async move {
        let session_id = &event.session_id;
        if let Err(error) = run(&deps, session_id, event.timestamp).await {
            tracing::warn!(%session_id, %error, "a chat's done script did not run");
        }
    });
    DoneScriptAck { ok: true }
}

/// Go on waiting for the chats an earlier run of a harness waited for: their
/// event comes only once.
pub async fn resume(deps: &Deps) {
    match claims::waiting(deps).await {
        Ok(rows) => {
            for row in rows {
                let deps = deps.clone();
                tokio::spawn(async move { go_on(&deps, &row).await });
            }
        }
        Err(error) => {
            tracing::warn!(%error, "the done scripts that were waiting can't be read");
        }
    }
}

async fn go_on(deps: &Deps, row: &claims::Row) {
    let (session_id, at) = (&row.session_id, row.archived_at);
    // Whatever came of it, it is not tried at the next start again.
    let done = match run(deps, session_id, at).await {
        Ok(_) => claims::settle(deps, session_id, at).await.map(|_| ()),
        Err(error) => Err(error),
    };
    if let Err(error) = done {
        tracing::warn!(%session_id, %error, "a chat's done script did not run");
    }
}

fn on_job_finished(delivered: Delivered<JobFinishedEvent>) -> DoneScriptAck {
    let Some(job) = delivered_event(delivered).filter(|j| j.job_id.starts_with(JOB_PREFIX)) else {
        return DoneScriptAck { ok: false };
    };
    let JobFinishedEvent {
        job_id,
        status,
        exit_code,
        duration_ms,
    } = job;
    if status == "finished" && exit_code == Some(0) {
        tracing::info!(%job_id, duration_ms, "a chat's done script ended");
    } else {
        tracing::warn!(%job_id, %status, ?exit_code, duration_ms, "a chat's done script failed");
    }
    DoneScriptAck { ok: true }
}

/// Run the script for the chat archived at `at`; whether one was started. What
/// the chat is comes from its stored session, not from the event.
async fn run(deps: &Deps, session_id: &str, at: i64) -> Result<bool, HarnessError> {
    let session = deps.session().await;
    let Some(chat) = session.summary(session_id).await? else {
        return Ok(false);
    };
    // Unarchived again by now, or archived once more: that one has its event.
    if !is_root(&chat) || archived_at(chat.metadata.as_ref()) != Some(at) {
        return Ok(false);
    }
    let Some(folder) = session_root(&chat) else {
        return Ok(false);
    };
    let cfg = deps.cfg().await;
    let projects = deps.projects.list(&cfg.projects_file_path).await?.projects;
    let Some(project) = project_of_chat(&chat, folder, &projects) else {
        return Ok(false);
    };
    let Some(script) = done_script(project) else {
        return Ok(false);
    };
    let Some(command) = script["command"].as_str() else {
        return Ok(false);
    };
    match crate::confirmed_scripts::is_confirmed(deps, project, script).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!(session_id, project = %project.id, "a chat's done script is skipped: no person said yes to its command yet");
            return Ok(false);
        }
        Err(error) => {
            tracing::warn!(session_id, project = %project.id, %error, "a chat's done script is skipped: whether a person said yes to it can't be read");
            return Ok(false);
        }
    }
    let Some(place) = linked_worktree(deps, folder, project).await else {
        return Ok(false);
    };
    let mut now = standing(deps, session_id, at, &place).await?;
    let (mut pause, mut waited) = (LOOK_AGAIN, Duration::ZERO);
    if matches!(now, Standing::Works) {
        claims::wait(deps, session_id, at).await?;
    }
    while matches!(now, Standing::Works) && waited < WAIT_AT_MOST {
        tokio::time::sleep(pause).await;
        waited += pause;
        pause = (pause * 2).min(LONGEST_PAUSE);
        now = standing(deps, session_id, at, &place).await?;
    }
    // The wait can be long: a yes taken back, or a script changed since then,
    // which drops its yes, counts.
    let confirmed = matches!(now, Standing::Done)
        && crate::confirmed_scripts::is_confirmed(deps, project, script).await?;
    let why = match now {
        Standing::Done if confirmed => None,
        Standing::Done => Some("the yes to it is gone"),
        Standing::Works => Some("an agent goes on working in its folder"),
        Standing::Shared => {
            Some("another chat works in the same worktree, whose archiving runs it")
        }
        Standing::Back => Some("the chat is out of the archive again"),
    };
    if let Some(why) = why {
        tracing::info!(session_id, why, "a chat's done script does not run");
        if !waited.is_zero() {
            claims::settle(deps, session_id, at).await?;
        }
        return Ok(false);
    }
    // Several harnesses can have waited: one takes it.
    if !claims::settle(deps, session_id, at).await? {
        return Ok(false);
    }
    // The IDE worker refuses a job id it knows, so it runs none twice either.
    let job = json!({
        "job_id": format!("{JOB_PREFIX}{session_id}-{at}"),
        "command": "sh",
        "args": ["-c", command],
        "cwd": folder,
        "env": { WORKTREE_DIR_ENV: place.worktree, PROJECT_DIR_ENV: place.project },
    });
    match call(deps, EXEC_BG_FN, job, CALL_TIMEOUT_MS).await {
        Ok(_) => {
            tracing::info!(session_id, project = %project.id, "a chat's done script started");
            Ok(true)
        }
        Err(error) => {
            tracing::warn!(session_id, project = %project.id, %error, "a chat's done script did not start");
            Ok(false)
        }
    }
}

/// What the script of a chat has to go by.
enum Standing {
    /// Archived, and nobody works in its folder.
    Done,
    /// Archived, but a turn of it, of one of its sub-agents or side chats, or of
    /// any other session in its worktree still runs.
    Works,
    /// Another chat needs the worktree.
    Shared,
    /// Unarchived, archived once more since, or deleted.
    Back,
}

async fn standing(
    deps: &Deps,
    session_id: &str,
    at: i64,
    place: &Place,
) -> Result<Standing, HarnessError> {
    let all = deps.session().await.list_summaries(None).await?;
    let chat = all.iter().find(|session| session.session_id == session_id);
    let Some(chat) = chat.filter(|chat| archived_at(chat.metadata.as_ref()) == Some(at)) else {
        return Ok(Standing::Back);
    };
    if all.iter().any(|other| holds(other, chat, at, place)) {
        return Ok(Standing::Shared);
    }
    let mut may_work: BTreeSet<String> = with_descendants(&[session_id.to_string()], &all)
        .into_iter()
        .collect();
    // An archived chat that shares the worktree, or a sub-agent of another one.
    let inside = |session: &&SessionSummary| {
        session_root(session)
            .is_some_and(|root| crate::subagent::is_within(root, &[&place.worktree]))
    };
    let others = all.iter().filter(inside);
    may_work.extend(others.map(|session| session.session_id.clone()));
    for id in may_work {
        if turn_runs(deps, &id).await? {
            return Ok(Standing::Works);
        }
    }
    Ok(Standing::Done)
}

/// The chats whose done script still runs. An error when that can't be told.
pub(crate) async fn running(deps: &Deps) -> Result<BTreeSet<String>, Error> {
    let list = call(deps, JOBS_FN, json!({}), CALL_TIMEOUT_MS).await?;
    let jobs = list["jobs"]
        .as_array()
        .ok_or_else(|| Error::Serde(format!("{JOBS_FN} answered no jobs")))?;
    let running = jobs.iter().filter(|job| job["status"] == json!("running"));
    let chats = running.filter_map(|job| {
        let run = job["id"].as_str()?.strip_prefix(JOB_PREFIX)?;
        Some(run.rsplit_once('-')?.0.to_string())
    });
    Ok(chats.collect())
}

/// The project a chat belongs to: its own mark, else its folder's.
fn project_of_chat<'a>(
    chat: &SessionSummary,
    folder: &str,
    projects: &'a [Project],
) -> Option<&'a Project> {
    match chat.meta_str(METADATA_KEY) {
        // `"none"` is no project's id.
        Some(id) => projects.iter().find(|project| project.id == id),
        None => crate::projects::project_of(folder, projects),
    }
}

fn done_script(project: &Project) -> Option<&Value> {
    let done = |script: &&Value| script["on_done"] == json!(true);
    project.scripts.iter().find(done)
}

/// Whether `other` still needs the worktree the script of `chat` may take
/// down: an open chat in it, or one archived after `chat`, whose own archiving
/// runs the script for both.
fn holds(other: &SessionSummary, chat: &SessionSummary, at: i64, place: &Place) -> bool {
    if other.session_id == chat.session_id || !is_root(other) {
        return false;
    }
    let leaves_later = archived_at(other.metadata.as_ref()).is_none_or(|later| {
        (later, &other.session_id) > (at, &chat.session_id)
            && other.meta_str(METADATA_KEY) == chat.meta_str(METADATA_KEY)
    });
    leaves_later
        && session_root(other)
            .is_some_and(|root| crate::subagent::is_within(root, &[&place.worktree]))
}

/// The folders a script runs with.
#[derive(Debug, PartialEq, Eq)]
struct Place {
    /// The top of the chat's worktree.
    worktree: String,
    /// The project's folder in the main checkout.
    project: String,
}

/// Where the script runs, when `folder` is in a linked git worktree. `None`
/// in a main checkout, in no repository, and for a folder that is gone.
async fn linked_worktree(deps: &Deps, folder: &str, project: &Project) -> Option<Place> {
    match rev_parse(deps, folder).await {
        Ok(git) => place(folder, &git?, project),
        Err(error) => {
            tracing::warn!(%folder, %error, "a chat's done script is skipped: its folder cannot be read");
            None
        }
    }
}

/// [`Place`] from git's answer, as the console finds it for the scripts it
/// runs: the project's own folder in the main checkout, or that whole checkout
/// when the project has none inside it.
fn place(folder: &str, git: &str, project: &Project) -> Option<Place> {
    let mut lines = git.lines();
    let (top, common, own) = (lines.next()?, lines.next()?, lines.next()?);
    if top.is_empty() || own == common {
        return None;
    }
    let below = match lines.next().unwrap_or_default().trim_end_matches('/') {
        "" => String::new(),
        prefix => format!("/{prefix}"),
    };
    // Git resolves links; the chat's folder is as the person picked it.
    let worktree = folder.trim_end_matches('/').strip_suffix(below.as_str());
    // A bare repository has no main checkout: this one stands for it.
    let main = common.strip_suffix("/.git").unwrap_or(top);
    let in_main = format!("{main}{below}");
    let listed = project_and_folder_of(&in_main, std::slice::from_ref(project));
    let own_folder = listed.map(|(_, folder)| folder);
    Some(Place {
        worktree: worktree.unwrap_or(top).to_string(),
        project: own_folder
            .filter(|folder| folder_contains(main, folder))
            .unwrap_or(main)
            .to_string(),
    })
}

#[cfg(test)]
#[path = "done_script_tests.rs"]
mod tests;
