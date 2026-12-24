//! Where a new worktree's branch starts: the newest commit the remote has of
//! the base branch, or the local one.

use std::path::Path;
use std::time::Duration;

use super::git::{QUICK, git, hold};
use crate::fs::error::FsError;

/// A remote that does not answer by then is treated as unreachable.
const FETCH_LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub struct Start {
    /// What `git worktree add` gets: a commit, or the name as it was given.
    pub rev: String,
    /// The ref it stands for, such as `origin/main`.
    pub name: String,
    pub commit: String,
    /// Something the person should know about this start, in one sentence.
    pub note: Option<String>,
}

struct Tracking {
    remote: String,
    branch: String,
}

/// The branch `origin/HEAD` names, `init.defaultBranch`, `main` or `master`,
/// whichever exists here first. Never just what is checked out: that can be
/// any side branch.
async fn default_branch(repo: &Path) -> Result<Option<String>, FsError> {
    let remote_head = git(
        repo,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
        QUICK,
    )
    .await?;
    let init = git(repo, &["config", "init.defaultBranch"], QUICK).await?;
    let names = [
        remote_head.line().and_then(|l| l.strip_prefix("origin/")),
        init.line(),
        Some("main"),
        Some("master"),
    ];
    for name in names.into_iter().flatten() {
        if exists(repo, &format!("refs/heads/{name}")).await? {
            return Ok(Some(name.to_string()));
        }
    }
    // A clone whose default branch was never checked out.
    Ok(remote_head.line().map(str::to_string))
}

pub async fn exists(repo: &Path, full_ref: &str) -> Result<bool, FsError> {
    let out = git(repo, &["show-ref", "--verify", "--quiet", full_ref], QUICK).await?;
    Ok(out.ok())
}

async fn commit_of(repo: &Path, rev: &str) -> Result<Option<String>, FsError> {
    let spec = format!("{rev}^{{commit}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &spec,
    ];
    Ok(git(repo, &args, QUICK).await?.line().map(str::to_string))
}

/// The remote branch `name` stands for: the one a local branch tracks, the
/// same name on `origin`, or `<remote>/<branch>` spelled out. `None` for a
/// tag, a commit, or a branch that tracks another local one.
async fn tracking(repo: &Path, name: &str) -> Result<Option<Tracking>, FsError> {
    let remotes = git(repo, &["remote"], QUICK).await?.stdout;
    if exists(repo, &format!("refs/heads/{name}")).await? {
        let key = |what: &str| format!("branch.{name}.{what}");
        let remote = git(repo, &["config", &key("remote")], QUICK).await?;
        let merge = git(repo, &["config", &key("merge")], QUICK).await?;
        return Ok(match (remote.line(), merge.line()) {
            (Some("."), _) => None,
            (Some(remote), Some(merge)) if remotes.lines().any(|r| r == remote) => {
                merge.strip_prefix("refs/heads/").map(|branch| Tracking {
                    remote: remote.to_string(),
                    branch: branch.to_string(),
                })
            }
            _ => remotes.lines().any(|r| r == "origin").then(|| Tracking {
                remote: "origin".to_string(),
                branch: name.to_string(),
            }),
        });
    }
    // Remote names may hold slashes, so the longest one that fits wins.
    Ok(remotes
        .lines()
        .filter_map(|remote| {
            let branch = name.strip_prefix(remote)?.strip_prefix('/')?;
            (!branch.is_empty()).then(|| Tracking {
                remote: remote.to_string(),
                branch: branch.to_string(),
            })
        })
        .max_by_key(|t| t.remote.len()))
}

/// The start of a new branch. With `from_remote`, the base branch is fetched
/// first and the remote's commit is used; a remote that cannot be reached
/// leaves what is known here, and the note says so.
pub async fn resolve(repo: &Path, base: Option<&str>, from_remote: bool) -> Result<Start, FsError> {
    let name = match base {
        Some(base) => base.to_string(),
        None => default_branch(repo).await?.unwrap_or_else(|| "HEAD".into()),
    };
    if name.starts_with('-') {
        return Err(FsError::new("S210", format!("{name} is not a commit")));
    }
    if from_remote
        && let Some(tracking) = tracking(repo, &name).await?
        && let Some(start) = fetched(repo, &name, &tracking).await?
    {
        return Ok(start);
    }
    let commit = commit_of(repo, &name).await?.ok_or_else(|| match base {
        Some(_) => FsError::new("S210", format!("{name} is not a commit")),
        None => FsError::new("S223", "the repository has no commit yet"),
    })?;
    Ok(Start {
        rev: name.clone(),
        name,
        commit,
        note: None,
    })
}

/// `None` when the remote has no such branch and none was known here.
async fn fetched(repo: &Path, name: &str, on: &Tracking) -> Result<Option<Start>, FsError> {
    let Tracking { remote, branch } = on;
    let tracking_ref = format!("refs/remotes/{remote}/{branch}");
    let refspec = format!("+refs/heads/{branch}:{tracking_ref}");
    let out = {
        // Chats started at once fetch the same branch, and one would trip
        // over the other's ref lock.
        let _one_at_a_time = hold(repo).await;
        let args = ["fetch", "--quiet", "--no-tags", "--", remote, &refspec];
        git(repo, &args, FETCH_LIMIT).await?
    };
    // Gone on the remote: what is left of it here is old, the local branch counts.
    if !out.ok() && out.stderr.contains("couldn't find remote ref") {
        return Ok(None);
    }
    let Some(commit) = commit_of(repo, &tracking_ref).await? else {
        return Ok(None);
    };
    let shown = format!("{remote}/{branch}");
    let note = if out.ok() {
        unpushed(repo, name, &tracking_ref, &shown).await?
    } else {
        // Not git's own words: a remote's address can hold a password.
        Some(format!(
            "{remote} could not be reached, so this starts from {shown} as it was last fetched."
        ))
    };
    Ok(Some(Start {
        rev: commit.clone(),
        name: shown,
        commit,
        note,
    }))
}

/// Commits of the local base branch the remote does not have stay out of the
/// new worktree; whoever made them should hear it.
async fn unpushed(
    repo: &Path,
    name: &str,
    tracking_ref: &str,
    shown: &str,
) -> Result<Option<String>, FsError> {
    let local = format!("refs/heads/{name}");
    if !exists(repo, &local).await? {
        return Ok(None);
    }
    let range = format!("{tracking_ref}..{local}");
    let out = git(repo, &["rev-list", "--count", &range], QUICK).await?;
    Ok(match out.line() {
        None | Some("0") => None,
        Some("1") => Some(format!(
            "{name} has a commit here that is not in {shown}; the new worktree does not have it."
        )),
        Some(n) => Some(format!(
            "{name} has {n} commits here that are not in {shown}; the new worktree does not have them."
        )),
    })
}
