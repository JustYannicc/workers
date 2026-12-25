//! Which other pull requests a merge takes along. With a merge commit the commits
//! themselves reach the branch, and GitHub marks every pull request into it as
//! merged whose newest commit is among them, whatever its own checks and reviews
//! say. A squash and a rebase make new commits.

use iii_sdk::errors::Error;
use serde_json::{Value, json};

use super::super::super::pr::{MergeMethod, MergeRequest};
use super::closing;
use super::look::{About, Ends};
use crate::config::Config;
use crate::reads::gh::graphql;
use crate::repo::Repo;

pub(super) const NOT_TOLD: &str = "GitHub does not say which other pull requests it merges along, or more than 100 are open into that branch";

/// One page, the longest there is. With more of them it asks.
const OPEN_QUERY: &str = "query($owner: String!, $name: String!, $base: String!) {
  viewer { id }
  r0: repository(owner: $owner, name: $name) {
    open: pullRequests(baseRefName: $base, states: OPEN, first: 100) {
      totalCount
      nodes { number headRefOid author { ... on User { id } ... on Bot { id } } }
    }
  }
}";

/// What these close themselves.
fn closed_by(numbers: &[u64]) -> String {
    let one = |(n, number): (usize, &u64)| {
        format!(
            "
    p{n}: pullRequest(number: {number}) {{
      headRefName title body
      closingIssuesReferences(first: 100) {{ totalCount nodes {{ repository {{ id }} }} }}
    }}"
        )
    };
    let all: String = numbers.iter().enumerate().map(one).collect();
    format!(
        "query($owner: String!, $name: String!) {{
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner{all}
  }}
}}"
    )
}

pub(super) fn documents() -> Vec<(&'static str, String)> {
    vec![
        ("merging, along with it", OPEN_QUERY.into()),
        ("merging, what those close", closed_by(&[7, 8])),
    ]
}

/// Whether it can take one along: also where somebody else decides how it is merged.
pub(super) fn may(call: &MergeRequest, about: About, queue: Option<bool>) -> bool {
    matches!(call.method, MergeMethod::Merge) || about == About::Queue || queue != Some(false)
}

/// Those that go along, and why a person has to know of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Along {
    pub numbers: Vec<u64>,
    pub asks: Option<String>,
}

/// Another pull request, and whether the signed-in account opened it.
type Other = (u64, bool);

/// None unless GitHub told all of them, and all commits.
fn others(told: &Value, number: u64, commits: Option<&[String]>) -> Option<Vec<Other>> {
    let commits = commits?;
    let me = told["viewer"]["id"].as_str()?;
    let open = &told["r0"]["open"];
    let nodes = open["nodes"].as_array()?;
    if open["totalCount"] != nodes.len() {
        return None;
    }
    let mut found = Vec::new();
    for one in nodes {
        let (other, head) = (one["number"].as_u64()?, one["headRefOid"].as_str()?);
        if other != number && commits.iter().any(|commit| commit == head) {
            found.push((other, one["author"]["id"] == me));
        }
    }
    Some(found)
}

fn judge(others: &[Other], closed: &Value) -> Along {
    let numbers = others.iter().map(|(number, _)| *number).collect();
    let strange = others.iter().find(|(_, is_own)| !is_own);
    let asks = match strange {
        Some((number, _)) => Some(format!(
            "it also merges #{number}, which is somebody else's"
        )),
        None => others.iter().enumerate().find_map(|(n, (number, _))| {
            let there = &closed["r0"];
            // The messages of its commits are among those of this one.
            match closing::of(there, &there[format!("p{n}")], Some(&[])) {
                Ok(false) => None,
                Ok(true) => Some(format!(
                    "it also merges #{number}, which closes issues in other repositories"
                )),
                Err(why) => Some(format!("it also merges #{number}, and {why}")),
            }
        }),
    };
    Along { numbers, asks }
}

