//! A release: its tag and the commit that is behind it, whether everybody sees it, and
//! which workflows it starts.

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::{Heard, STARTS, Said, quoted, short, whole};
use super::super::branches::takes_tag;
use super::super::merging::around::{has_type, switched};
use super::super::merging::deploys::{is_foreign, name_of};
use super::super::workflows::{self, OF_COMMIT, on};
use super::{Asked, Problem, SEE_REF};
use crate::config::Config;
use crate::functions::writes::whole_commit;
use crate::functions::{argv, push_opt};
use crate::reads::gh::{graphql, rest};
use crate::reads::refs::{self, peeled};
use crate::repo::{Repo, Word};

pub(super) const ID: &str = crate::functions::release::CREATE_ID;

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct Request {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// Tag to release. One that is not there yet is made at `commit`.
    pub tag: Word,
    /// The commit that is released, by its whole id: github::ref::view gives it for a
    /// branch or a tag. It has to be named, and a tag that is there has to be at this
    /// one (`tag_moved`).
    pub commit: Option<String>,
    /// Release title.
    pub title: Option<String>,
    /// Release notes body (markdown).
    pub notes: Option<String>,
    /// Autogenerate notes from merged PRs since the last release.
    pub generate_notes: Option<bool>,
    /// Create as draft: nobody else sees it, and its tag comes with publishing it.
    pub draft: Option<bool>,
    /// Mark as prerelease.
    pub prerelease: Option<bool>,
    /// Whether it is the latest release of the repository: true when omitted. A draft
    /// and a prerelease can't be.
    pub latest: Option<bool>,
}

pub(super) fn query() -> String {
    format!(
        "query($owner: String!, $name: String!, $branch: String!, $tag: String!, $commit: GitObjectID!, $released: String!, $head: String!) {{
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner
    {}
    at: object(oid: $commit) {OF_COMMIT}
    release(tagName: $released) {{ isDraft }}
    defaultBranchRef {{ compare(headRef: $head) {{ status }} }}
  }}
}}",
        refs::asks("{ ... on Commit { oid } }")
    )
}

/// Without types it takes each of them.
fn has_kind(event: &Yaml, kinds: &[&str]) -> Option<bool> {
    match event.get("types") {
        None | Some(Yaml::Null) => Some(true),
        _ => has_type(event, kinds),
    }
}

impl Request {
    fn sha(&self) -> String {
        self.commit
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase()
    }
    fn is_draft(&self) -> bool {
        self.draft == Some(true)
    }
    fn is_pre(&self) -> bool {
        self.prerelease == Some(true)
    }
    fn is_latest(&self) -> bool {
        !self.is_draft() && !self.is_pre() && self.latest != Some(false)
    }

    /// The commit that the tag is at: none when there is no such tag.
    fn tagged<'a>(&self, seen: &'a Value) -> Option<&'a str> {
        peeled(&seen["r0"]["tag"]["target"])["oid"].as_str()
    }

    /// The names of the workflows that it starts: none when nobody can tell.
    fn starts(&self, seen: &Value) -> Option<Vec<String>> {
        if self.is_draft() {
            return Some(Vec::new());
        }
        let there = &seen["r0"];
        // Without that nobody knows whether the tag is new.
        there["id"].as_str()?;
        let is_new = self.tagged(seen).is_none();
        let on_now = switched(&seen["switches"]);
        let kinds: &[&str] = match self.is_pre() {
            true => &["published", "created", "prereleased"],
            false => &["published", "created", "released"],
        };
        let mut names = Vec::new();
        for (file, flow) in workflows::read(&there["at"])? {
            let flow = flow?;
            let is_off = on_now
                .as_ref()
                .is_some_and(|on| on.get(file) == Some(&false));
            if is_off || is_foreign(&flow, there["nameWithOwner"].as_str()) {
                continue;
            }
            let by_release = on(&flow, "release").map(|more| has_kind(more, kinds));
            let by_tag = on(&flow, "push")
                .filter(|_| is_new)
                .map(|push| takes_tag(push, self.tag.as_str()));
            let by_ref = on(&flow, "create")
                .filter(|_| is_new)
                .map(|_: &Yaml| Some(true));
            let all = [by_release, by_tag, by_ref];
            // One that nobody can tell starts, as far as anybody knows.
            if all
                .into_iter()
                .flatten()
                .any(|starts| starts != Some(false))
            {
                names.push(name_of(file, &flow).to_string());
            }
        }
        Some(names)
    }

    fn said(&self, how: String) -> Said {
        let verb = if self.is_draft() { "draft" } else { "publish" };
        let texts = [&self.title, &self.notes];
        Said {
            does: format!(
                "{verb} release {} in {}",
                whole(self.tag.as_str()),
                whole(self.repo.as_str())
            ),
            how,
            texts: texts
                .into_iter()
                .flatten()
                .map(|text| ("", text.clone()))
                .collect(),
            ..Said::default()
        }
    }

    fn is(&self) -> String {
        let is = match (self.is_draft(), self.is_pre(), self.is_latest()) {
            (true, ..) => "",
            (_, true, _) => ", as a prerelease",
            (_, _, true) => ", as the latest",
            _ => ", not as the latest",
        };
        // Nobody can read those before they are there.
        let notes = if self.generate_notes == Some(true) {
            ", with GitHub's own notes"
        } else {
            ""
        };
        format!("{is}{notes}")
    }
}

