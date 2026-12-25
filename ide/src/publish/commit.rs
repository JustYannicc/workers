//! The commit: exactly the chosen files, on exactly the commit that was seen,
//! and the person's index as it was when there is none.

use std::collections::BTreeSet;
use std::time::Duration;

use super::act::{broken, clean, failed};
use super::changes::File;
use super::checkout::{Checkout, Place};
use super::git::{HOOKS_TIMEOUT, LOCK_RETRY_MS, git};
use super::texts::subject;
use super::trace::Trace;
use super::wire::{Committed, Stop, StopCode};

pub(super) struct Made {
    pub commit: Committed,
    /// Its files that nobody chose.
    pub unexpected: Vec<String>,
}

/// Commits exactly `files` as they are now, whatever else is staged.
///
/// What a person staged stays theirs until there is a commit. So only new files
/// are made known to git, without their content, and that is taken back when
/// there is none.
pub(super) async fn commit(
    checkout: &Checkout,
    place: &Place,
    files: &[&File],
    message: &str,
) -> Result<Made, Box<Stop>> {
    let no_git = broken(StopCode::CommitFailed, place);
    let new: Vec<&[u8]> = files
        .iter()
        .filter(|file| file.is_new())
        .map(|file| file.raw.as_slice())
        .collect();
    let made = async {
        if !new.is_empty() {
            let known = checkout
                .git
                .write(|| git(&["add", "--intent-to-add"]).files(new.iter().copied()))
                .await
                .map_err(&no_git)?;
            if !known.ok() {
                let why = clean(place, &known.why());
                return Err(failed(
                    StopCode::CommitFailed,
                    "The new files couldn't be added",
                    &why,
                ));
            }
        }
        try_to_commit(checkout, place, files, message).await
    }
    .await;
    if let Err(stop) = made {
        if !new.is_empty() {
            unstage(checkout, place, &new).await;
        }
        return Err(stop);
    }
    let id = made_commit(checkout, place).await?;
    let held = held(checkout, &id).await.map_err(&no_git)?;
    let chosen: BTreeSet<&[u8]> = files.iter().map(|file| file.raw.as_slice()).collect();
    let held: BTreeSet<&[u8]> = names_in(&held).collect();
    // A hook that formats stages its result for this commit alone, and the next
    // one would take the formatting back. That goes for a file, too, whose
    // change a hook took back altogether.
    let taken: Vec<&[u8]> = held.union(&chosen).copied().collect();
    unstage(checkout, place, &taken).await;
    Ok(Made {
        commit: Committed {
            id,
            subject: subject(message),
        },
        unexpected: held
            .difference(&chosen)
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect(),
    })
}

/// Runs the commit, again while another git holds the lock. Each time it looks
/// first: that git may just be switching the branch.
async fn try_to_commit(
    checkout: &Checkout,
    place: &Place,
    files: &[&File],
    message: &str,
) -> Result<(), Box<Stop>> {
    let mut waits = LOCK_RETRY_MS.into_iter();
    loop {
        is_still_here(checkout, place).await?;
        let trace = Trace::new(checkout);
        let commit = git(&["commit", "--quiet", "--only"])
            .files(files.iter().map(|file| file.raw.as_slice()))
            .message(message)
            .timeout(HOOKS_TIMEOUT);
        let output = checkout
            .git
            .run(trace.on(commit))
            .await
            .map_err(broken(StopCode::CommitFailed, place))?;
        // A hook that runs after it can take too long, and the commit is made.
        if output.ok() || trace.ran("post-commit") {
            return Ok(());
        }
        if let Some(stop) = trace.refused(place, &output, "the commit") {
            return Err(stop);
        }
        // The lock comes before the hooks. With one that ran, the word is only
        // in what it said, and it doesn't run twice.
        let again = output.is_locked() && !trace.ran_a_hook();
        match waits.next().filter(|_| again) {
            Some(wait) => tokio::time::sleep(Duration::from_millis(wait)).await,
            None => {
                is_still_here(checkout, place).await?;
                let why = clean(place, &output.why());
                return Err(failed(StopCode::CommitFailed, "git couldn't commit", &why));
            }
        }
    }
}

/// Whether the branch and the commit the run is about are still checked out.
async fn is_still_here(checkout: &Checkout, place: &Place) -> Result<(), Box<Stop>> {
    let no_git = broken(StopCode::CommitFailed, place);
    let branch = checkout.branch().await.map_err(&no_git)?;
    let head = checkout.commit("HEAD").await.map_err(&no_git)?;
    if branch == place.branch && head == place.head {
        return Ok(());
    }
    Err(Box::new(Stop::new(
        StopCode::ChangedMeanwhile,
        "Another branch or commit got in between. Nothing was committed.",
    )))
}

/// The new commit's id, when it stands on the commit and the branch the run is
/// about. Another git can have switched the branch in the same moment.
async fn made_commit(checkout: &Checkout, place: &Place) -> Result<String, Box<Stop>> {
    let no_git = broken(StopCode::CommitFailed, place);
    let line = git(&["rev-list", "--parents", "--max-count=1", "HEAD"]);
    let line = checkout.git.read(line).await.map_err(&no_git)?.line();
    let branch = checkout.branch().await.map_err(&no_git)?;
    let mut ids = line.split(' ');
    let id = ids.next().unwrap_or_default();
    let parents: Vec<&str> = ids.collect();
    let stands_right = parents.iter().copied().eq(place.head.as_deref());
    if stands_right && branch == place.branch {
        return Ok(id.to_string());
    }
    Err(Box::new(Stop::new(
        StopCode::ChangedMeanwhile,
        format!(
            "Another branch or commit got in between, and the new commit may be on {} now. \
             Nothing was pushed.",
            branch.as_deref().unwrap_or("no branch")
        ),
    )))
}

/// The files a commit changes, as git lists them.
async fn held(checkout: &Checkout, commit: &str) -> Result<Vec<u8>, String> {
    let list = git(&[
        "diff-tree",
        "-r",
        "-z",
        "--root",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        "--ignore-submodules=none",
        commit,
    ]);
    Ok(checkout.git.read(list).await?.stdout)
}

fn names_in(list: &[u8]) -> impl Iterator<Item = &[u8]> {
    list.split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
}

/// Puts `files` in the index as they are in the last commit.
async fn unstage(checkout: &Checkout, place: &Place, files: &[&[u8]]) {
    let reset = checkout
        .git
        .write(|| git(&["reset", "--quiet"]).files(files.iter().copied()))
        .await;
    let why = match reset {
        Ok(output) if output.ok() => return,
        Ok(output) => output.why(),
        Err(why) => why,
    };
    tracing::warn!(why = %clean(place, &why), "the index couldn't be put right");
}
