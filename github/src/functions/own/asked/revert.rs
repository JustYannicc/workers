//! A pull request that undoes a merged one: which, and where the new one goes.

use iii_sdk::errors::Error;
use serde_json::{Value, json};

use super::super::super::line::{Heard, STARTS, Said, whole};
use super::super::branches::takes;
use super::super::merging::around::has_type;
use super::super::workflows::{self, OF_COMMIT, on};
use super::{Asked, Problem};
use crate::config::Config;
use crate::functions::writes::{self, revert_args};
use crate::reads::gh::graphql;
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
        baseRef {{ target {OF_COMMIT} }}
      }}
    }}
  }}
}}"
    )
}

/// Whether a workflow starts with a pull request into that branch, or with the new
/// branch that it comes from: none when nobody can tell. Which files it changes is not
/// looked at.
fn starts(seen: &Value) -> Option<bool> {
    let item = &seen["r0"]["item"];
    let into = item["baseRefName"].as_str()?;
    // As gh and GitHub name it.
    let number = item["number"].as_u64()?;
    let new = format!("revert-{number}-{}", item["headRefName"].as_str()?);
    let mut is_sure = true;
    for (commit, events) in [
        (
            &item["baseRef"]["target"],
            &["pull_request", "pull_request_target", "push", "create"][..],
        ),
        (&seen["r0"]["default"], &["pull_request_target"][..]),
    ] {
        for (_, flow) in workflows::read(commit)? {
            let Some(flow) = flow else {
                is_sure = false;
                continue;
            };
            for event in events {
                let Some(more) = on(&flow, event) else {
                    continue;
                };
                let all = match *event {
                    "create" => [Some(true); 2],
                    "push" => [Some(true), takes(more, &new)],
                    _ => [has_type(more, &["opened"]), takes(more, into)],
                };
                if !all.contains(&Some(false)) {
                    return Some(true);
                }
            }
        }
    }
    is_sure.then_some(false)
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
        Ok(graphql(cfg, host, &query(), vars).await?.data)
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
        // A branch that nobody can read whole is left out, and never what starts.
        let how = format!(" back out, which {STARTS}");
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
        let into = item["baseRefName"]
            .as_str()
            .map(|into| format!(" of {}", whole(into)));
        let ways = [into, Some(String::new())].into_iter().flatten();
        let mut lines =
            ways.filter_map(|into| said(self, format!(" back out{into}{starts}")).line(&heard));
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
            "baseRefName": into, "baseRef": { "target": at }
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
            "on: 7",
        ] {
            assert_eq!(line(flow), may, "{flow}");
        }
        for quiet in [
            "on: { pull_request: { branches: [next] } }",
            "on: { pull_request: { types: [closed] } }",
        ] {
            assert!(!line(quiet).contains("which"), "{quiet}");
        }
        assert_eq!(
            call(json!({})).line(&Value::Null),
            format!("{start} back out, which {STARTS}")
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
        assert!(far.ends_with(" back out") && far.contains("Retry"), "{far}");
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
