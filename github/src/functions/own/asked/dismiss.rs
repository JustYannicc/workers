//! A review that no longer counts: whose, what it said, and what comes of that.

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::super::super::line::{Heard, STARTS, Said, whole};
use super::super::workflows::OF_COMMIT;
use super::{Asked, Problem, all_of, has_kind, listens};
use crate::config::Config;
use crate::functions::writes::{self, dismiss_args};
use crate::reads::gh::rest;
use crate::repo::Repo;

pub(super) const ID: &str = writes::DISMISS_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Approved,
    ChangesRequested,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct Request {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// Pull request number.
    pub number: u64,
    /// The review's id, as github::item gives it.
    pub review_id: u64,
    /// Whose review it is, by the login that github::item gives. Where `bot` is true
    /// there, add `[bot]` to it. It has to be named.
    pub author: Option<String>,
    /// What it says. It has to be named too: with another author or another state by then nothing is done
    /// (`review_changed`).
    pub state: Option<State>,
    /// Why, for everybody to read.
    pub message: String,
}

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
        title repository {{ id nameWithOwner }} reviewDecision mergeStateStatus
        autoMergeRequest(includeStack: true) {{ enabledAt }}
        latestOpinionatedReviews(first: 100, writersOnly: true) {{ totalCount nodes {{ fullDatabaseId state }} }}
        commits(last: 1) {{ nodes {{ commit {OF_COMMIT} }} }} baseRef {{ target {OF_COMMIT} }}
      }}
    }}
  }}
}}"
    )
}

/// An app keeps its `[bot]`: without that it reads like a person.
fn login(name: &str) -> String {
    name.trim_start_matches('@').to_ascii_lowercase()
}

/// Whether a workflow listens to it: none when nobody can tell. GitHub takes them from
/// the pull request and the branch it goes into.
fn starts(seen: &Value) -> Option<bool> {
    let item = &seen["r0"]["item"];
    let commits = [
        &item["commits"]["nodes"][0]["commit"],
        &item["baseRef"]["target"],
        &seen["r0"]["default"],
    ];
    let events: &[&str] = &["pull_request_review"];
    listens(&commits.map(|commit| (commit, events)), |_, more| {
        has_kind(more, &["dismissed"]) != Some(false)
    })
}

/// Where there is no room for the usual words.
const STARTS_ONE: &str = "may start a workflow";
const AUTO: &str = ", and auto-merge may merge it then";
const FREE: &str = ", which may be free to merge then";
const ANOTHER: &str = ", which may need another one then";

impl Request {
    fn author(&self) -> &str {
        self.author.as_deref().unwrap_or_default()
    }

    /// What comes of it, as far as GitHub says that. The worst when nobody knows.
    fn then(&self, seen: &Value) -> &'static str {
        let item = &seen["r0"]["item"];
        let is_change = self.state == Some(State::ChangesRequested);
        if !is_change {
            // Without a rule about reviews nothing waits for one. How many of them the
            // rule wants is not told.
            let is_free = item["title"].is_string() && item["reviewDecision"].is_null();
            return if is_free { "" } else { ANOTHER };
        }
        if item
            .get("autoMergeRequest")
            .is_none_or(|auto| !auto.is_null())
        {
            return AUTO;
        }
        // Only where a review is what holds it back, and nobody else's does. GitHub may
        // still be working that out.
        let state = item["mergeStateStatus"].as_str();
        let is_held = item["reviewDecision"] == "CHANGES_REQUESTED"
            && matches!(state, Some("BLOCKED" | "UNKNOWN"));
        let own = self.review_id.to_string();
        let holds = |one: &Value| {
            let id = &one["fullDatabaseId"];
            let is_own = *id == own.as_str() || *id == self.review_id;
            one["state"] == "CHANGES_REQUESTED" && !is_own
        };
        let reviews = item["latestOpinionatedReviews"]["nodes"].as_array();
        if is_held && !reviews.into_iter().flatten().any(holds) {
            FREE
        } else {
            ""
        }
    }

    /// `author`: as GitHub has it, when it said so.
    fn said(&self, author: Option<&str>, then: &str) -> Said {
        let what = match self.state {
            Some(State::ChangesRequested) => "the request for changes",
            _ => "the approval",
        };
        Said {
            does: format!(
                "dismiss {what} of {} on pull request #{}",
                whole(author.unwrap_or(self.author())),
                self.number
            ),
            how: format!(" in {}{then}", whole(self.repo.as_str())),
            texts: vec![("", self.message.clone())],
            ..Said::default()
        }
    }
}

