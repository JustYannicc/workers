//! The three things that write with git: a branch, a commit and a push.
//!
//! None of them is ever forced, and no hook is skipped.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::changes::File;
use super::checkout::{Checkout, Place};
use super::git::{Command, HOOKS_TIMEOUT, Output, git};
use super::scratch::Scratch;
use super::settings::{Remote, pushed_to};
use super::texts::subject;
use super::wire::{Committed, Pushed, Stop, StopCode};

const LAST_LINES: usize = 20;
const LONGEST_LINE: usize = 500;

/// A stop for something that went wrong, with its reason in one line and
/// everything that was said below it. `why` may be shown.
pub(super) fn failed(code: StopCode, what: &str, why: &str) -> Box<Stop> {
    let lines = || why.lines().map(str::trim).filter(|line| !line.is_empty());
    let after = |before: &str| {
        lines()
            .filter_map(|line| line.strip_prefix(before))
            .map(str::trim)
            .find(|line| !line.is_empty())
    };
    let reason = after("remote:")
        .or_else(|| after("fatal:"))
        .or_else(|| after("error:"))
        .or_else(|| lines().next())
        .unwrap_or("no reason was given");
    let reason: String = reason.chars().take(LONGEST_LINE).collect();
    let mut stop = Stop::new(code, format!("{what}: {reason}"));
    stop.output = last_lines(why).filter(|said| said.contains('\n'));
    Box::new(stop)
}

fn last_lines(said: &str) -> Option<String> {
    let lines: Vec<String> = said
        .trim_end()
        .lines()
        .map(|line| line.chars().take(LONGEST_LINE).collect())
        .collect();
    let last = lines[lines.len().saturating_sub(LAST_LINES)..].join("\n");
    (!last.trim().is_empty()).then_some(last)
}

/// `text` without a sign-in, whichever remote it is about.
fn clean(place: &Place, text: &str) -> String {
    match &place.push {
        Some(push) => push.clean(text),
        None => super::address::clean(text),
    }
}

/// Why it couldn't go on, when git itself didn't run.
fn broken(code: StopCode, place: &Place) -> impl Fn(String) -> Box<Stop> {
    move |why| failed(code, "git couldn't be used", &clean(place, &why))
}

/// Whether `name` can be the name of a new branch, by git's own rules.
pub(super) async fn is_branch_name(checkout: &Checkout, name: &str) -> Result<bool, String> {
    let said = checkout
        .git
        .value(&["check-ref-format", "--branch", name])
        .await?;
    // It also takes `@{-1}` and answers with the branch that is.
    Ok(said.as_deref() == Some(name) && name != "HEAD")
}

