//! The commit: exactly the chosen files, on exactly the commit that was seen,
//! and the person's index as it was when there is none.

use std::time::Duration;

use super::act::{broken, clean, failed};
use super::changes::File;
use super::checkout::{Checkout, Place};
use super::git::{HOOKS_TIMEOUT, LOCK_RETRY_MS, git};
use super::texts::subject;
use super::trace::Trace;
use super::wire::{Committed, Stop, StopCode};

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
) -> Result<Committed, Box<Stop>> {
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
            unstage(checkout, place, new.iter().copied()).await;
        }
        return Err(stop);
    }
    let id = made_commit(checkout, place).await?;
    settle(checkout, place, &id).await;
    Ok(Committed {
        id,
        subject: subject(message),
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
        if output.ok() {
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

/// Takes what the commit holds as staged. A hook that formats stages its result
/// for this commit alone, and the next one would take the formatting back.
async fn settle(checkout: &Checkout, place: &Place, commit: &str) {
    let held = git(&[
        "diff-tree",
        "-r",
        "-z",
        "--root",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        commit,
    ]);
    match checkout.git.read(held).await {
        Ok(held) => {
            let names = held.stdout.split(|byte| *byte == 0);
            unstage(checkout, place, names.filter(|name| !name.is_empty())).await;
        }
        Err(why) => tracing::warn!(why = %clean(place, &why), "a commit's files can't be listed"),
    }
}

/// Puts `files` in the index as they are in the last commit.
async fn unstage<'a>(
    checkout: &Checkout,
    place: &Place,
    files: impl Iterator<Item = &'a [u8]> + Clone,
) {
    let reset = checkout
        .git
        .write(|| git(&["reset", "--quiet"]).files(files.clone()))
        .await;
    let why = match reset {
        Ok(output) if output.ok() => return,
        Ok(output) => output.why(),
        Err(why) => why,
    };
    tracing::warn!(why = %clean(place, &why), "the index couldn't be put right");
}
