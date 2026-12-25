//! What a pull request changes and which workflows there are around it: at its
//! newest commit, at the branch it goes into and at the default branch.

use std::collections::BTreeMap;

use iii_sdk::errors::Error;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::branches::{takes, touches};
use super::super::workflows::{self, OF_COMMIT, on};
use super::deploys::OF_PAST;
use super::events::OF_FROM;
use super::look::Ends;
use crate::config::Config;
use crate::reads::gh::{graphql, rest};
use crate::repo::Repo;

/// As many files as GitHub itself goes by for a filter of paths.
const MOST_FILES: usize = 300;
const OF_FILES: &str = "{ totalCount pageInfo { endCursor } nodes { path changeType } }";
/// Without these a pull request never starts a workflow by what is pushed to it.
const BY_PUSH: [&str; 3] = ["opened", "synchronize", "reopened"];

fn question() -> String {
    format!(
        "query($owner: String!, $name: String!, $number: Int!) {{
  r0: repository(owner: $owner, name: $name) {{
    id
    default: object(expression: \"HEAD\") {OF_COMMIT}
    item: pullRequest(number: $number) {{
      headRefOid headRefName
      files(first: 100) {OF_FILES}
      commits(last: 1) {{ nodes {{ commit {OF_COMMIT} }} }}
      baseRef {{ name target {OF_COMMIT} past: target {OF_PAST} from: associatedPullRequests(states: OPEN, first: 10) {OF_FROM} }}
    }}
  }}
}}"
    )
}

fn more_files() -> String {
    format!(
        "query($owner: String!, $name: String!, $number: Int!, $after: String!) {{
  r0: repository(owner: $owner, name: $name) {{
    item: pullRequest(number: $number) {{ headRefOid files(first: 100, after: $after) {OF_FILES} }}
  }}
}}"
    )
}

pub(super) fn documents() -> Vec<(&'static str, String)> {
    vec![
        ("merging, around it", question()),
        ("merging, more files", more_files()),
    ]
}

#[derive(Debug, Clone, Default)]
pub(super) struct Around {
    pub data: Value,
    /// The paths it changes, and whether these are all.
    pub files: Vec<String>,
    pub are_all: bool,
    /// There are more of them than were told, whatever their names were.
    pub is_cut: bool,
    /// By the name of its file, whether a workflow is switched on: none when GitHub
    /// does not say.
    pub on: Option<BTreeMap<String, bool>>,
}

fn paths(files: &Value) -> Option<Vec<String>> {
    let nodes = files["nodes"].as_array()?.iter();
    nodes
        .map(|one| one["path"].as_str().map(str::to_string))
        .collect()
}

/// GitHub does not say here what the name of a moved one was, and that counts too.
fn has_moved(files: &Value) -> bool {
    let nodes = files["nodes"].as_array();
    nodes.is_none_or(|all| all.iter().any(|one| one["changeType"] == "RENAMED"))
}

pub(super) async fn look(cfg: &Config, to: &Repo, number: u64) -> Result<Around, Error> {
    let (host, owner, name) = to.parts();
    let vars = json!({ "owner": owner, "name": name, "number": number });
    let path = format!("repos/{owner}/{name}/actions/workflows?per_page=100");
    let question = question();
    let (found, switches) = tokio::join!(
        graphql(cfg, host, &question, vars.clone()),
        rest(cfg, host, &path)
    );
    let data = found?.data;
    let mut around = Around {
        on: switches.ok().as_ref().and_then(switched),
        ..Around::default()
    };
    let mut list = data["r0"]["item"]["files"].clone();
    let head = data["r0"]["item"]["headRefOid"].clone();
    let total = list["totalCount"].as_u64().unwrap_or(u64::MAX);
    let mut has_all_names = true;
    while let Some(paths) = paths(&list) {
        has_all_names &= !has_moved(&list);
        around.files.extend(paths);
        let told = around.files.len();
        let after = list["pageInfo"]["endCursor"].as_str().map(str::to_string);
        let (Some(after), true) = (after, told < MOST_FILES && (told as u64) < total) else {
            break;
        };
        let mut vars = vars.clone();
        vars["after"] = json!(after);
        let next = graphql(cfg, host, &more_files(), vars).await?.data;
        if next["r0"]["item"]["headRefOid"] != head {
            break;
        }
        list = next["r0"]["item"]["files"].clone();
        if list["nodes"].as_array().is_none_or(Vec::is_empty) {
            break;
        }
    }
    around.is_cut = around.files.len() as u64 != total;
    around.are_all = has_all_names && !around.is_cut;
    around.data = data;
    Ok(around)
}