/// Of a new tag at a commit that is not in the default branch: GitHub also finds those
/// of a stranger's fork.
const STRANGER: &str = ", maybe a stranger's commit";
const MAKING: &str = ", making its tag at ";
const LATER: &str = ", whose tag comes with publishing it, at ";

impl Asked for Request {
    const ID: &'static str = ID;
    const DESCRIBE: &'static str = "github::release::create::describe";
    const DESC: &'static str = "Create a GitHub release for a tag at the commit that `commit` names: github::ref::view gives it for a branch or a tag. Optionally as a draft or prerelease. generate_notes autogenerates notes from merged PRs. A person is always asked.";

    fn repo(&self) -> &Repo {
        &self.repo
    }
    fn commit(&self) -> Option<&str> {
        self.commit.as_deref()
    }

    fn lacks(&self) -> Option<Problem> {
        let sha = whole_commit("commit", self.commit.as_deref());
        if !matches!(sha, Ok(Some(_))) {
            let why =
                format!("It needs commit, the whole id of the commit that is released: {SEE_REF}.");
            return Some(("no_commit", why));
        }
        let is_latest = self.latest == Some(true) && (self.is_draft() || self.is_pre());
        is_latest.then(|| {
            (
                "not_latest",
                "A draft and a prerelease can't be the latest one.".into(),
            )
        })
    }

    async fn look(&self, cfg: &Config) -> Result<Value, Error> {
        let (host, owner, name) = self.repo.parts();
        let tag = self.tag.as_str();
        let [branch, full] = refs::values(&format!("refs/tags/{tag}"));
        let sha = self.sha();
        let vars = json!({
            "owner": owner, "name": name, "branch": branch, "tag": full,
            "commit": sha, "released": tag, "head": sha,
        });
        let path = format!("repos/{owner}/{name}/actions/workflows?per_page=100");
        let query = query();
        let (found, switches) =
            tokio::join!(graphql(cfg, host, &query, vars), rest(cfg, host, &path));
        let mut seen = found?.data;
        // One that is switched off is only said too often without this.
        seen["switches"] = switches.unwrap_or_default();
        Ok(seen)
    }

    fn problem(&self, seen: &Value, is_all: bool) -> Option<Problem> {
        if !is_all {
            return None;
        }
        let tag = whole(self.tag.as_str());
        if !seen["r0"]["at"]["oid"].is_string() {
            return Some((
                "no_such_commit",
                format!("There is no commit {}.", self.sha()),
            ));
        }
        if !seen["r0"]["release"].is_null() {
            return Some(("already_released", format!("There is a release {tag}.")));
        }
        let now = self
            .tagged(seen)
            .filter(|now| !now.eq_ignore_ascii_case(&self.sha()))?;
        Some((
            "tag_moved",
            format!("The tag {tag} is at {now}, and not at {}.", self.sha()),
        ))
    }

    fn fits(&self) -> bool {
        let at = if self.is_draft() { LATER } else { MAKING };
        let how = format!(
            "{}{at}{}{STRANGER}, which {STARTS}",
            self.is(),
            short(&self.sha())
        );
        self.said(how).line(&Heard::default()).is_some()
    }