/// None when GitHub does not say.
pub(super) async fn look(
    cfg: &Config,
    to: &Repo,
    number: u64,
    ends: &Ends,
) -> Result<Option<Along>, Error> {
    let (host, owner, name) = to.parts();
    let vars = json!({ "owner": owner, "name": name, "base": ends.into });
    let told = graphql(cfg, host, OPEN_QUERY, vars).await?.data;
    let Some(others) = others(&told, number, ends.commits.as_deref()) else {
        return Ok(None);
    };
    let mut closed = Value::Null;
    if !others.is_empty() && others.iter().all(|(_, is_own)| *is_own) {
        let numbers: Vec<u64> = others.iter().map(|(number, _)| *number).collect();
        let vars = json!({ "owner": owner, "name": name });
        // Without an answer it asks, and the numbers are still told.
        let told = graphql(cfg, host, &closed_by(&numbers), vars).await;
        closed = told.map(|found| found.data).unwrap_or_default();
    }
    Ok(Some(judge(&others, &closed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "9f2c1ab000000000000000000000000000000000";
    const BELOW: &str = "a7733e1000000000000000000000000000000000";
    const APART: &str = "eeeeeee000000000000000000000000000000000";

    fn open(all: &[(u64, &str, &str)]) -> Value {
        let one = |(number, head, who): &(u64, &str, &str)| json!({ "number": number, "headRefOid": head, "author": { "id": who } });
        let nodes: Vec<Value> = all.iter().map(one).collect();
        json!({ "viewer": { "id": "U_ana" }, "r0": { "open": { "totalCount": nodes.len(), "nodes": nodes } } })
    }

    #[test]
    fn whose_newest_commit_is_among_them_goes_along() {
        let commits = [BELOW.to_string(), HEAD.to_string()];
        let of = |told: &Value| others(told, 482, Some(&commits));
        let told = open(&[
            (482, HEAD, "U_ana"),
            (481, BELOW, "U_ana"),
            (480, APART, "U_leo"),
            (479, HEAD, "U_leo"),
        ]);
        assert_eq!(of(&told), Some(vec![(481, true), (479, false)]));
        assert_eq!(of(&open(&[(482, HEAD, "U_ana")])), Some(Vec::new()));
        // Not all of the commits, or not all of the others.
        assert_eq!(others(&told, 482, None), None);
        for (at, value) in [
            ("/viewer/id", Value::Null),
            ("/r0/open/totalCount", json!(5)),
            ("/r0/open/totalCount", Value::Null),
            ("/r0/open/nodes", Value::Null),
            ("/r0/open/nodes/2/headRefOid", Value::Null),
            ("/r0/open/nodes/2/number", Value::Null),
        ] {
            let mut part = told.clone();
            *part.pointer_mut(at).unwrap() = value;
            assert_eq!(of(&part), None, "{at}");
        }
        // One without an author is nobody's own.
        let mut ghost = told.clone();
        ghost["r0"]["open"]["nodes"][1]["author"] = Value::Null;
        assert_eq!(of(&ghost), Some(vec![(481, false), (479, false)]));
    }

    #[test]
    fn a_person_hears_of_what_is_not_the_accounts_own() {
        let plain = json!({
            "headRefName": "step-1", "title": "First step", "body": "Closes #3",
            "closingIssuesReferences": { "totalCount": 1, "nodes": [{ "repository": { "id": "R" } }] }
        });
        let closed = |second: &Value| json!({ "r0": { "id": "R", "nameWithOwner": "acme/shop", "p0": plain, "p1": second } });
        let own = [(480, true), (481, true)];
        assert_eq!(judge(&[], &Value::Null), Along::default());
        let quiet = judge(&own, &closed(&plain));
        assert_eq!((quiet.numbers, quiet.asks), (vec![480, 481], None));
        let asks = |others: &[Other], closed: &Value| judge(others, closed).asks.unwrap();
        let said = asks(&[(480, true), (479, false)], &closed(&plain));
        assert_eq!(said, "it also merges #479, which is somebody else's");
        let mut away = plain.clone();
        away["body"] = json!("Fixes acme/engine#12");
        let said = asks(&own, &closed(&away));
        assert_eq!(
            said,
            "it also merges #481, which closes issues in other repositories"
        );
        for part in ["headRefName", "title", "closingIssuesReferences"] {
            let mut part_of = plain.clone();
            part_of[part] = Value::Null;
            let said = asks(&own, &closed(&part_of));
            assert!(
                said.starts_with("it also merges #481, and GitHub does not say"),
                "{said}"
            );
        }
        assert!(asks(&own, &Value::Null).starts_with("it also merges #480, and"));
    }
}
