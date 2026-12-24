//! Whether a merge changes `.github`, which GitHub may run by itself with the
//! repository's secrets.
//!
//! A merge leaves a file as the branch has it when the pull request did not touch
//! it since the two split off. That is what is looked at, with two things beside
//! it: there can be more than one commit where they split off, and git carries an
//! edit along when the branch moved the file meanwhile. For the second there is
//! the merge that GitHub makes to see whether it can be, though mostly with a
//! base from a while ago.

use serde_json::Value;

use super::look::Seen;

/// Why it is not known to leave `.github` alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Github {
    /// GitHub did not say, or not about these two commits.
    NotTold,
    Changes,
    /// It took other branches in, or is longer than can be looked at.
    Tangled,
}

/// An entry of a folder, whole: its name, what it is, how it may be used, and
/// what is in it.
type Entry<'a> = (&'a str, &'a str, u64, &'a str);

fn entry(told: &Value) -> Option<Entry<'_>> {
    let [name, kind, oid] = ["name", "type", "oid"].map(|field| told[field].as_str());
    Some((name?, kind?, told["mode"].as_u64()?, oid?))
}

/// What GitHub runs by itself, in whatever capitals: each entry of the root with
/// that name. A link or a file of that name is one too.
fn github_in(commit: &Value) -> Result<Vec<Entry<'_>>, Github> {
    let entries = commit["tree"]["entries"]
        .as_array()
        .ok_or(Github::NotTold)?;
    let mut found = Vec::new();
    for told in entries {
        let entry = entry(told).ok_or(Github::NotTold)?;
        if entry.0.eq_ignore_ascii_case(".github") {
            found.push(entry);
        }
    }
    found.sort_unstable();
    Ok(found)
}

pub(super) fn of_github(seen: &Seen) -> Result<(), Github> {
    let item = seen.item();
    let ends = seen.ends.as_ref().ok_or(Github::NotTold)?;
    let tip = &item["baseRef"]["target"];
    let newest = &item["commits"]["nodes"][0]["commit"];
    let head = ends.head.as_str();
    if item["headRefOid"] != head || newest["oid"] != head || tip["oid"] != ends.tip.as_str() {
        return Err(Github::NotTold);
    }
    let brings = github_in(newest)?;
    if brings != github_in(tip)? {
        let since = &seen.there()["since"];
        let is_told = ends
            .since
            .as_deref()
            .is_some_and(|told| since["oid"] == told);
        if !is_told {
            return Err(Github::NotTold);
        }
        if brings != github_in(since)? {
            return Err(Github::Changes);
        }
        if !ends.is_line {
            return Err(Github::Tangled);
        }
    }

    let merge = &item["potentialMergeCommit"];
    let parents = merge["parents"]["nodes"].as_array().map(Vec::as_slice);
    let Some([base, with]) = parents else {
        return Err(Github::NotTold);
    };
    if with["oid"] != head {
        return Err(Github::NotTold);
    }
    match github_in(merge)? == github_in(base)? {
        true => Ok(()),
        false => Err(Github::Changes),
    }
}
