//! Asking the remote what it has, so that what is decided holds there and not
//! only in this clone.

use std::collections::BTreeSet;
use std::time::Duration;

use super::address::Address;
use super::checkout::{Checkout, Of, Place};
use super::git::git;
use super::settings::Remote;

const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
/// A remote that only one command knows, by its environment.
const ASKED: &str = "iii-publish";

/// Reads `place` again with what its remotes have now: this branch, the one it
/// goes into, and which is the default.
pub(super) async fn sync(checkout: &Checkout, place: &Place) -> Result<Place, String> {
    let mut of = place.of;
    if let Some(push) = &place.push
        // One that is read elsewhere says nothing about where a push arrives.
        && reads_where_it_pushes(checkout, push).await?
    {
        let mut wanted: BTreeSet<&str> = BTreeSet::new();
        wanted.extend(place.branch.as_deref());
        if place
            .base
            .as_ref()
            .is_some_and(|base| base.name == push.name)
        {
            wanted.extend(place.base_branch.as_deref());
        }
        let there = fetch(checkout, push, &wanted).await?;
        if of == Of::Here && place.branch.as_ref().is_some_and(|b| !there.contains(b)) {
            of = Of::HereAndGone;
        }
    }
    if let Some(base) = &place.base
        && place
            .push
            .as_ref()
            .is_some_and(|push| base.name != push.name)
    {
        let wanted = place.base_branch.as_deref().into_iter().collect();
        fetch(checkout, base, &wanted).await?;
    }
    Place::read(checkout, of).await
}

async fn reads_where_it_pushes(checkout: &Checkout, remote: &Remote) -> Result<bool, String> {
    let from = checkout
        .git
        .read(git(&["remote", "get-url", "--", &remote.name]))
        .await?
        .line();
    let from = Address::read(&from);
    Ok(remote.addresses().iter().all(|to| to.is_same_place(&from)))
}

/// Every branch there is where a push goes, whatever this clone knows of it.
pub(super) async fn heads(checkout: &Checkout, push: &Remote) -> Result<BTreeSet<String>, String> {
    let mut heads = BTreeSet::new();
    for address in push.addresses() {
        // Not as an argument, which every user of the machine can read.
        let ask = git(&["ls-remote", "--heads", "--", ASKED])
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", format!("remote.{ASKED}.url"))
            .env("GIT_CONFIG_VALUE_0", address.for_git())
            .timeout(FETCH_TIMEOUT);
        let output = checkout.git.run(ask).await?;
        if !output.ok() {
            return Err(push.clean(&output.why()));
        }
        let list = output.text();
        heads.extend(
            list.lines()
                .filter_map(|line| line.split_once("\trefs/heads/"))
                .map(|(_, branch)| branch.to_string()),
        );
    }
    Ok(heads)
}

/// Fetches those of `wanted` that the remote has, and gives their names.
async fn fetch(
    checkout: &Checkout,
    remote: &Remote,
    wanted: &BTreeSet<&str>,
) -> Result<BTreeSet<String>, String> {
    let names: Vec<String> = wanted
        .iter()
        .map(|branch| format!("refs/heads/{branch}"))
        .collect();
    let mut args = vec!["ls-remote", "--symref", "--", remote.name.as_str(), "HEAD"];
    args.extend(names.iter().map(String::as_str));
    let list = run(checkout, remote, &args).await?;

    let mut there: BTreeSet<String> = BTreeSet::new();
    let mut default = None;
    for line in list.lines() {
        match line.split_once('\t') {
            Some((target, "HEAD")) => {
                if let Some(branch) = target.strip_prefix("ref: refs/heads/") {
                    default = Some(branch.to_string());
                }
            }
            // git also lists a name that only ends like the one asked for.
            Some((_, name)) if names.iter().any(|asked| asked == name) => {
                there.extend(name.strip_prefix("refs/heads/").map(str::to_string));
            }
            _ => {}
        }
    }
    let to = |branch: &str| format!("refs/remotes/{}/{branch}", remote.name);
    let mut fetched = there.clone();
    let head = to("HEAD");
    // A clone made by hand doesn't know the default branch.
    let named = checkout.git.value(&["symbolic-ref", "-q", &head]).await?;
    let new_default = default.filter(|_| named.is_none());
    fetched.extend(new_default.clone());
    if fetched.is_empty() {
        return Ok(there);
    }
    // The `+` is about this clone's note of what the remote has.
    let specs: Vec<String> = fetched
        .iter()
        .map(|branch| format!("+refs/heads/{branch}:{}", to(branch)))
        .collect();
    let mut args = vec![
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-recurse-submodules",
        "--no-write-fetch-head",
        // Else git also does what the clone's own settings say about these
        // branches, which can be to overwrite the local ones.
        "--refmap=",
        "--",
        &remote.name,
    ];
    args.extend(specs.iter().map(String::as_str));
    run(checkout, remote, &args).await?;
    if let Some(default) = new_default {
        let target = to(&default);
        checkout
            .git
            .read(git(&["symbolic-ref", &head, &target]))
            .await?;
    }
    Ok(there)
}

async fn run(checkout: &Checkout, remote: &Remote, args: &[&str]) -> Result<String, String> {
    let output = checkout.git.run(git(args).timeout(FETCH_TIMEOUT)).await?;
    if output.ok() {
        Ok(output.text())
    } else {
        Err(remote.clean(&output.why()))
    }
}