impl Asked for Request {
    const ID: &'static str = ID;
    const DESCRIBE: &'static str = "github::pr::dismiss-review::describe";
    const DESC: &'static str = "Dismiss a review of a pull request: its approval, or its request for changes, no longer counts, and GitHub writes it in the conversation with `message`. Takes its author and what it says too, as github::item gives them: where `bot` is true there, add `[bot]` to the login. Needs write access. Returns the review's URL. A person is always asked.";

    fn repo(&self) -> &Repo {
        &self.repo
    }
    fn number(&self) -> Option<u64> {
        Some(self.number)
    }

    fn lacks(&self) -> Option<Problem> {
        if self.author().trim().is_empty() {
            return Some((
                "no_author",
                "It needs author, the login of whom the review is of.".into(),
            ));
        }
        let why = "It needs state, what the review says: approved or changes_requested.";
        self.state.is_none().then(|| ("no_state", why.into()))
    }

    async fn look(&self, cfg: &Config) -> Result<Value, Error> {
        let (host, owner, name) = self.repo.parts();
        let vars = json!({ "owner": owner, "name": name, "number": self.number });
        let path = format!(
            "repos/{owner}/{name}/pulls/{}/reviews/{}",
            self.number, self.review_id
        );
        let query = query();
        let (found, review) = tokio::join!(all_of(cfg, host, &query, vars), rest(cfg, host, &path));
        let review = match review {
            Ok(review) => json!({ "author": review["user"]["login"], "state": review["state"] }),
            Err(Error::Remote { code, .. }) if code == "not_found" => Value::Null,
            Err(error) => return Err(error),
        };
        let mut seen = found?;
        seen["review"] = review;
        Ok(seen)
    }

    fn problem(&self, seen: &Value, is_all: bool) -> Option<Problem> {
        if !is_all {
            return None;
        }
        if seen["r0"]["item"]["__typename"] == "Issue" {
            return Some(("is_an_issue", "That number is an issue.".into()));
        }
        let review = &seen["review"];
        let (Some(author), Some(state)) = (review["author"].as_str(), review["state"].as_str())
        else {
            return Some((
                "no_such_review",
                format!("It has no review {}.", self.review_id),
            ));
        };
        let wants = match self.state {
            Some(State::ChangesRequested) => "CHANGES_REQUESTED",
            _ => "APPROVED",
        };
        let is_it = login(author) == login(self.author()) && state == wants;
        (!is_it).then(|| {
            let state = state.to_ascii_lowercase();
            (
                "review_changed",
                format!(
                    "That review is of {} and says {}.",
                    whole(author),
                    whole(&state)
                ),
            )
        })
    }

    fn fits(&self) -> bool {
        self.said(None, &format!("{AUTO}, and {STARTS_ONE}"))
            .line(&Heard::default())
            .is_some()
    }

    fn line(&self, seen: &Value) -> String {
        let heard = Heard {
            title: seen["r0"]["item"]["title"].as_str().map(str::to_string),
            ..Heard::default()
        };
        let author = seen["review"]["author"].as_str();
        let then = self.then(seen);
        let first = if then.is_empty() { ", which" } else { ", and" };
        let ways = match starts(seen) {
            Some(false) => vec![then.to_string()],
            _ => vec![
                format!("{then}{first} {STARTS}"),
                format!("{then}{first} {STARTS_ONE}"),
            ],
        };
        let mut lines = ways
            .iter()
            .filter_map(|then| self.said(author, then).line(&heard));
        lines.next().unwrap_or_default()
    }

