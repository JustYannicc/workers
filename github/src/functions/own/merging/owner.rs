//! Whether nobody but the signed-in account can write to a repository. What an
//! approval policy says of the chat is enough there: nobody else is touched by a
//! merge, and nobody else could have changed what it brings.

use serde_json::Value;

use super::look::Seen;

/// Who can do what there. GitHub tells it to who administers the repository.
pub(super) const OF_OTHERS: &str =
    "collaborators(first: 100, affiliation: ALL) { totalCount edges { permission node { id } } }";

/// With these nobody changes a branch.
const ONLY_READS: [&str; 2] = ["READ", "TRIAGE"];

/// Why it is not known to be so, for a repository that belongs to the account. What
/// GitHub leaves out counts as others.
pub(super) fn judge(seen: &Seen) -> Result<(), String> {
    let asks = |why: &str| Err(why.to_string());
    let there = seen.there();
    let me = seen.data["viewer"]["id"].as_str();
    let id = |value: &Value| value["id"].as_str().map(str::to_string);
    if me.is_none() || there["owner"]["__typename"] != "User" {
        return asks("the repository is not the signed-in account's own");
    }
    let all = &there["collaborators"];
    let edges = all["edges"].as_array();
    let is_me = |edge: &Value| id(&edge["node"]).as_deref() == me;
    let Some(edges) = edges.filter(|edges| {
        let is_whole = all["totalCount"] == edges.len();
        is_whole && edges.iter().any(is_me)
    }) else {
        return asks("GitHub does not say who can write to the repository");
    };
    let only_reads = |edge: &Value| {
        let may = edge["permission"].as_str();
        may.is_some_and(|may| ONLY_READS.contains(&may))
    };
    if !edges.iter().all(|edge| is_me(edge) || only_reads(edge)) {
        return asks("others can write to the repository");
    }
    if seen.invited.as_array().is_none_or(|all| !all.is_empty()) {
        return asks("somebody is invited to the repository, or GitHub does not say");
    }
    Ok(())
}