    fn line(&self, seen: &Value) -> String {
        let there = &seen["r0"];
        let is_known = there["id"].is_string();
        let tagged = self.tagged(seen);
        let at = match (is_known, tagged.is_some(), self.is_draft()) {
            (_, false, true) => LATER,
            (false, ..) => ", at ",
            (true, true, _) => ", for its tag at ",
            (true, false, false) => MAKING,
        };
        let compared = there["defaultBranchRef"]["compare"]["status"].as_str();
        let is_ours = ["BEHIND", "IDENTICAL"].map(Some).contains(&compared);
        let stranger = if is_known && tagged.is_none() && !is_ours {
            STRANGER
        } else {
            ""
        };
        let start = format!("{}{at}{}{stranger}", self.is(), short(&self.sha()));
        let names = self.starts(seen);
        let mut ways = Vec::new();
        match names.as_deref() {
            None => ways.push(format!(", which {STARTS}")),
            Some([]) => ways.push(", which starts nothing".to_string()),
            Some(names) => {
                for shown in (1..=names.len().min(5)).rev() {
                    let all: Vec<String> =
                        names[..shown].iter().map(|name| quoted(name, 40)).collect();
                    let more = match names.len() - shown {
                        0 => String::new(),
                        more => format!(" and {more} more"),
                    };
                    ways.push(format!(", which starts {}{more}", all.join(", ")));
                }
                ways.push(match names.len() {
                    1 => ", which starts a workflow".to_string(),
                    many => format!(", which starts {many} workflows"),
                });
            }
        }
        let mut lines = ways.into_iter().filter_map(|way| {
            let said = self.said(format!("{start}{way}"));
            said.line(&Heard::default())
        });
        lines.next().unwrap_or_default()
    }

