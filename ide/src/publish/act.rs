//! Making a branch and pushing it. The commit is in [`super::commit`].
//!
//! Neither is ever forced, and no hook is skipped.

use std::collections::BTreeSet;

use super::checkout::{Checkout, Place};
use super::git::{HOOKS_TIMEOUT, Output, git};
use super::settings::{Remote, base_place, pushed_to};
use super::trace::Trace;
use super::wire::{Pushed, Stop, StopCode};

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

pub(super) fn last_lines(said: &str) -> Option<String> {
    let lines: Vec<String> = said
        .trim_end()
        .lines()
        .map(|line| line.chars().take(LONGEST_LINE).collect())
        .collect();
    let last = lines[lines.len().saturating_sub(LAST_LINES)..].join("\n");
    (!last.trim().is_empty()).then_some(last)
}

/// `text` without a sign-in, whichever remote it is about.
pub(super) fn clean(place: &Place, text: &str) -> String {
    match &place.push {
        Some(push) => push.clean(text),
        None => super::address::clean(text),
    }
}

/// Why it couldn't go on, when git itself didn't run.
pub(super) fn broken(code: StopCode, place: &Place) -> impl Fn(String) -> Box<Stop> {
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

/// Every branch here and, as far as this clone knows, where a push goes, with
/// those in `there`, which the remote named itself.
pub(super) async fn taken(
    checkout: &Checkout,
    place: &Place,
    there: BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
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
    let noted = place
        .push
        .as_ref()
        .map(|push| format!("refs/remotes/{}/", push.name));
    let mut taken = there;
    taken.extend(
        list.lines()
            .filter_map(|name| {
                name.strip_prefix("refs/heads/")
                    .or_else(|| name.strip_prefix(noted.as_deref()?))
            })
            .map(str::to_string),
    );
    // Where nobody may go by a new name, whether it is there or not.
    taken.extend(place.default_branch.clone());
    taken.extend(place.push_default.clone());
    Ok(taken)
}

/// The branch that keeps `name` from being a new one: itself, or because a
/// branch `a` and a branch `a/b` can't both be.
pub(super) fn in_the_way<'a>(taken: &'a BTreeSet<String>, name: &str) -> Option<&'a str> {
    fn is_under(one: &str, other: &str) -> bool {
        one.strip_prefix(other)
            .is_some_and(|rest| rest.starts_with('/'))
    }
    taken
        .iter()
        .map(String::as_str)
        .find(|taken| *taken == name || is_under(taken, name) || is_under(name, taken))
}

/// `wanted`, or with a number when it is taken.
pub(super) fn free_name(taken: &BTreeSet<String>, wanted: &str) -> Option<String> {
    let flat = wanted.replace('/', "-");
    let numbered = |name: String| {
        [name.clone()]
            .into_iter()
            .chain((2..100).map(move |n| format!("{name}-{n}")))
    };
    numbered(wanted.to_string())
        .chain(numbered(flat))
        .find(|name| in_the_way(taken, name).is_none())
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
    // git ends with what the post-checkout hook ends with, and the branch is made.
    let is_there = checkout.branch().await.ok().flatten().as_deref() == Some(name);
    if output.ok() || is_there {
        return Ok(());
    }
    Err(failed(
        StopCode::CommitFailed,
        &format!("The branch {name} couldn't be made"),
        &clean(place, &output.why()),
    ))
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
            .unwrap_or_else(|| refused(place, &address, &output)));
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

fn refused(place: &Place, address: &str, output: &Output) -> Box<Stop> {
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
    not_pushed(address, &said)
}

/// The stop when a push went wrong, or what comes right before it. `said` may be
/// shown.
pub(super) fn not_pushed(address: &str, said: &str) -> Box<Stop> {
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
    let mut stop = failed(StopCode::PushFailed, &what, said);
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
    // First where the pull request goes: from now on the branch follows the
    // push, and nothing else says it.
    if let Some(base) = place.base_address().and_then(|base| base.place()) {
        set.push((base_place(branch), base));
    }
    if settings.upstream(branch) != Some(own) {
        // `gh` reads this one too.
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
    set.push((pushed_to(&push.name), push.address()));
    set.retain(|(key, value)| settings.get(key) != Some(value.as_str()));
    for (key, value) in set {
        let output = checkout
            .git
            .write(|| git(&["config", "--replace-all", &key, &value]))
            .await?;
        if !output.ok() {
            return Err(output.why());
        }
    }
    place.unexpected.forget(checkout).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_is_free_here_and_there() {
        let taken: BTreeSet<String> = ["fix", "feat/a", "feat/a-2", "x/y/z"]
            .map(String::from)
            .into();
        for (name, other) in [
            ("feat/a", Some("feat/a")),
            ("fix/b", Some("fix")),
            ("x/y", Some("x/y/z")),
            ("feat/b", None),
            ("fixes", None),
        ] {
            assert_eq!(in_the_way(&taken, name), other, "{name}");
        }
        for (wanted, free) in [("feat/a", "feat/a-3"), ("fix/b", "fix-b"), ("y", "y")] {
            assert_eq!(free_name(&taken, wanted).as_deref(), Some(free));
        }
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