/// The workflows by the names of their files. More than a page of them is not all.
fn switched(told: &Value) -> Option<BTreeMap<String, bool>> {
    let all = told["workflows"].as_array()?;
    let one = |one: &Value| {
        let name = one["path"].as_str()?.strip_prefix(".github/workflows/")?;
        Some((name.to_string(), one["state"] == "active"))
    };
    (told["total_count"] == all.len()).then(|| all.iter().filter_map(one).collect())
}

impl Around {
    fn item(&self) -> &Value {
        &self.data["r0"]["item"]
    }
    pub(super) fn newest(&self) -> &Value {
        &self.item()["commits"]["nodes"][0]["commit"]
    }
    /// The newest commit of the branch it goes into.
    pub(super) fn into(&self) -> &Value {
        &self.item()["baseRef"]["target"]
    }

    /// The name of that branch.
    pub(super) fn base(&self) -> Option<&str> {
        self.item()["baseRef"]["name"].as_str()
    }
    /// The last commits of that branch.
    pub(super) fn past(&self) -> Option<&Value> {
        self.item()["baseRef"]["past"].get("history")
    }

    /// The branch it comes from.
    pub(super) fn head(&self) -> Option<&str> {
        self.item()["headRefName"].as_str()
    }
    /// The open pull requests that come from the branch it goes into.
    pub(super) fn fed(&self) -> &Value {
        &self.item()["baseRef"]["from"]
    }

    /// Whether one of its files is what GitHub runs by itself.
    pub(super) fn changes_github(&self) -> Option<bool> {
        let is_one = |path: &String| {
            let first = path.split('/').next().unwrap_or_default();
            first.eq_ignore_ascii_case(".github")
        };
        match self.files.iter().any(is_one) {
            true => Some(true),
            false => self.are_all.then_some(false),
        }
    }

    /// Whether it is about these two commits: something may have moved since.
    pub(super) fn is_about(&self, ends: &Ends) -> bool {
        self.item()["headRefOid"] == ends.head.as_str()
            && self.newest()["oid"] == ends.head.as_str()
            && self.into()["oid"] == ends.tip.as_str()
    }

    /// Switched off it never starts. Not told is on.
    pub(super) fn is_on(&self, file: &str) -> bool {
        let known = self.on.as_ref().and_then(|on| on.get(file));
        known != Some(&false)
    }

    /// Whether a workflow starts by itself with what is pushed to the pull request,
    /// so that a check of it has to be there. None when nobody can tell.
    pub(super) fn is_checked(&self) -> Option<bool> {
        let base = self.base()?;
        let head = self.head()?;
        let mut is_sure = true;
        // Where GitHub reads the workflows for each event: from the merge of the
        // two for the first, from the default branch for the second, which was the
        // one it goes into until December 2025, and from what is pushed.
        let of_pull = ("pull_request", base);
        let of_target = ("pull_request_target", base);
        for (commit, events) in [
            (self.newest(), &[of_pull, ("push", head)][..]),
            (self.into(), &[of_pull, of_target]),
            (&self.data["r0"]["default"], &[of_target]),
        ] {
            let Some(flows) = workflows::read(commit) else {
                is_sure = false;
                continue;
            };
            for (_, flow) in flows.iter().filter(|(file, _)| self.is_on(file)) {
                match self.starts(flow.as_ref(), events) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => is_sure = false,
                }
            }
        }
        is_sure.then_some(false)
    }

    fn starts(&self, flow: Option<&Yaml>, events: &[(&str, &str)]) -> Option<bool> {
        let flow = flow?;
        let mut is_sure = true;
        for (event, branch) in events {
            let Some(more) = on(flow, event) else {
                continue;
            };
            let all = [
                is_by_push(more),
                takes(more, branch),
                touches(more, &self.files, self.are_all),
            ];
            if all.contains(&Some(false)) {
                continue;
            }
            if !all.contains(&None) {
                return Some(true);
            }
            is_sure = false;
        }
        is_sure.then_some(false)
    }
}

