//! A release: its tag and the commit that is behind it, whether everybody sees it, and
//! which workflows it starts.

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::{Heard, STARTS, Said, quoted, short, whole};
use super::super::branches::takes_tag;
use super::super::follows::{comes_after, name_of, versions};
use super::super::merging::around::switched;
use super::super::merging::deploys::is_foreign;
use super::super::workflows::{self, OF_COMMIT, on};
use super::{Asked, Problem, SEE_REF, all_of, has_kind};
use crate::config::Config;
use crate::functions::writes::whole_commit;
use crate::functions::{argv, push_opt};
use crate::reads::gh::rest;
use crate::reads::refs::{self, peeled};
use crate::repo::{Branch, Repo, Word};

pub(super) const ID: &str = crate::functions::release::CREATE_ID;

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct Request {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// Tag to release, by its name alone: `v1`, and not `refs/tags/v1` (`invalid_tag`).
    /// One that is not there yet is made at `commit`.
    pub tag: Word,
    /// The commit that is released, by its whole id: github::ref::view gives it for a
    /// branch or a tag. It has to be named, and a tag that is there has to be at this
    /// one (`tag_moved`).
    pub commit: Option<String>,
    /// For a new tag: the branch that has the commit, when it is another than the
    /// default one. Without that it is refused (`not_in_branch`), since GitHub also
    /// finds the commits of strangers' forks.
    pub branch: Option<Branch>,
    /// Not taken here: name the commit in `commit`.
    pub target: Option<String>,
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
        "query($owner: String!, $name: String!, $branch: String!, $tag: String!, $commit: GitObjectID!, $released: String!, $head: String!, $of: String!) {{
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner
    {}
    at: object(oid: $commit) {OF_COMMIT}
    release(tagName: $released) {{ isDraft }}
    default: object(expression: \"HEAD\") {OF_COMMIT}
    defaultBranchRef {{ compare(headRef: $head) {{ status }} }}
    of: ref(qualifiedName: $of) {{ compare(headRef: $head) {{ status }} }}
  }}
}}",
        refs::asks("{ ... on Commit { oid } }")
    )
}

