//! `github::ref::view`: which commit a branch or a tag is at. What a person is
//! asked about names a commit, and an agent has to know it first.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::gh::{failure, graphql};
use super::who;
use crate::config::Config;
use crate::functions::own::OF_COMMIT;
use crate::repo::Repo;

pub const REF_ID: &str = "github::ref::view";
pub const REF_DESC: &str = "Read-only. The commit that a branch or a tag is at, or that a commit's id stands for, whole, and which of these it is. An annotated tag is followed to its commit. Where a branch and a tag have the same name, write refs/heads/NAME or refs/tags/NAME.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RefRequest {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// A branch, a tag, or a commit by its id.
    #[serde(rename = "ref")]
    pub r#ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Branch,
    Tag,
    Commit,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RefResponse {
    /// The repository, by the name it has now.
    pub repo: String,
    pub kind: Kind,
    /// The whole id of the commit.
    pub commit: String,
    /// Whether it is the default branch.
    pub is_default: bool,
}

/// The two names a short one can stand for: a branch, and a tag.
pub(crate) fn names(of: &str) -> [Option<String>; 2] {
    if of.starts_with("refs/heads/") {
        return [Some(of.into()), None];
    }
    if of.starts_with("refs/tags/") {
        return [None, Some(of.into())];
    }
    [
        Some(format!("refs/heads/{of}")),
        Some(format!("refs/tags/{of}")),
    ]
}

/// For a name that nothing has: GitHub takes no empty one.
pub(crate) const NO_NAME: &str = "refs/heads/..";

/// The values for [`asks`].
pub(crate) fn values(of: &str) -> [String; 2] {
    names(of).map(|name| name.unwrap_or_else(|| NO_NAME.into()))
}

/// What is asked of `$branch` and `$tag`: each with its commit, and `more` of that.
pub(crate) fn asks(more: &str) -> String {
    let more = more.trim();
    let more = more
        .strip_prefix('{')
        .and_then(|more| more.strip_suffix('}'))
        .map(str::trim);
    let more = more.unwrap_or("... on Commit { oid }");
    // A tag can stand for another one.
    format!(
        "branch: ref(qualifiedName: $branch) {{ id target {{ {more} }} }}
    tag: ref(qualifiedName: $tag) {{ id target {{ {more} ... on Tag {{ target {{ {more} ... on Tag {{ target {{ {more} }} }} }} }} }} }}"
    )
}

/// What GitHub said of the two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tip<'a> {
    At(Kind, &'a Value),
    Both,
    /// It is there, and leads to no commit: a tag can also name a file, or a tag of a
    /// tag of a tag.
    Lost,
    Neither,
}

/// The commit behind what a tag names, however many tags lie between.
pub(crate) fn peeled(target: &Value) -> &Value {
    let mut at = target;
    while !at["oid"].is_string() && at["target"].is_object() {
        at = &at["target"];
    }
    at
}

pub(crate) fn tip(there: &Value) -> Tip<'_> {
    let is_there = |of: &str| there[of].is_object();
    let (of, kind) = match (is_there("branch"), is_there("tag")) {
        (true, true) => return Tip::Both,
        (false, false) => return Tip::Neither,
        (true, false) => ("branch", Kind::Branch),
        (false, true) => ("tag", Kind::Tag),
    };
    let at = peeled(&there[of]["target"]);
    if at["oid"].is_string() {
        Tip::At(kind, at)
    } else {
        Tip::Lost
    }
}

pub(crate) fn query() -> String {
    format!(
        "query($owner: String!, $name: String!, $branch: String!, $tag: String!, $ref: String!) {{
  repository(owner: $owner, name: $name) {{
    nameWithOwner defaultBranchRef {{ name }}
    {}
    commit: object(expression: $ref) {OF_COMMIT}
  }}
}}",
        asks(OF_COMMIT)
    )
}

