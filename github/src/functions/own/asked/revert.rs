//! A pull request that undoes a merged one: which, and where the new one goes.

use iii_sdk::errors::Error;
use serde_json::{Value, json};

use super::super::super::line::{Heard, STARTS, Said, whole};
use super::super::branches::takes;
use super::super::merging::around::has_type;
use super::super::workflows::OF_COMMIT;
use super::{Asked, Problem, all_of, listens};
use crate::config::Config;
use crate::functions::writes::{self, revert_args};
use crate::repo::Repo;

pub(super) const ID: &str = writes::REVERT_ID;
pub(super) type Request = writes::RevertRequest;

pub(super) fn query() -> String {
    format!(
        "query($owner: String!, $name: String!, $number: Int!) {{
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner
    default: object(expression: \"HEAD\") {OF_COMMIT}
    item: issueOrPullRequest(number: $number) {{
      __typename
      ... on Issue {{ title repository {{ id nameWithOwner }} }}
      ... on PullRequest {{
        number title state baseRefName headRefName repository {{ id nameWithOwner }}
        files(first: 100) {{ totalCount nodes {{ path changeType }} }}
        baseRef {{ target {OF_COMMIT} }}
      }}
    }}
  }}
}}"
    )
}

/// Whether the merged one may have changed what GitHub runs by itself. GitHub does not
/// say here what a renamed file was called before.
fn touches_github(files: &Value) -> bool {
    let nodes = files["nodes"].as_array();
    let Some(all) = nodes.filter(|all| files["totalCount"] == all.len()) else {
        return true;
    };
    all.iter().any(|file| {
        let path = file["path"].as_str().unwrap_or(".github");
        let first = path.split('/').next().unwrap_or_default();
        first.eq_ignore_ascii_case(".github") || file["changeType"] == "RENAMED"
    })
}

/// Whether a workflow starts with a pull request into that branch, or with the new
/// branch that it comes from: none when nobody can tell. Which files it changes is not
/// looked at, nor who owns them: GitHub may ask the owners for a review as it opens.
fn starts(seen: &Value) -> Option<bool> {
    let item = &seen["r0"]["item"];
    if touches_github(&item["files"]) {
        // What it took away or changed comes back, and starts as it was.
        return None;
    }
    let into = item["baseRefName"].as_str()?;
    // As gh and GitHub name it.
    let number = item["number"].as_u64()?;
    let new = format!("revert-{number}-{}", item["headRefName"].as_str()?);
    // The last ones are what an app says of the new commit.
    let by_new = [
        "pull_request",
        "pull_request_target",
        "push",
        "create",
        "deployment",
        "deployment_status",
    ];
    let by_target = ["pull_request_target", "check_run", "check_suite", "status"];
    let commits = [
        (&item["baseRef"]["target"], &by_new[..]),
        (&seen["r0"]["default"], &by_target),
    ];
    listens(&commits, |event, more| match event {
        "push" => takes(more, &new) != Some(false),
        "pull_request" | "pull_request_target" => {
            let is_kind = has_type(more, &["opened", "review_requested"]) != Some(false);
            is_kind && takes(more, into) != Some(false)
        }
        _ => true,
    })
}

fn said(call: &Request, how: String) -> Said {
    let draft = if call.draft == Some(true) {
        " as a draft"
    } else {
        ""
    };
    let texts = [("", &call.title), ("", &call.body)];
    Said {
        does: format!(
            "open a pull request{draft} in {} that takes #{}",
            whole(call.repo.as_str()),
            call.number
        ),
        how,
        texts: texts
            .into_iter()
            .filter_map(|(what, text)| Some((what, text.clone()?)))
            .collect(),
        ..Said::default()
    }
}

/// For a branch that nobody could look up, or that has no room: a part of its name
/// could be the name of another one.
const NOT_KNOWN: &str = " of an unknown branch";
const NOT_SHOWN: &str = " of a branch too long to show";

impl Asked for Request {
    const ID: &'static str = ID;
    const DESCRIBE: &'static str = "github::pr::revert::describe";
    const DESC: &'static str = "Open a pull request that undoes a merged one. Nothing changes in the base branch until that one is merged. Returns its URL. A person is always asked.";

    fn repo(&self) -> &Repo {
        &self.repo
    }
    fn number(&self) -> Option<u64> {
        Some(self.number)
    }

    async fn look(&self, cfg: &Config) -> Result<Value, Error> {
        let (host, owner, name) = self.repo.parts();
        let vars = json!({ "owner": owner, "name": name, "number": self.number });
        all_of(cfg, host, &query(), vars).await
    }

    fn problem(&self, seen: &Value, is_all: bool) -> Option<Problem> {
        let item = &seen["r0"]["item"];
        if !is_all || item.is_null() {
            return None;
        }
        if item["__typename"] == "Issue" {
            return Some(("is_an_issue", "That number is an issue.".into()));
        }
        (item["state"] != "MERGED").then(|| {
            (
                "not_merged",
                "It is not merged, so there is nothing to undo.".into(),
            )
        })
    }

    fn fits(&self) -> bool {
        let how = format!(" back out{NOT_SHOWN}, which {STARTS}");
        said(self, how).line(&Heard::default()).is_some()
    }