/// Whether the commit is there at all.
pub(super) const COMMIT_QUERY: &str =
    "query($owner: String!, $name: String!, $commit: GitObjectID!) {
  r0: repository(owner: $owner, name: $name) { id nameWithOwner at: object(oid: $commit) { oid } }
}";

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

    /// Whether there is a tag of that name, wherever it leads.
    fn is_there(seen: &Value) -> bool {
        seen["r0"]["tag"].is_object()
    }

    /// The names of the workflows that it starts, and of those that follow them: none
    /// when nobody can tell.
    fn starts<'s>(&self, seen: &'s Value) -> Option<Vec<String>> {
        if self.is_draft() {
            return Some(Vec::new());
        }
        let there = &seen["r0"];
        // Without that nobody knows whether the tag is new.
        there["id"].as_str()?;
        let is_new = !Self::is_there(seen);
        let on_now = switched(&seen["switches"]);
        let kinds: &[&str] = match self.is_pre() {
            true => &["published", "created", "prereleased"],
            false => &["published", "created", "released"],
        };
        let is_out = |file: &str, flow: &Yaml| {
            let is_off = on_now
                .as_ref()
                .is_some_and(|on| on.get(file) == Some(&false));
            is_off || is_foreign(flow, there["nameWithOwner"].as_str())
        };
        let read = |commit: &'s Value| -> Option<Vec<(&'s str, Yaml)>> {
            let all = workflows::read(commit)?.into_iter();
            all.map(|(file, flow)| Some((file, flow?))).collect()
        };
        let (now, others) = (read(&there["at"])?, read(&there["default"])?);
        let mut all = Vec::new();
        for (file, flow) in now.iter().cloned() {
            if is_out(file, &flow) {
                continue;
            }
            let by_release = on(&flow, "release").map(|more| has_kind(more, kinds));
            let by_tag = on(&flow, "push")
                .filter(|_| is_new)
                .map(|push| takes_tag(push, self.tag.as_str()));
            let by_ref = on(&flow, "create")
                .filter(|_| is_new)
                .map(|_: &Yaml| Some(true));
            // One that nobody can tell starts, as far as anybody knows.
            if [by_release, by_tag, by_ref]
                .into_iter()
                .flatten()
                .any(|starts| starts != Some(false))
            {
                all.push((file, flow));
            }
        }
        // Those that follow another one are the ones of the default branch.
        let follow = others.iter().filter(|(file, flow)| !is_out(file, flow));
        let mut n = 0;
        while let Some((before, _)) = all.get(n).cloned() {
            let its = || versions(now.iter().chain(&others), before);
            for (file, flow) in follow.clone() {
                let after = on(flow, "workflow_run");
                let follows = after.is_some_and(|after| comes_after(after, before, its()));
                // Two files can have the same name.
                let is_it = |(known, its): &(&str, Yaml)| {
                    known == file && name_of(known, its) == name_of(file, flow)
                };
                if follows && !all.iter().any(is_it) {
                    all.push((file, flow.clone()));
                }
            }
            n += 1;
        }
        let names = all.iter().map(|(file, flow)| name_of(file, flow));
        Some(names.collect())
    }

    /// `"9f2c…" of "release/1.x"`: the commit, and the branch that the call names.
    fn at(&self) -> String {
        let of = self.branch.as_ref();
        let of = of.map(|of| format!(" of {}", whole(of.as_str())));
        format!("{}{}", short(&self.sha()), of.unwrap_or_default())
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

const MAKING: &str = ", making its tag at ";
/// Nobody knows whether it is there.
const MAYBE_MAKING: &str = ", maybe making its tag at ";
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
        if self.target.is_some() {
            let why = format!("It takes no target: name the commit in `commit`. {SEE_REF}.");
            return Some(("no_target", why));
        }
        // Looked up as it is, one that is there would pass for a new one.
        let tag = self.tag.as_str();
        if tag.starts_with("refs/") {
            let such = match tag.strip_prefix("refs/tags/").unwrap_or("v1") {
                "" => String::new(),
                name => format!(" such as {},", quoted(name, 60)),
            };
            let not = quoted(tag, 60);
            let why = format!("It takes a tag by its name alone,{such} and not {not}.");
            return Some(("invalid_tag", why));
        }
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
        let of = self
            .branch
            .as_ref()
            .map(|of| format!("refs/heads/{}", of.as_str()));
        let of = of.unwrap_or_else(|| refs::NO_NAME.into());
        let vars = json!({
            "owner": owner, "name": name, "branch": branch, "tag": full,
            "commit": sha, "released": tag, "head": sha, "of": of,
        });
        let path = format!("repos/{owner}/{name}/actions/workflows?per_page=100");
        let query = query();
        let (found, switches) =
            tokio::join!(all_of(cfg, host, &query, vars), rest(cfg, host, &path));
        let mut seen = match found {
            Ok(seen) => seen,
            Err(error) => {
                // GitHub fails as a whole where it has no such commit to compare.
                let vars = json!({ "owner": owner, "name": name, "commit": self.sha() });
                let there = all_of(cfg, host, COMMIT_QUERY, vars).await?;
                if !there["r0"]["id"].is_string() || !there["r0"]["at"].is_null() {
                    return Err(error);
                }
                there
            }
        };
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
        if Self::is_there(seen) {
            let Some(now) = self.tagged(seen) else {
                let why =
                    format!("The tag {tag} is there, and leads to no commit that can be read.");
                return Some(("tag_unread", why));
            };
            if !now.eq_ignore_ascii_case(&self.sha()) {
                let why = format!("The tag {tag} is at {now}, and not at {}.", self.sha());
                return Some(("tag_moved", why));
            }
            return self.branch.is_some().then(|| {
                let why = format!("It has its tag {tag} already: leave branch out.");
                ("has_tag", why)
            });
        }
        // GitHub makes the tag at any commit that it finds, and it also finds those of
        // strangers' forks.
        let (of, name) = match &self.branch {
            Some(branch) => (
                &seen["r0"]["of"],
                format!("The branch {}", whole(branch.as_str())),
            ),
            None => (&seen["r0"]["defaultBranchRef"], "The default branch".into()),
        };
        let has_it =
            ["BEHIND", "IDENTICAL"].contains(&of["compare"]["status"].as_str().unwrap_or_default());
        (!has_it).then(|| {
            let why = format!(
                "{name} does not have the commit {}. Name the branch of this repository that has it in `branch`, or make one first: GitHub also finds commits of strangers' forks.",
                self.sha()
            );
            ("not_in_branch", why)
        })
    }

    fn fits(&self) -> bool {
        let at = if self.is_draft() { LATER } else { MAYBE_MAKING };
        let how = format!("{}{at}{}, which {STARTS}", self.is(), self.at());
        self.said(how).line(&Heard::default()).is_some()
    }

    fn line(&self, seen: &Value) -> String {
        let there = &seen["r0"];
        let is_known = there["id"].is_string();
        let at = match (is_known, Self::is_there(seen), self.is_draft()) {
            (true, true, _) => ", for its tag at ",
            (_, _, true) => LATER,
            (true, false, false) => MAKING,
            (false, ..) => MAYBE_MAKING,
        };
        let start = format!("{}{at}{}", self.is(), self.at());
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
        if Self::is_there(seen) {
            args.push("--verify-tag".into());
        } else {
            push_opt(&mut args, "--target", Some(self.sha()));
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
                "id": "R", "nameWithOwner": "acme/shop", "at": at, "default": at, "release": null,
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
            format!("{start}, as the latest, maybe making its tag at {at}, which {STARTS}{texts}")
        );
        let odd = call(json!({})).line(&seen(&[("a.yml", "on: 7")], None));
        assert!(odd.contains(STARTS), "{odd}");
        // Also where the default branch has none that nobody can read.
        let mut odd = seen(&[("a.yml", "on: 7")], None);
        odd["r0"]["default"] = commit("d", &FLOWS[..1]);
        let odd = call(json!({})).line(&odd);
        assert!(odd.contains(STARTS), "{odd}");
        // By the branch that the call names.
        let of = json!({ "branch": "release/1.x" });
        let line = call(of.clone()).line(&seen(&FLOWS[..1], None));
        assert!(
            line.contains(&format!("making its tag at {at} of \"release/1.x\", which")),
            "{line}"
        );
        let line = call(of).line(&Value::Null);
        assert!(
            line.contains(&format!(
                "maybe making its tag at {at} of \"release/1.x\", which"
            )),
            "{line}"
        );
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
    fn what_follows_a_workflow_is_said_too() {
        let after = |what: &str| {
            format!("name: {what} after\non: {{ workflow_run: {{ workflows: [{what}] }} }}")
        };
        let (first, second, other) = (after("Publish"), after("Publish after"), after("CI"));
        let mut seen = seen(&FLOWS, Some(SHA));
        let flows = [
            ("a.yml", first.as_str()),
            ("b.yml", second.as_str()),
            ("c.yml", other.as_str()),
            ("off.yml", first.as_str()),
        ];
        seen["r0"]["default"] = commit("d", &flows);
        let line = call(json!({})).line(&seen);
        let wants = ", which starts \"Publish\", \"Publish after\", \"Publish after after\": ";
        assert!(line.contains(wants), "{line}");
        // Nobody can tell what follows.
        for flows in [&[("a.yml", "on: 7")][..], &[]] {
            seen["r0"]["default"] = if flows.is_empty() {
                Value::Null
            } else {
                commit("d", flows)
            };
            let line = call(json!({})).line(&seen);
            assert!(line.contains(STARTS), "{line}");
        }
    }

    #[test]
    fn one_of_the_same_name_that_follows_is_said_too() {
        let mut seen = seen(&FLOWS, Some(SHA));
        let after = "name: Publish\non: { workflow_run: { workflows: [Publish] } }";
        // The same file is the same workflow.
        let flows = [("a.yml", after), ("out.yml", after)];
        seen["r0"]["default"] = commit("d", &flows);
        let line = call(json!({})).line(&seen);
        assert!(
            line.contains(", which starts \"Publish\", \"Publish\": "),
            "{line}"
        );
    }

    #[test]
    fn what_follows_one_without_a_name_is_said() {
        let after = |name: &str, what: &str| {
            format!("name: {name}\non: {{ workflow_run: {{ workflows: [{what}] }} }}")
        };
        let by_path = after("By path", ".github/workflows/plain.yml");
        let by_file = after("By file", "plain.yml");
        // That one has a name, and does not go by its path.
        let named = after("Named", ".github/workflows/out.yml");
        let mut seen = seen(&[("plain.yml", "on: release"), FLOWS[5]], Some(SHA));
        let flows = [
            ("a.yml", by_path.as_str()),
            ("b.yml", by_file.as_str()),
            ("c.yml", named.as_str()),
        ];
        seen["r0"]["default"] = commit("d", &flows);
        let line = call(json!({})).line(&seen);
        let mut all: Vec<&str> = line.split('"').collect();
        all.retain(|part| ["plain.yml", "Publish", "By path", "By file", "Named"].contains(part));
        assert_eq!(
            all,
            ["plain.yml", "Publish", "By path", "By file"],
            "{line}"
        );
    }

    /// By a pattern, and by each name that the first one has.
    #[test]
    fn what_follows_by_a_pattern_or_another_name_is_said() {
        let starts = |name: &str, there: &str, of: &str| {
            let flow = |name: &str| format!("name: {name}\non: release");
            let after = format!("name: Then\non: {{ workflow_run: {{ workflows: {of} }} }}");
            let (here, there) = (flow(name), flow(there));
            let mut seen = seen(&[("a.yml", here.as_str())], Some(SHA));
            let flows = [("a.yml", there.as_str()), ("b.yml", after.as_str())];
            seen["r0"]["default"] = commit("d", &flows);
            call(json!({})).starts(&seen).unwrap().len() == 2
        };
        for (name, of, wants) in [
            ("Build", "'*'", true),
            ("Build", "'Build*'", true),
            ("Docs", "'Build*'", false),
            ("Build", "['*', '!Docs']", true),
            ("Docs", "['*', '!Docs']", false),
            ("Build + Test", "'Build \\+ Test'", true),
        ] {
            assert_eq!(starts(name, name, of), wants, "{name} {of}");
        }
        for (of, wants) in [("[Build]", true), ("[Old]", true), ("[Docs]", false)] {
            assert_eq!(starts("Build", "Old", of), wants, "{of}");
        }
    }

    #[test]
    fn a_tag_is_written_by_its_name_alone() {
        let lacks = |tag: &str| call(json!({ "tag": tag })).lacks();
        for tag in ["v1", "release/v1", "my-refs/v1"] {
            assert_eq!(lacks(tag), None, "{tag}");
        }
        for (tag, name) in [
            ("refs/tags/v1", "v1"),
            ("refs/tags/release/v1", "release/v1"),
            ("refs/heads/main", "v1"),
        ] {
            let (code, why) = lacks(tag).unwrap();
            assert_eq!(code, "invalid_tag");
            assert!(
                why.ends_with(&format!("such as \"{name}\", and not \"{tag}\".")),
                "{why}"
            );
        }
        // There is no name in it.
        let (_, why) = lacks("refs/tags/").unwrap();
        assert!(
            why.ends_with("by its name alone, and not \"refs/tags/\"."),
            "{why}"
        );
    }

    /// GitHub makes a tag at whatever commit it finds, also a stranger's.
    #[test]
    fn a_new_tag_needs_a_branch_that_has_the_commit() {
        let code = |more: Value, default: &str, of: Value, tag: Option<&str>| {
            let mut seen = seen(&FLOWS, tag);
            seen["r0"]["defaultBranchRef"]["compare"]["status"] = json!(default);
            seen["r0"]["of"] = of;
            call(more).problem(&seen, true).map(|(code, _)| code)
        };
        let is = |status: &str| json!({ "compare": { "status": status } });
        let named = json!({ "branch": "release/1.x" });
        let no = Some("not_in_branch");
        for draft in [json!({}), json!({ "draft": true })] {
            for (status, wants) in [
                ("BEHIND", None),
                ("IDENTICAL", None),
                ("AHEAD", no),
                ("DIVERGED", no),
                ("x", no),
            ] {
                assert_eq!(
                    code(draft.clone(), status, Value::Null, None),
                    wants,
                    "{status}"
                );
                let mut more = named.clone();
                more["draft"] = draft["draft"].clone();
                // The named one alone counts, whatever the default one has.
                assert_eq!(
                    code(more.clone(), "DIVERGED", is(status), None),
                    wants,
                    "{status}"
                );
                assert_eq!(code(more, "BEHIND", is(status), None), wants, "{status}");
            }
            // There is no such branch.
            assert_eq!(code(named.clone(), "BEHIND", Value::Null, None), no);
        }
        // A tag that is there stays where it is.
        assert_eq!(code(json!({}), "DIVERGED", Value::Null, Some(SHA)), None);
        assert_eq!(
            code(named, "BEHIND", is("BEHIND"), Some(SHA)),
            Some("has_tag")
        );
    }

    #[test]
    fn what_is_not_as_it_was_read_is_refused() {
        let code = |seen: &Value| call(json!({})).problem(seen, true).map(|(code, _)| code);
        assert_eq!(code(&seen(&FLOWS, None)), None);
        assert_eq!(code(&seen(&FLOWS, Some(SHA))), None);
        assert_eq!(code(&seen(&FLOWS, Some("a7733e1"))), Some("tag_moved"));
        // It is there, and nobody can say where.
        let mut far = seen(&FLOWS, None);
        for target in [
            json!({ "target": { "target": { "target": {} } } }),
            json!({}),
            Value::Null,
        ] {
            far["r0"]["tag"] = json!({ "id": "T", "target": target });
            assert_eq!(code(&far), Some("tag_unread"));
            assert!(
                call(json!({}))
                    .args(&far)
                    .contains(&"--verify-tag".to_string())
            );
        }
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
        assert_eq!(lacks(json!({ "target": "main" })), Some("no_target"));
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