    fn args(&self, _: &Value) -> Vec<String> {
        dismiss_args(&writes::DismissRequest {
            repo: self.repo.clone(),
            number: self.number,
            review_id: self.review_id,
            message: self.message.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::merging::around::tests::commit;
    use super::*;

    fn call(more: Value) -> Request {
        let mut call = json!({ "repo": "acme/shop", "number": 482, "review_id": 7, "author": "mira", "state": "changes_requested", "message": "All of it is done." });
        let more = more.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(more);
        serde_json::from_value(call).unwrap()
    }

    fn seen(more: Value) -> Value {
        let mut item = json!({
            "__typename": "PullRequest", "title": "Retry", "reviewDecision": "CHANGES_REQUESTED",
            "mergeStateStatus": "BLOCKED", "autoMergeRequest": null,
            "latestOpinionatedReviews": { "totalCount": 1, "nodes": [{ "fullDatabaseId": "7", "state": "CHANGES_REQUESTED" }] }
        });
        let more = more.as_object().unwrap().clone();
        item.as_object_mut().unwrap().extend(more);
        // Nothing here listens to it.
        let at = commit("a", &[("ci.yml", "on: pull_request")]);
        item["commits"] = json!({ "nodes": [{ "commit": at }] });
        item["baseRef"] = json!({ "target": at });
        json!({ "r0": { "id": "R", "default": at, "item": item }, "review": { "author": "mira", "state": "CHANGES_REQUESTED" } })
    }

    #[test]
    fn whose_review_it_is_and_what_comes_of_it_is_said() {
        let start = "GitHub: dismiss the request for changes of \"mira\" on pull request #482 \"Retry\" in \"acme/shop\"";
        let end = ": \"All of it is done.\"";
        let line = |more: Value| call(json!({})).line(&seen(more));
        assert_eq!(line(json!({})), format!("{start}{FREE}{end}"));
        let auto = json!({ "autoMergeRequest": { "enabledAt": "x" } });
        assert_eq!(line(auto), format!("{start}{AUTO}{end}"));
        // Only when a review is what holds it back, and this one alone.
        let two = json!({ "nodes": [{ "fullDatabaseId": "7", "state": "CHANGES_REQUESTED" }, { "fullDatabaseId": "8", "state": "CHANGES_REQUESTED" }] });
        for held in [
            json!({ "mergeStateStatus": "CLEAN" }),
            json!({ "mergeStateStatus": "DIRTY" }),
            json!({ "reviewDecision": null }),
            json!({ "latestOpinionatedReviews": two }),
        ] {
            assert_eq!(line(held.clone()), format!("{start}{end}"), "{held}");
        }
        // Nobody knows whether auto-merge is on.
        let unknown = call(json!({})).line(&Value::Null);
        assert!(
            unknown.contains(&format!("#482 in \"acme/shop\"{AUTO}, and {STARTS}: ")),
            "{unknown}"
        );
        let approval = |more: Value| call(json!({ "state": "approved" })).line(&seen(more));
        let one = json!({ "nodes": [{ "fullDatabaseId": "7", "state": "APPROVED" }] });
        let last = json!({ "reviewDecision": "APPROVED", "latestOpinionatedReviews": one });
        assert!(approval(last.clone()).starts_with("GitHub: dismiss the approval of \"mira\""));
        assert!(approval(last).contains(ANOTHER));
        let two = json!({ "nodes": [{ "fullDatabaseId": "7", "state": "APPROVED" }, { "fullDatabaseId": "8", "state": "APPROVED" }] });
        let more = json!({ "reviewDecision": "APPROVED", "latestOpinionatedReviews": two });
        // How many it takes is not told: also one of two can be missed.
        assert!(approval(more).contains(ANOTHER));
        assert!(!approval(json!({ "reviewDecision": null })).contains("which"));
        let unknown = call(json!({ "state": "approved" })).line(&Value::Null);
        assert!(
            unknown.contains(&format!("{ANOTHER}, and {STARTS}: ")),
            "{unknown}"
        );
        // GitHub is still working it out.
        assert_eq!(
            line(json!({ "mergeStateStatus": "UNKNOWN" })),
            format!("{start}{FREE}{end}")
        );
        // An app by the name that GitHub has for it.
        let mut by_app = seen(json!({}));
        by_app["review"]["author"] = json!("mira[bot]");
        let said = call(json!({})).line(&by_app);
        assert!(said.contains("changes of \"mira[bot]\" on"), "{said}");
    }

    #[test]
    fn a_workflow_that_listens_to_it_is_said() {
        let line = |flow: &str, place: &str, more: Value| {
            let mut seen = seen(more);
            let at = commit("a", &[("ci.yml", flow)]);
            *seen.pointer_mut(place).unwrap() = at;
            call(json!({})).line(&seen)
        };
        let clean = || json!({ "mergeStateStatus": "CLEAN" });
        let places = [
            "/r0/item/commits/nodes/0/commit",
            "/r0/item/baseRef/target",
            "/r0/default",
        ];
        for place in places {
            for flow in [
                "on: pull_request_review",
                "on: { pull_request_review: { types: [submitted, dismissed] } }",
                // Nobody can tell.
                "on: 7",
                "on: { pull_request_review: { types: { a: b } } }",
                "on: { pull_request_review: { types: [] } }",
            ] {
                let said = line(flow, place, clean());
                assert!(
                    said.contains(&format!("\"acme/shop\", which {STARTS}: ")),
                    "{flow}: {said}"
                );
            }
            for flow in [
                "on: { pull_request_review: { types: [submitted] } }",
                "on: pull_request_review_comment",
                "on: push",
            ] {
                let said = line(flow, place, clean());
                assert!(!said.contains("workflow"), "{flow}: {said}");
            }
        }
        // After what matters more.
        let auto = json!({ "autoMergeRequest": { "enabledAt": "x" } });
        for (more, then) in [(json!({}), FREE), (auto, AUTO)] {
            let said = line("on: pull_request_review", places[0], more);
            assert!(said.contains(&format!("{then}, and {STARTS}: ")), "{said}");
        }
    }

    /// With the longest names it is said in fewer words, and never left out.
    #[test]
    fn the_line_has_room_for_what_comes_of_it() {
        let mut is_short = false;
        for length in 1..100 {
            let one = call(
                json!({ "repo": format!("acme/{}", "r".repeat(length)), "author": "m".repeat(39), "message": "W".repeat(300) }),
            );
            if !one.fits() {
                continue;
            }
            let line = one.line(&Value::Null);
            assert!(line.chars().count() <= 256, "{line}");
            assert!(line.contains(AUTO) && line.contains(STARTS_ONE), "{line}");
            is_short |= !line.contains(STARTS);
        }
        assert!(is_short);
        let most = call(
            json!({ "repo": format!("{}/{}", "o".repeat(20), "r".repeat(30)), "author": "a-review-bot-with-quite-a-long-name-ab[bot]" }),
        );
        assert!(most.fits());
    }

    /// github::item gives an app's login without it, and the call is refused then.
    #[test]
    fn it_says_how_the_login_of_an_app_is_written() {
        let how = "where `bot` is true there, add `[bot]` to the login";
        assert!(Request::DESC.contains(how));
        let app = json!({ "login": "review-bot", "__typename": "Bot" });
        let person = crate::reads::facts::Person::read(&app);
        assert!(person.bot);
        let mut seen = seen(json!({}));
        seen["review"]["author"] = json!("review-bot[bot]");
        let is_refused = |author: String| {
            let call = call(json!({ "author": author }));
            call.problem(&seen, true).is_some()
        };
        assert!(is_refused(person.login.clone()));
        assert!(!is_refused(format!("{}[bot]", person.login)));
    }

    #[test]
    fn it_has_to_be_the_review_that_was_read() {
        let code = |more: Value, author: &str, state: &str| {
            let mut seen = seen(json!({}));
            seen["review"] = json!({ "author": author, "state": state });
            call(more).problem(&seen, true).map(|(code, _)| code)
        };
        let changes = "CHANGES_REQUESTED";
        assert_eq!(code(json!({}), "mira", changes), None);
        assert_eq!(code(json!({ "author": "@Mira" }), "mira", changes), None);
        // An app is no person of that name.
        let app = "review-bot[bot]";
        for (author, wants) in [(app, None), ("review-bot", Some("review_changed"))] {
            assert_eq!(code(json!({ "author": author }), app, changes), wants);
        }
        assert_eq!(
            code(json!({ "author": app }), "review-bot", changes),
            Some("review_changed")
        );
        for (author, state) in [
            ("leo", changes),
            ("mira", "APPROVED"),
            ("mira", "DISMISSED"),
            ("mira", "COMMENTED"),
        ] {
            assert_eq!(
                code(json!({}), author, state),
                Some("review_changed"),
                "{author} {state}"
            );
        }
        assert_eq!(
            code(json!({ "state": "approved" }), "mira", "APPROVED"),
            None
        );
        let mut gone = seen(json!({}));
        gone["review"] = Value::Null;
        assert_eq!(
            call(json!({})).problem(&gone, true).map(|(code, _)| code),
            Some("no_such_review")
        );
        let lacks = |more: Value| call(more).lacks().map(|(code, _)| code);
        assert_eq!(lacks(json!({})), None);
        assert_eq!(lacks(json!({ "author": null })), Some("no_author"));
        assert_eq!(lacks(json!({ "state": null })), Some("no_state"));
    }
}