    fn line(&self, seen: &Value) -> String {
        let item = &seen["r0"]["item"];
        let starts = match starts(seen) {
            Some(false) => String::new(),
            _ => format!(", which {STARTS}"),
        };
        let heard = Heard {
            title: item["title"].as_str().map(str::to_string),
            ..Heard::default()
        };
        let into = item["baseRefName"].as_str();
        let ways = match into {
            Some(into) => vec![format!(" of {}", whole(into)), NOT_SHOWN.to_string()],
            None => vec![NOT_KNOWN.to_string()],
        };
        let mut lines = ways
            .iter()
            .filter_map(|into| said(self, format!(" back out{into}{starts}")).line(&heard));
        lines.next().unwrap_or_default()
    }

    fn args(&self, _: &Value) -> Vec<String> {
        revert_args(self)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::merging::around::tests::commit;
    use super::*;

    fn call(more: Value) -> Request {
        let mut call = json!({ "repo": "acme/shop", "number": 482 });
        let more = more.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(more);
        serde_json::from_value(call).unwrap()
    }

    /// Nothing here starts with it.
    const QUIET: &str = "on: { push: { branches: [main] } }";

    fn seen(flow: &str, into: &str) -> Value {
        let at = commit("b", &[("ci.yml", flow)]);
        json!({ "r0": { "id": "R", "default": at, "item": {
            "__typename": "PullRequest", "number": 482, "title": "Retry warehouse-api with backoff", "state": "MERGED", "headRefName": "backoff",
            "baseRefName": into, "baseRef": { "target": at },
            "files": { "totalCount": 1, "nodes": [{ "path": "src/retry.ts", "changeType": "MODIFIED" }] }
        } } })
    }

    #[test]
    fn what_goes_back_out_of_where_is_said() {
        let start = "GitHub: open a pull request in \"acme/shop\" that takes #482";
        let title = "\"Retry warehouse-api with backoff\"";
        let line = |flow: &str| call(json!({})).line(&seen(flow, "main"));
        assert_eq!(line(QUIET), format!("{start} {title} back out of \"main\""));
        let may = format!("{start} {title} back out of \"main\", which {STARTS}");
        for flow in [
            "on: pull_request",
            "on: push",
            "on: create",
            "on: { push: { branches: ['revert-482-*'] } }",
            "on: { pull_request_target: { branches: [main] } }",
            // The owners of the code are asked for a review.
            "on: { pull_request: { types: [review_requested] } }",
            "on: { pull_request_target: { types: [review_requested] } }",
            "on: { pull_request: { types: [] } }",
            // What an app says of the new commit.
            "on: deployment_status",
            "on: { check_suite: { types: [completed] } }",
            "on: status",
            "on: 7",
        ] {
            assert_eq!(line(flow), may, "{flow}");
        }
        for quiet in [
            "on: { pull_request: { branches: [next] } }",
            "on: { pull_request: { types: [closed] } }",
            "on: { pull_request: { types: [review_requested], branches: [next] } }",
        ] {
            assert!(!line(quiet).contains("which"), "{quiet}");
        }
        assert_eq!(
            call(json!({})).line(&Value::Null),
            format!("{start} back out of an unknown branch, which {STARTS}")
        );
        let own = json!({ "title": "Take the retries out", "body": "They made it worse, @mira", "draft": true });
        let line = call(own).line(&seen(QUIET, "main"));
        assert!(
            line.starts_with("GitHub: open a pull request as a draft in"),
            "{line}"
        );
        assert!(
            line.contains("naming @mira") && line.contains(": \"Take the retries out\""),
            "{line}"
        );
        // Not a part of a branch's name.
        let far = call(json!({})).line(&seen(QUIET, &"b".repeat(240)));
        assert!(far.ends_with(NOT_SHOWN) && far.contains("Retry"), "{far}");
    }

    /// What it took away or changed there comes back.
    #[test]
    fn a_workflow_that_comes_back_is_said() {
        let line = |files: Value| {
            let mut seen = seen(QUIET, "main");
            seen["r0"]["item"]["files"] = files;
            call(json!({})).line(&seen)
        };
        let file = |path: &str, change: &str| json!({ "totalCount": 1, "nodes": [{ "path": path, "changeType": change }] });
        for files in [
            file(".github/workflows/old.yml", "DELETED"),
            file(".GitHub/actions/x/action.yml", "MODIFIED"),
            // Nobody knows from where.
            file("docs/old.yml", "RENAMED"),
            // There are more of them.
            json!({ "totalCount": 101, "nodes": [{ "path": "a", "changeType": "ADDED" }] }),
            Value::Null,
        ] {
            let said = line(files.clone());
            assert!(
                said.ends_with(&format!("out of \"main\", which {STARTS}")),
                "{files}: {said}"
            );
        }
        for path in ["src/.github/x", "github/a.yml"] {
            assert!(
                line(file(path, "MODIFIED")).ends_with("out of \"main\""),
                "{path}"
            );
        }
    }

    #[test]
    fn only_what_is_merged_can_be_undone() {
        let code = |change: &dyn Fn(&mut Value)| {
            let mut seen = seen(QUIET, "main");
            change(&mut seen["r0"]["item"]);
            call(json!({})).problem(&seen, true).map(|(code, _)| code)
        };
        assert_eq!(code(&|_| {}), None);
        assert_eq!(
            code(&|item| item["state"] = json!("OPEN")),
            Some("not_merged")
        );
        assert_eq!(
            code(&|item| item["__typename"] = json!("Issue")),
            Some("is_an_issue")
        );
    }
}