    /// A new tag is made at the commit that was read, and one that is there stays.
    fn args(&self, seen: &Value) -> Vec<String> {
        let mut args = argv([
            "release",
            "create",
            self.tag.as_str(),
            "-R",
            self.repo.as_str(),
        ]);
        push_opt(&mut args, "--title", self.title.as_deref());
        push_opt(&mut args, "--notes", self.notes.as_deref());
        for (flag, is) in [
            ("--generate-notes", self.generate_notes == Some(true)),
            ("--draft", self.is_draft()),
            ("--prerelease", self.is_pre()),
        ] {
            args.extend(is.then(|| flag.to_string()));
        }
        if !self.is_draft() {
            args.push(format!("--latest={}", self.is_latest()));
        }
        match self.tagged(seen) {
            Some(_) => args.push("--verify-tag".into()),
            None => push_opt(&mut args, "--target", Some(self.sha())),
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::merging::around::tests::commit;
    use super::*;

    const SHA: &str = "9f2c1ab000000000000000000000000000000000";

    fn call(more: Value) -> Request {
        let mut call = json!({ "repo": "acme/shop", "tag": "v2.4.0", "commit": SHA, "title": "Release 2.4", "notes": "What is new" });
        let more = more.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(more);
        serde_json::from_value(call).unwrap()
    }

    /// `tag`: the commit that it is at, when it is there.
    fn seen(flows: &[(&str, &str)], tag: Option<&str>) -> Value {
        let at = commit(SHA, flows);
        json!({
            "r0": {
                "id": "R", "nameWithOwner": "acme/shop", "at": at, "release": null,
                "tag": tag.map(|oid| json!({ "target": { "target": { "oid": oid } } })),
                "defaultBranchRef": { "compare": { "status": "BEHIND" } }
            },
            "switches": { "total_count": 1, "workflows": [{ "path": ".github/workflows/off.yml", "state": "disabled_manually" }] }
        })
    }

    const FLOWS: [(&str, &str); 8] = [
        ("ci.yml", "name: CI\non: { push: { branches: [main] } }"),
        ("docs.yml", "name: Docs\non: { push: { tags: ['v*'] } }"),
        ("made.yml", "name: Made\non: create"),
        ("next.yml", "name: Next\non: { push: { tags: ['next-*'] } }"),
        ("off.yml", "name: Off\non: release"),
        (
            "out.yml",
            "name: Publish\non: { release: { types: [published] } }",
        ),
        (
            "pre.yml",
            "name: Pre\non: { release: { types: [prereleased] } }",
        ),
        (
            "theirs.yml",
            "name: Theirs\non: release\njobs: { a: { if: \"github.repository == 'mira/shop'\" } }",
        ),
    ];

    #[test]
    fn what_is_released_and_what_that_starts_is_said() {
        let line = |more: Value, tag: Option<&str>| call(more).line(&seen(&FLOWS, tag));
        let start = "GitHub: publish release \"v2.4.0\" in \"acme/shop\"";
        let at = "\"9f2c1ab000000000\"";
        let texts = ": \"Release 2.4\", \"What is new\"";
        assert_eq!(
            line(json!({}), None),
            format!(
                "{start}, as the latest, making its tag at {at}, which starts \"Docs\", \"Made\", \"Publish\"{texts}"
            )
        );
        // A tag that is there starts no push any more.
        assert_eq!(
            line(json!({ "latest": false }), Some(SHA)),
            format!(
                "{start}, not as the latest, for its tag at {at}, which starts \"Publish\"{texts}"
            )
        );
        assert_eq!(
            line(json!({ "prerelease": true }), Some(SHA)),
            format!(
                "{start}, as a prerelease, for its tag at {at}, which starts \"Publish\", \"Pre\"{texts}"
            )
        );
        // A draft makes no tag and starts nothing.
        assert_eq!(
            line(json!({ "draft": true }), None),
            format!(
                "GitHub: draft release \"v2.4.0\" in \"acme/shop\", whose tag comes with publishing it, at {at}, which starts nothing{texts}"
            )
        );
        let quiet = call(json!({})).line(&seen(&FLOWS[..1], None));
        assert!(quiet.contains(", which starts nothing:"), "{quiet}");
        // Nobody knows.
        assert_eq!(
            call(json!({})).line(&Value::Null),
            format!("{start}, as the latest, at {at}, which {STARTS}{texts}")
        );
        let odd = call(json!({})).line(&seen(&[("a.yml", "on: 7")], None));
        assert!(odd.contains(STARTS), "{odd}");
        // A commit that is in no branch that counts here.
        let mut away = seen(&FLOWS[..1], None);
        away["r0"]["defaultBranchRef"]["compare"]["status"] = json!("DIVERGED");
        let line = call(json!({})).line(&away);
        assert!(line.contains(&format!("{at}{STRANGER}, which")), "{line}");
        let named = call(json!({ "notes": "By @mira" })).line(&Value::Null);
        assert!(named.contains("naming @mira"), "{named}");
        let own = json!({ "generate_notes": true, "notes": null });
        let own = call(own).line(&seen(&FLOWS[..1], None));
        assert!(
            own.contains(", as the latest, with GitHub's own notes, making"),
            "{own}"
        );
    }

    #[test]
    fn what_is_not_as_it_was_read_is_refused() {
        let code = |seen: &Value| call(json!({})).problem(seen, true).map(|(code, _)| code);
        assert_eq!(code(&seen(&FLOWS, None)), None);
        assert_eq!(code(&seen(&FLOWS, Some(SHA))), None);
        assert_eq!(code(&seen(&FLOWS, Some("a7733e1"))), Some("tag_moved"));
        let mut gone = seen(&FLOWS, None);
        gone["r0"]["at"] = Value::Null;
        assert_eq!(code(&gone), Some("no_such_commit"));
        let mut there = seen(&FLOWS, Some(SHA));
        there["r0"]["release"] = json!({ "isDraft": false });
        assert_eq!(code(&there), Some("already_released"));
        let lacks = |more: Value| call(more).lacks().map(|(code, _)| code);
        assert_eq!(lacks(json!({})), None);
        assert_eq!(lacks(json!({ "commit": null })), Some("no_commit"));
        assert_eq!(lacks(json!({ "commit": "main" })), Some("no_commit"));
        for kind in ["draft", "prerelease"] {
            assert_eq!(
                lacks(json!({ kind: true, "latest": true })),
                Some("not_latest")
            );
        }
    }

    #[test]
    fn gh_gets_the_commit_and_what_is_the_latest() {
        let args = |more: Value, tag: Option<&str>| call(more).args(&seen(&[], tag)).join(" ");
        let new = args(json!({}), None);
        assert!(
            new.ends_with(&format!("--latest=true --target {SHA}")),
            "{new}"
        );
        let old = args(json!({ "latest": false }), Some(SHA));
        assert!(old.ends_with("--latest=false --verify-tag"), "{old}");
        assert!(args(json!({ "prerelease": true }), None).contains("--prerelease --latest=false"));
        assert!(!args(json!({ "draft": true }), None).contains("--latest"));
    }

    #[test]
    fn the_line_has_room_for_what_it_starts() {
        let names: Vec<String> = (0..9)
            .map(|n| format!("name: Workflow number {n} of them all\non: release"))
            .collect();
        let files: Vec<String> = (0..9).map(|n| format!("w{n}.yml")).collect();
        let flows: Vec<(&str, &str)> = files
            .iter()
            .zip(&names)
            .map(|(file, flow)| (file.as_str(), flow.as_str()))
            .collect();
        for length in 1..120 {
            for more in [
                json!({}),
                json!({ "draft": true }),
                json!({ "latest": false, "title": "T".repeat(200), "notes": "N".repeat(300) }),
            ] {
                let mut one = call(more);
                one.tag = "t".repeat(length).parse().unwrap();
                if !one.fits() {
                    continue;
                }
                for seen in [seen(&flows, None), seen(&flows, Some(SHA)), Value::Null] {
                    let line = one.line(&seen);
                    assert!(
                        !line.is_empty() && line.chars().count() <= 256,
                        "{length}: {line}"
                    );
                    assert!(line.contains(", which "), "{line}");
                }
            }
        }
    }
}