/// Whether one of the types of an event comes by itself with a push.
fn is_by_push(event: &Yaml) -> Option<bool> {
    has_type(event, &BY_PUSH)
}

/// Whether a workflow takes one of these types of a pull request's event.
pub(super) fn has_type(event: &Yaml, types: &[&str]) -> Option<bool> {
    let is_one = |one: &str| types.iter().any(|by| by.eq_ignore_ascii_case(one));
    match event.get("types") {
        None | Some(Yaml::Null) => Some(BY_PUSH.into_iter().any(is_one)),
        Some(Yaml::String(one)) => Some(is_one(one)),
        Some(Yaml::Sequence(all)) => {
            let all: Option<Vec<&str>> = all.iter().map(Yaml::as_str).collect();
            Some(all?.into_iter().any(is_one))
        }
        Some(_) => None,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const HEAD: &str = "9f2c1ab000000000000000000000000000000000";

    pub(crate) fn commit(oid: &str, flows: &[(&str, &str)]) -> Value {
        let files: Vec<Value> = flows
            .iter()
            .map(|(name, text)| json!({ "name": name, "object": { "text": text, "isTruncated": false } }))
            .collect();
        json!({
            "oid": oid, "tree": { "entries": [{ "name": ".github" }] },
            "github": { "object": { "entries": [{ "name": "workflows" }] } },
            "workflows": { "object": { "entries": files } }
        })
    }

    /// `newest`, `into` and `default`: the workflows there.
    pub(crate) fn around(flows: [&[(&str, &str)]; 3], files: &[&str]) -> Around {
        let [newest, into, default] = flows;
        Around {
            data: json!({ "r0": {
                "default": commit("d", default),
                "item": {
                    "headRefOid": HEAD, "headRefName": "backoff",
                    "commits": { "nodes": [{ "commit": commit(HEAD, newest) }] },
                    "baseRef": { "name": "main", "target": commit("b", into), "past": { "history": { "nodes": [] } }, "from": { "totalCount": 0, "nodes": [] } }
                }
            } }),
            files: files.iter().map(|file| file.to_string()).collect(),
            are_all: true,
            is_cut: false,
            on: Some(BTreeMap::new()),
        }
    }

    #[test]
    fn a_workflow_that_checks_it_is_found() {
        for (flow, places, wants) in [
            ("on: pull_request", [true, true, false], Some(true)),
            ("on: [push]", [true, false, false], Some(true)),
            ("on: { push: { branches: [main] } }", [true; 3], Some(false)),
            ("on: { push: { tags: ['v*'] } }", [true; 3], Some(false)),
            ("on: pull_request_target", [false, true, true], Some(true)),
            (
                "on: { pull_request: { branches: [next] } }",
                [true; 3],
                Some(false),
            ),
            (
                "on: { pull_request: { types: [labeled] } }",
                [true; 3],
                Some(false),
            ),
            (
                "on: { pull_request: { types: [labeled, synchronize] } }",
                [true, true, false],
                Some(true),
            ),
            (
                "on: { pull_request: { types: { a: b } } }",
                [true, true, false],
                None,
            ),
            (
                "on: { pull_request: { paths: ['server/**'] } }",
                [true; 3],
                Some(false),
            ),
            (
                "on: { pull_request: { paths: ['docs/**'] } }",
                [true, true, false],
                Some(true),
            ),
            (
                "on: { pull_request: { paths: ['docs/[a-c].md'] } }",
                [true, true, false],
                None,
            ),
            (
                "on: { schedule: [{ cron: '1 1 * * *' }], workflow_dispatch: }",
                [true; 3],
                Some(false),
            ),
            ("on: 7", [true; 3], None),
            (": : :", [true; 3], None),
        ] {
            let one = [("ci.yml", flow)];
            for place in 0..3 {
                let mut flows: [&[(&str, &str)]; 3] = [&[], &[], &[]];
                flows[place] = &one;
                let got = around(flows, &["docs/a.md"]).is_checked();
                let wants = if places[place] { wants } else { Some(false) };
                assert_eq!(got, wants, "{flow} at {place}");
            }
        }
        assert_eq!(around([&[], &[], &[]], &["a"]).is_checked(), Some(false));
    }

    #[test]
    fn what_is_not_told_can_be_one() {
        let paths = [("ci.yml", "on: { pull_request: { paths: ['server/**'] } }")];
        let mut some = around([&paths, &[], &[]], &["docs/a.md"]);
        assert_eq!(some.is_checked(), Some(false));
        some.are_all = false;
        assert_eq!(some.is_checked(), None);
        // Switched off, and not told whether it is.
        let one = [("ci.yml", "on: pull_request")];
        let mut some = around([&one, &one, &[]], &["a"]);
        some.on = Some(BTreeMap::from([("ci.yml".into(), false)]));
        assert_eq!(some.is_checked(), Some(false));
        some.on = None;
        assert_eq!(some.is_checked(), Some(true));
        for gone in [
            "/r0/default",
            "/r0/item/commits/nodes/0/commit",
            "/r0/item/baseRef/target",
            "/r0/item/baseRef/name",
            "/r0/item/headRefName",
        ] {
            let mut some = around([&[], &[], &[]], &["a"]);
            *some.data.pointer_mut(gone).unwrap() = Value::Null;
            assert_eq!(some.is_checked(), None, "{gone}");
        }
        assert_eq!(Around::default().is_checked(), None);
    }

    #[test]
    fn it_is_about_the_two_commits_that_were_compared() {
        let ends = |head: &str, tip: &str| Ends {
            name: "backoff".into(),
            head: head.into(),
            into: "main".into(),
            tip: tip.into(),
            since: None,
            is_line: true,
            messages: None,
            commits: None,
        };
        let some = around([&[], &[], &[]], &[]);
        assert!(some.is_about(&ends(HEAD, "b")));
        assert!(!some.is_about(&ends(HEAD, "c")) && !some.is_about(&ends("b", "b")));
        assert!(!Around::default().is_about(&ends(HEAD, "b")));
    }

    #[test]
    fn a_page_of_what_is_told_is_read_whole_or_not() {
        let told = json!({ "total_count": 2, "workflows": [
            { "path": ".github/workflows/ci.yml", "state": "active" },
            { "path": ".github/workflows/old.yml", "state": "disabled_manually" },
        ] });
        let on = switched(&told).unwrap();
        assert_eq!((on["ci.yml"], on["old.yml"]), (true, false));
        let part = json!({ "total_count": 3, "workflows": told["workflows"] });
        assert_eq!(switched(&part), None);
        assert_eq!(switched(&json!({})), None);
        let mut files = json!({ "nodes": [
            { "path": "a", "changeType": "MODIFIED" }, { "path": "b", "changeType": "ADDED" }
        ] });
        assert_eq!(paths(&files), Some(vec!["a".to_string(), "b".into()]));
        assert!(!has_moved(&files));
        files["nodes"][1]["changeType"] = json!("RENAMED");
        assert!(has_moved(&files) && has_moved(&Value::Null));
        assert_eq!(paths(&json!({ "nodes": [{ "path": null }] })), None);
    }
}