/// `wanted`, or with a number when there is one of that name here or on the
/// remote. A branch `a` and a branch `a/b` can't both be.
pub(super) async fn free_name(
    checkout: &Checkout,
    place: &Place,
    wanted: &str,
) -> Result<String, String> {
    let list = checkout
        .git
        .read(git(&[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
        ]))
        .await?
        .text();
    let there = place
        .push
        .as_ref()
        .map(|push| format!("refs/remotes/{}/", push.name));
    let taken: BTreeSet<&str> = list
        .lines()
        .filter_map(|name| {
            name.strip_prefix("refs/heads/")
                .or_else(|| name.strip_prefix(there.as_deref()?))
        })
        .collect();
    let is_free = |name: &str| {
        let below = format!("{name}/");
        !taken.iter().any(|taken| {
            *taken == name
                || taken.starts_with(&below)
                || name
                    .strip_prefix(*taken)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let flat = wanted.replace('/', "-");
    let numbered = (2..100).map(|n| format!("{wanted}-{n}"));
    [wanted.to_string()]
        .into_iter()
        .chain(numbered)
        .chain([flat.clone()])
        .chain((2..100).map(|n| format!("{flat}-{n}")))
        .find(|name| is_free(name))
        .ok_or_else(|| format!("there are too many branches called {wanted}"))
}

/// Makes a branch from here and goes there. The changes come along.
pub(super) async fn branch(
    checkout: &Checkout,
    place: &Place,
    name: &str,
) -> Result<(), Box<Stop>> {
    let output = checkout
        .git
        .write(|| git(&["switch", "--quiet", "--no-track", "--create", name]))
        .await
        .map_err(broken(StopCode::CommitFailed, place))?;
    if output.ok() {
        return Ok(());
    }
    Err(failed(
        StopCode::CommitFailed,
        &format!("The branch {name} couldn't be made"),
        &clean(place, &output.why()),
    ))
}

/// Commits exactly `files`, whatever else is staged.
pub(super) async fn commit(
    checkout: &Checkout,
    place: &Place,
    files: &[&File],
    message: &str,
) -> Result<Committed, Box<Stop>> {
    let no_git = broken(StopCode::CommitFailed, place);
    let names = || files.iter().map(|file| file.raw.as_slice());
    let added = checkout
        .git
        .write(|| git(&["add", "--all"]).files(names()))
        .await
        .map_err(&no_git)?;
    if !added.ok() {
        let why = clean(place, &added.why());
        return Err(failed(
            StopCode::CommitFailed,
            "The files couldn't be added",
            &why,
        ));
    }
    // A file that is as it was before isn't one git can commit.
    let staged = checkout
        .git
        .read(git(&[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
        ]))
        .await
        .map_err(&no_git)?;
    let staged: BTreeSet<&[u8]> = staged.stdout.split(|byte| *byte == 0).collect();
    if !names().any(|name| staged.contains(name)) {
        return Err(Box::new(Stop::new(
            StopCode::NothingToDo,
            "These files are as they were in the last commit.",
        )));
    }

    let trace = Trace::new(checkout);
    let output = checkout
        .git
        .write(|| {
            let commit = git(&["commit", "--quiet", "--only"])
                .files(names().filter(|name| staged.contains(name)))
                .message(message)
                .timeout(HOOKS_TIMEOUT);
            trace.on(commit)
        })
        .await
        .map_err(&no_git)?;
    if !output.ok() {
        return Err(trace
            .refused(place, &output, "the commit")
            .unwrap_or_else(|| {
                let why = clean(place, &output.why());
                failed(StopCode::CommitFailed, "git couldn't commit", &why)
            }));
    }
    let id = checkout.commit("HEAD").await.map_err(&no_git)?;
    Ok(Committed {
        id: id.unwrap_or_default(),
        subject: subject(message),
    })
}

/// Pushes the commit `place` stands on to the branch's own name on `push`, and
/// lets the branch follow it there.
pub(super) async fn push(
    checkout: &Checkout,
    place: &Place,
    push: &Remote,
) -> Result<Pushed, Box<Stop>> {
    let no_git = broken(StopCode::PushFailed, place);
    let (Some(branch), Some(head)) = (&place.branch, &place.head) else {
        return Err(no_git("there is no branch to push".to_string()));
    };
    let address = push.address();
    // By its id: what somebody commits here meanwhile isn't part of it.
    let what = format!("{head}:refs/heads/{branch}");
    let trace = Trace::new(checkout);
    let push_it = git(&[
        "push",
        "--porcelain",
        "--no-follow-tags",
        "--recurse-submodules=check",
        "--",
        &push.name,
        &what,
    ])
    .timeout(HOOKS_TIMEOUT);
    let output = checkout.git.run(trace.on(push_it)).await.map_err(&no_git)?;
    if !output.ok() {
        return Err(trace
            .refused(place, &output, "the push")
            .unwrap_or_else(|| not_pushed(place, &address, &output)));
    }
    // It is pushed. What can't be noted down here is no reason to say no.
    if let Err(why) = note(checkout, place, push, branch, head).await {
        tracing::warn!(why = %clean(place, &why), "a push couldn't be noted in its clone");
    }
    Ok(Pushed {
        remote: push.name.clone(),
        address,
        branch: branch.clone(),
        commit: head.clone(),
    })
}

fn not_pushed(place: &Place, address: &str, output: &Output) -> Box<Stop> {
    let said = clean(place, &output.why());
    // `! <from>:<to> [rejected] (fetch first)`: git wouldn't without force.
    if said
        .lines()
        .any(|line| line.starts_with('!') && line.contains("[rejected]"))
    {
        let branch = place.branch.as_deref().unwrap_or_default();
        let mut stop = Stop::new(
            StopCode::Diverged,
            format!(
                "{branch} on {address} got new commits meanwhile. Bring both together first. \
                 Nothing is pushed by force."
            ),
        );
        stop.address = Some(address.to_string());
        return Box::new(stop);
    }
    let no_sign_in = [
        "could not read Username",
        "could not read Password",
        "Authentication failed",
        "Permission denied (",
        "Host key verification failed",
    ]
    .iter()
    .any(|words| said.contains(words));
    let what = if no_sign_in {
        format!("git isn't signed in to {address} here")
    } else {
        format!("The push to {address} failed")
    };
    let mut stop = failed(StopCode::PushFailed, &what, &said);
    stop.address = Some(address.to_string());
    stop
}

/// What a push by hand would leave behind, also where the clone fetches only
/// some branches: the remote's commit, and the branch the local one follows.
async fn note(
    checkout: &Checkout,
    place: &Place,
    push: &Remote,
    branch: &str,
    head: &str,
) -> Result<(), String> {
    if let Some(tracking) = place.tracking()
        && checkout.commit(&tracking).await?.as_deref() != Some(head)
    {
        let set = [
            "update-ref",
            "--create-reflog",
            "-m",
            "update by push",
            &tracking,
            head,
        ];
        checkout.git.read(git(&set)).await?;
    }
    let settings = checkout.settings().await?;
    let own = (push.name.as_str(), branch);
    let mut set = Vec::new();
    if settings.upstream(branch) != Some(own) {
        // Where it comes from is about to be forgotten, and the pull request
        // still has to go there. `gh` reads the same setting.
        if let Some(base) = &place.base_branch
            && place.default_branch.as_ref() != Some(base)
        {
            set.push((format!("branch.{branch}.gh-merge-base"), base.clone()));
        }
        set.push((format!("branch.{branch}.remote"), push.name.clone()));
        set.push((
            format!("branch.{branch}.merge"),
            format!("refs/heads/{branch}"),
        ));
    }
    let pushed_to = pushed_to(&push.name);
    if settings.get(&pushed_to) != Some(push.address().as_str()) {
        set.push((pushed_to, push.address()));
    }
    for (key, value) in set {
        let output = checkout
            .git
            .write(|| git(&["config", "--replace-all", &key, &value]))
            .await?;
        if !output.ok() {
            return Err(output.why());
        }
    }
    Ok(())
}

/// git's own account of what it started, which says when a hook refused.
struct Trace(Option<Scratch>);

impl Trace {
    fn new(checkout: &Checkout) -> Self {
        Self(Scratch::private(&checkout.git_dir, "trace").ok())
    }

    fn on(&self, command: Command) -> Command {
        match &self.0 {
            Some(file) => command.env("GIT_TRACE2_EVENT", file.path()),
            None => command,
        }
    }

    /// The stop when a hook ended with an error.
    fn refused(&self, place: &Place, output: &Output, what: &str) -> Option<Box<Stop>> {
        let trace = std::fs::read_to_string(self.0.as_ref()?.path()).ok()?;
        let hook = refusing_hook(&trace)?;
        let mut stop = Stop::new(
            StopCode::HookFailed,
            format!("The {hook} hook refused {what}."),
        );
        stop.output = last_lines(&clean(place, &output.said()));
        Some(Box::new(stop))
    }
}

/// The hook that ended with an error in a trace of git.
fn refusing_hook(trace: &str) -> Option<String> {
    let mut hooks = BTreeMap::new();
    for line in trace.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // What a hook runs itself writes here too, under a longer id.
        if event["sid"].as_str().is_none_or(|sid| sid.contains('/')) {
            continue;
        }
        let child = event["child_id"].as_i64();
        match event["event"].as_str() {
            Some("child_start") if event["child_class"] == "hook" => {
                let name = event["hook_name"].as_str().unwrap_or("git");
                hooks.insert(child, name.to_string());
            }
            Some("child_exit") if event["code"].as_i64() != Some(0) => {
                if let Some(name) = hooks.remove(&child) {
                    return Some(name);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_is_named_by_gits_trace() {
        let start = |sid: &str, id: u8, class: &str, name: &str| {
            format!(
                r#"{{"event":"child_start","sid":"{sid}","child_id":{id},"child_class":"{class}","hook_name":"{name}"}}"#
            )
        };
        let exit = |sid: &str, id: u8, code: u8| {
            format!(r#"{{"event":"child_exit","sid":"{sid}","child_id":{id},"code":{code}}}"#)
        };
        let refused = [
            start("a", 0, "hook", "pre-commit"),
            // Inside the hook.
            start("a/b", 1, "hook", "post-checkout"),
            exit("a/b", 1, 1),
            exit("a", 0, 0),
            "not json".to_string(),
            start("a", 1, "hook", "commit-msg"),
            exit("a", 1, 3),
        ];
        assert_eq!(
            refusing_hook(&refused.join("\n")).as_deref(),
            Some("commit-msg")
        );
        let editor = [start("a", 0, "editor", ""), exit("a", 0, 1)];
        assert_eq!(refusing_hook(&editor.join("\n")), None);
    }

    #[test]
    fn a_failure_says_why_in_one_line() {
        let why = "remote: \nremote: Protected branch.\nerror: failed to push some refs";
        let stop = failed(StopCode::PushFailed, "The push failed", why);
        assert_eq!(stop.message, "The push failed: Protected branch.");
        assert_eq!(stop.output.as_deref(), Some(why));

        let long: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        let stop = failed(StopCode::PushFailed, "No", &long.join("\n"));
        assert_eq!(stop.message, "No: 1");
        let output = stop.output.unwrap();
        assert_eq!(output.lines().count(), 20);
        assert!(output.starts_with("11\n"));

        let stop = failed(StopCode::PushFailed, "No", "fatal: one line");
        assert_eq!((stop.message.as_str(), stop.output), ("No: one line", None));
    }
}