pub async fn view(cfg: &Config, r: &RefRequest) -> Result<RefResponse, Error> {
    let (host, owner, name) = r.repo.parts();
    let of = r.r#ref.trim();
    let [branch, tag] = values(of);
    // A name with one of these is an expression of git's, and no name.
    let is_name = !of.is_empty() && !of.contains([':', '^', '~', ' ', '\\', '?', '*', '[']);
    if !is_name || of.contains("..") || of.contains("@{") {
        let why = "`ref` takes a branch, a tag or a commit's id, and nothing else.";
        return Err(failure("invalid_ref", why));
    }
    let vars = json!({ "owner": owner, "name": name, "branch": branch, "tag": tag, "ref": of });
    let account = who::account(cfg, host).await.ok();
    let found = graphql(cfg, host, &query(), vars).await?;
    let there = &found.data["repository"];
    let (kind, at) = match tip(there) {
        Tip::At(kind, at) => (kind, at),
        Tip::Both => {
            let why = format!(
                "{} has a branch and a tag {of}. Write refs/heads/{of} or refs/tags/{of}.",
                r.repo.as_str()
            );
            return Err(failure("ambiguous_ref", why));
        }
        Tip::Lost => {
            let why = format!("{of} is there, and leads to no commit that can be read.");
            return Err(failure("no_commit", why));
        }
        Tip::Neither => (Kind::Commit, &there["commit"]),
    };
    let is_id =
        kind != Kind::Commit || (of.len() >= 7 && of.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some(commit) = at["oid"].as_str().filter(|_| is_id) else {
        let why = format!("{} has no branch, tag or commit {of}.", r.repo.as_str());
        return Err(failure("not_found", why));
    };
    if let Some(account) = account {
        keep(&account.key, &r.repo, commit, at.clone());
    }
    let default = &there["defaultBranchRef"]["name"];
    Ok(RefResponse {
        repo: there["nameWithOwner"]
            .as_str()
            .unwrap_or(r.repo.as_str())
            .to_string(),
        kind,
        commit: commit.to_string(),
        is_default: kind == Kind::Branch
            && default
                .as_str()
                .is_some_and(|name| of.trim_start_matches("refs/heads/") == name),
    })
}

// ---- the workflows of that commit ----

/// The person is asked seconds after an agent looked, and GitHub is too slow to be
/// asked again before they read the line. A commit always has the same workflows.
const KEPT_FOR: Duration = Duration::from_secs(1_800);
const MANY: usize = 16;

type Kept = Vec<([String; 3], Value, Instant)>;
static KEPT: Mutex<Kept> = Mutex::new(Vec::new());

fn key(account: &str, repo: &Repo, commit: &str) -> [String; 3] {
    [
        account.into(),
        repo.as_str().to_ascii_lowercase(),
        commit.into(),
    ]
}

fn keep(account: &str, repo: &Repo, commit: &str, at: Value) {
    let key = key(account, repo, commit);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.retain(|(other, _, since)| *other != key && since.elapsed() < KEPT_FOR);
    if kept.len() >= MANY {
        kept.remove(0);
    }
    kept.push((key, at, Instant::now()));
}

/// What the commit has, when it was looked at a while ago.
pub(crate) fn kept(account: &str, repo: &Repo, commit: &str) -> Option<Value> {
    let key = key(account, repo, commit);
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = kept.iter();
    let (_, at, _) = kept.find(|(other, _, since)| *other == key && since.elapsed() < KEPT_FOR)?;
    Some(at.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_branch_or_a_tag() {
        let both = ["refs/heads/v1", "refs/tags/v1"].map(|name| Some(name.to_string()));
        assert_eq!(names("v1"), both);
        assert_eq!(names("refs/heads/v1"), [both[0].clone(), None]);
        assert_eq!(names("refs/tags/v1"), [None, both[1].clone()]);
        assert_eq!(values("refs/tags/v1")[0], NO_NAME);
    }

    #[test]
    fn a_tag_is_followed_to_its_commit() {
        let at = |oid: &str| json!({ "oid": oid });
        let tag = |to: Value| json!({ "target": to });
        let of = |branch: Value, tag: Value| {
            let there = json!({ "branch": branch, "tag": tag });
            match tip(&there) {
                Tip::At(kind, at) => format!("{kind:?} {}", at["oid"].as_str().unwrap()),
                other => format!("{other:?}"),
            }
        };
        assert_eq!(of(tag(at("b")), Value::Null), "Branch b");
        assert_eq!(of(Value::Null, tag(at("t"))), "Tag t");
        assert_eq!(of(Value::Null, tag(tag(tag(at("t"))))), "Tag t");
        assert_eq!(of(tag(at("b")), tag(at("t"))), "Both");
        assert_eq!(of(Value::Null, tag(json!({}))), "Lost");
        assert_eq!(of(tag(at("b")), tag(json!({}))), "Both");
        assert_eq!(of(Value::Null, Value::Null), "Neither");
    }

    #[test]
    fn a_commit_is_kept_for_one_account_and_repository() {
        let shop: Repo = "Acme/refs-shop".parse().unwrap();
        keep("a", &shop, "c", json!({ "oid": "c" }));
        assert_eq!(
            kept("a", &"acme/REFS-shop".parse().unwrap(), "c"),
            Some(json!({ "oid": "c" }))
        );
        for (account, repo, commit) in [
            ("b", "acme/refs-shop", "c"),
            ("a", "acme/other", "c"),
            ("a", "acme/refs-shop", "d"),
        ] {
            assert_eq!(kept(account, &repo.parse().unwrap(), commit), None);
        }
        for n in 0..MANY {
            keep("a", &shop, &format!("n{n}"), Value::Null);
        }
        assert_eq!(kept("a", &shop, "c"), None);
    }
}
