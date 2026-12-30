//! What a pull request changes and which workflows there are around it: at its
//! newest commit, at the branch it goes into and at the default branch.

use std::collections::{BTreeMap, BTreeSet};

use iii_sdk::errors::Error;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::branches::{takes, touches};
use super::super::workflows::{self, OF_COMMIT, is_empty, on, part};
use super::closing;
use super::deploys::{OF_PAST, is_foreign};
use super::look::Ends;
use super::pulls::OF_FROM;
use crate::config::Config;
use crate::reads::gh::{args, graphql, push_host, rest, run};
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
    id nameWithOwner
    default: object(expression: \"HEAD\") {OF_COMMIT}
    item: pullRequest(number: $number) {{
      headRefOid headRefName title closingIssuesReferences(first: 1) {{ totalCount }}
      brings: commits(first: 100) {{ totalCount nodes {{ commit {{ message }} }} }}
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
    /// What those that it renames were called before.
    pub olds: Vec<String>,
    pub are_all: bool,
    /// There are more of them than were told, whatever their names were.
    pub is_cut: bool,
    /// By the name of its file, whether a workflow is switched on: none when GitHub
    /// does not say.
    pub on: Option<BTreeMap<String, bool>>,
    /// Whether GitHub checks it with a workflow of its own, which has no file: none
    /// when it does not say.
    pub scans: Option<bool>,
    /// The names of all of those without a file that are switched on, such as the one that
    /// builds GitHub Pages: none when GitHub does not say.
    pub apart: Option<Vec<String>>,
}

/// The workflows that start by themselves with what is pushed to the pull request,
/// surely or maybe: by the name of its file, the events of each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Listening {
    pub files: BTreeMap<String, BTreeSet<&'static str>>,
    /// The same, with those events alone that come with each commit. One with
    /// `types: [opened]` says nothing about a later one, so it can pass and is not
    /// missed.
    pub each: BTreeMap<String, BTreeSet<&'static str>>,
    is_sure: bool,
    /// Nothing else can be there: no scan of GitHub's own.
    is_all: bool,
}

/// Which checks have to be there.
#[derive(Debug, Clone, Copy)]
pub(super) enum Wanted<'a> {
    Nothing,
    /// One that passed, of whatever workflow.
    One,
    /// Of each of these a run, and one that passed.
    These(&'a Listening),
    /// Nobody can tell.
    Unknown,
}

/// From these GitHub takes the code of the pull request.
const OF_ITS_CODE: [&str; 2] = ["push", "pull_request"];

fn is_of_its_code(events: &BTreeSet<&str>) -> bool {
    OF_ITS_CODE.iter().any(|event| events.contains(event))
}

impl Listening {
    /// Whether a run says that this workflow looked at the commit. The two events that
    /// take its code stand in for each other. `pull_request_target`, which takes that
    /// of the default branch, stands in for neither.
    pub(super) fn counts(&self, file: &str, event: &str) -> bool {
        let events = self.files.get(file);
        events.is_some_and(|events| {
            events.contains(event) && (OF_ITS_CODE.contains(&event) || !is_of_its_code(events))
        })
    }

    /// The same for one that has to be there with each commit.
    pub(super) fn is_run(&self, file: &str, event: &str) -> bool {
        let events = self.files.get(file);
        let is_code = self.each.get(file).is_some_and(is_of_its_code);
        events.is_some_and(|events| events.contains(event))
            && (!is_code || OF_ITS_CODE.contains(&event))
    }

    pub(super) fn wanted(&self) -> Wanted<'_> {
        match (self.files.is_empty(), self.is_all) {
            (false, _) => Wanted::These(self),
            (true, true) => Wanted::Nothing,
            (true, false) => Wanted::One,
        }
    }
}

fn paths(files: &Value) -> Option<Vec<String>> {
    let nodes = files["nodes"].as_array()?.iter();
    nodes
        .map(|one| one["path"].as_str().map(str::to_string))
        .collect()
}

/// How many are renamed. GitHub does not say here what they were called before.
fn moved(files: &Value) -> usize {
    let nodes = files["nodes"].as_array().into_iter().flatten();
    nodes.filter(|one| one["changeType"] == "RENAMED").count()
}

/// What they were called: one request, for which there have to be a hundred files at
/// most.
async fn olds(cfg: &Config, to: &Repo, number: u64) -> Option<Vec<String>> {
    let (host, owner, name) = to.parts();
    let path = format!("repos/{owner}/{name}/pulls/{number}/files?per_page=100");
    const ASKS: &str = "[.[] | select(.status == \"renamed\") | .previous_filename]";
    let mut args = args(["api", &path, "--jq", ASKS]);
    push_host(&mut args, host);
    let out = run(cfg, &args, None).await.ok()?;
    if out.exit_code != Some(0) {
        return None;
    }
    serde_json::from_str(out.stdout.trim()).ok()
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
    let switches = switches.unwrap_or_default();
    let mut around = Around {
        on: switched(&switches),
        scans: scans(&switches),
        apart: apart(&switches),
        ..Around::default()
    };
    let mut list = data["r0"]["item"]["files"].clone();
    let head = data["r0"]["item"]["headRefOid"].clone();
    let total = list["totalCount"].as_u64().unwrap_or(u64::MAX);
    let mut many = 0;
    while let Some(paths) = paths(&list) {
        many += moved(&list);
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
    if many > 0 && !around.is_cut && total <= 100 {
        around.olds = olds(cfg, to, number).await.unwrap_or_default();
    }
    around.are_all = around.olds.len() == many && !around.is_cut;
    around.data = data;
    Ok(around)
}

/// The workflows by the names of their files. More than a page of them is not all.
pub(in super::super) fn switched(told: &Value) -> Option<BTreeMap<String, bool>> {
    let all = told["workflows"].as_array()?;
    let one = |one: &Value| {
        let name = one["path"].as_str()?.strip_prefix(".github/workflows/")?;
        // A state that is not known here can be that of one which starts.
        let state = one["state"].as_str().unwrap_or_default();
        Some((name.to_string(), !state.starts_with("disabled")))
    };
    (told["total_count"] == all.len()).then(|| all.iter().filter_map(one).collect())
}

/// The names of those that have no file.
fn apart(told: &Value) -> Option<Vec<String>> {
    let all = told["workflows"].as_array()?;
    let is_one = |one: &&Value| {
        let [path, state] = ["path", "state"].map(|key| one[key].as_str().unwrap_or_default());
        !path.starts_with(".github/workflows/") && !state.starts_with("disabled")
    };
    let names = all.iter().filter(is_one);
    let names = names.map(|one| one["name"].as_str().map(str::to_string));
    names
        .collect::<Option<_>>()
        .filter(|_| told["total_count"] == all.len())
}

/// Code scanning by GitHub's own setup: it is in the same list, without a file.
fn scans(told: &Value) -> Option<bool> {
    let all = told["workflows"].as_array()?;
    let is_scan = |one: &Value| {
        let path = one["path"].as_str().unwrap_or_default();
        let state = one["state"].as_str().unwrap_or_default();
        path.starts_with("dynamic/github-code-scanning/") && !state.starts_with("disabled")
    };
    (told["total_count"] == all.len()).then(|| all.iter().any(is_scan))
}

/// Whether two branches may be the same one, by the newest commit of each: surely not
/// with two commits, and nobody can tell without one.
pub(super) fn may_be_same(one: &Value, other: &Value) -> bool {
    let ids = [&one["oid"], &other["oid"]];
    ids.iter().any(|id| !id.is_string()) || ids[0] == ids[1]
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
    /// The newest commit of the default branch.
    pub(super) fn at_default(&self) -> &Value {
        &self.data["r0"]["default"]
    }
    /// Whether it may go into that one.
    pub(super) fn may_be_default(&self) -> bool {
        may_be_same(self.into(), self.at_default())
    }
    /// Whether the merge may close an issue. GitHub does that for a merge into the default
    /// branch alone: for each issue that is linked to it, and for a word like `Fixes` in
    /// the message of a commit, which links nothing.
    pub(super) fn may_close(&self) -> bool {
        if !self.may_be_default() {
            return false;
        }
        let item = self.item();
        let brings = &item["brings"];
        let nodes = brings["nodes"].as_array();
        let nodes = nodes.filter(|all| brings["totalCount"] == all.len());
        let messages: Option<Vec<&str>> = nodes.and_then(|all| {
            let messages = all.iter().map(|one| one["commit"]["message"].as_str());
            messages.collect()
        });
        let (Some(title), Some(messages)) = (item["title"].as_str(), messages) else {
            return true;
        };
        // As a squash puts them together.
        let texts: Vec<&str> = std::iter::once(title).chain(messages).collect();
        item["closingIssuesReferences"]["totalCount"] != 0
            || closing::may_close(&closing::joined(&texts))
    }
    /// The open pull requests that come from the branch it goes into.
    pub(super) fn fed(&self) -> &Value {
        &self.item()["baseRef"]["from"]
    }

    /// The names of all that it changes, also those from before.
    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        self.files.iter().chain(&self.olds)
    }

    /// Whether a workflow takes one of its files. Nobody says which name of a renamed
    /// one GitHub goes by: where that matters nobody can tell.
    pub(super) fn touches(&self, event: &Yaml) -> Option<bool> {
        let now = touches(event, &self.files, self.are_all);
        if self.olds.is_empty() {
            return now;
        }
        let names: Vec<String> = self.names().cloned().collect();
        now.filter(|_| touches(event, &names, self.are_all) == now)
    }

    /// Whether one of its files is what GitHub runs by itself.
    pub(super) fn changes_github(&self) -> Option<bool> {
        let is_one = |path: &String| {
            let first = path.split('/').next().unwrap_or_default();
            first.eq_ignore_ascii_case(".github")
        };
        match self.names().any(is_one) {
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

    /// Whether it can run here at all: switched on, and not for another repository.
    pub(super) fn runs(&self, file: &str, flow: &Yaml) -> bool {
        self.is_on(file) && !is_foreign(flow, self.repository())
    }

    /// The name of the repository, as GitHub has it now.
    pub(super) fn repository(&self) -> Option<&str> {
        self.data["r0"]["nameWithOwner"].as_str()
    }

    /// What starts by itself with a push to the pull request, so that a check of it
    /// has to be there. None when nobody can tell. What the branch it goes into has
    /// counts for each event, whatever the pull request makes of it.
    pub(super) fn listening(&self) -> Option<Listening> {
        self.at([true; 3])
    }

    /// The same by what the branch it goes into has.
    pub(super) fn at_base(&self) -> Option<Listening> {
        self.at([false, true, false])
    }

    /// At its newest commit, at the branch it goes into, and at the default branch.
    fn at(&self, places: [bool; 3]) -> Option<Listening> {
        let base = self.base()?;
        let head = self.head()?;
        let mut all = Listening {
            is_all: self.scans == Some(false),
            ..Listening::default()
        };
        // Where GitHub reads the workflows for each event: from the merge of the
        // two for the first, from the default branch for the second, which was the
        // one it goes into until December 2025, and from what is pushed.
        let of_pull = ("pull_request", base);
        let of_target = ("pull_request_target", base);
        let of_push = ("push", head);
        let all_of_them = [
            (self.newest(), &[of_pull, of_push][..]),
            (self.into(), &[of_pull, of_target, of_push]),
            (&self.data["r0"]["default"], &[of_target]),
        ];
        let wanted = all_of_them.into_iter().zip(places);
        for (commit, events) in wanted.filter_map(|(one, is)| is.then_some(one)) {
            for (file, flow) in workflows::read(commit)? {
                if self.is_on(file) {
                    self.hears(file, flow.as_ref(), events, &mut all);
                }
            }
        }
        Some(all)
    }

    /// Adds a workflow with those of the events that it may start with.
    fn hears(
        &self,
        file: &str,
        flow: Option<&Yaml>,
        events: &[(&'static str, &str)],
        all: &mut Listening,
    ) {
        for (event, branch) in events {
            // One that can't be read may listen to each of them.
            let (starts, is_each) = match flow {
                None => (None, true),
                Some(flow) => {
                    let Some(more) = on(flow, event) else {
                        continue;
                    };
                    let parts = [is_by_push(more), takes(more, branch), self.touches(more)];
                    let starts = if parts.contains(&Some(false)) {
                        Some(false)
                    } else {
                        (!parts.contains(&None)).then_some(true)
                    };
                    let is_push = *event == "push";
                    (
                        starts,
                        is_push || has_type(more, &["synchronize"]) != Some(false),
                    )
                }
            };
            if starts == Some(false) {
                continue;
            }
            all.is_sure |= starts == Some(true);
            all.files
                .entry(file.to_string())
                .or_default()
                .insert(*event);
            if is_each {
                all.each.entry(file.to_string()).or_default().insert(*event);
            }
        }
    }

    /// Whether a check has to be there at all.
    pub(super) fn is_checked(&self) -> Option<bool> {
        let all = self.listening()?;
        match all.wanted() {
            Wanted::Nothing => Some(false),
            _ => all.is_sure.then_some(true),
        }
    }
}

/// Whether one of the types of an event comes by itself with a push.
fn is_by_push(event: &Yaml) -> Option<bool> {
    has_type(event, &BY_PUSH)
}

/// Whether a workflow takes one of these types of an event that starts it with each of
/// them, when it names none.
pub(in super::super) fn has_kind(event: &Yaml, kinds: &[&str]) -> Option<bool> {
    match part(event, "types") {
        None | Some(Yaml::Null) => Some(true),
        _ => has_type(event, kinds),
    }
}

/// Whether a workflow takes one of these types of a pull request's event.
pub(in super::super) fn has_type(event: &Yaml, types: &[&str]) -> Option<bool> {
    let is_one = |one: &str| types.iter().any(|by| by.eq_ignore_ascii_case(one));
    match part(event, "types") {
        None | Some(Yaml::Null) => Some(BY_PUSH.into_iter().any(is_one)),
        Some(list) if is_empty(list) => None,
        Some(Yaml::String(one)) => Some(is_one(one)),
        Some(Yaml::Sequence(all)) => {
            let all: Option<Vec<&str>> = all.iter().map(Yaml::as_str).collect();
            Some(all?.into_iter().any(is_one))
        }
        Some(_) => None,
    }
}

#[cfg(test)]
pub(in super::super) mod tests {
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
    pub(in super::super) fn around(flows: [&[(&str, &str)]; 3], files: &[&str]) -> Around {
        let [newest, into, default] = flows;
        Around {
            data: json!({ "r0": {
                "nameWithOwner": "acme/shop",
                "default": commit("d", default),
                "item": {
                    "headRefOid": HEAD, "headRefName": "backoff", "title": "Retry",
                    "closingIssuesReferences": { "totalCount": 0 },
                    "brings": { "totalCount": 1, "nodes": [{ "commit": { "message": "Work" } }] },
                    "commits": { "nodes": [{ "commit": commit(HEAD, newest) }] },
                    "baseRef": { "name": "main", "target": commit("b", into), "past": { "history": { "nodes": [] } }, "from": { "totalCount": 0, "nodes": [] } }
                }
            } }),
            files: files.iter().map(|file| file.to_string()).collect(),
            olds: Vec::new(),
            are_all: true,
            is_cut: false,
            on: Some(BTreeMap::new()),
            scans: Some(false),
            apart: Some(Vec::new()),
        }
    }

    /// The same where it goes into the default branch.
    pub(in super::super) fn into_default(
        newest: &[(&str, &str)],
        into: &[(&str, &str)],
        files: &[&str],
    ) -> Around {
        let mut some = around([newest, into, &[]], files);
        some.data["r0"]["default"] = Around::into(&some).clone();
        some
    }

    #[test]
    fn those_of_githubs_own_are_told_by_their_names() {
        let one = |path: &str, name: Value, state: &str| json!({ "path": path, "name": name, "state": state });
        let of = |all: &[Value]| apart(&json!({ "total_count": all.len(), "workflows": all }));
        let pages = "dynamic/pages/pages-build-deployment";
        let own = one(".github/workflows/ci.yml", json!("CI"), "active");
        let built = one(pages, json!("pages-build-deployment"), "active");
        let off = one(pages, json!("x"), "disabled_manually");
        let wants = Some(vec!["pages-build-deployment".to_string()]);
        assert_eq!(of(&[own.clone(), built, off]), wants);
        assert_eq!(of(&[own]), Some(Vec::new()));
        assert_eq!(of(&[one(pages, Value::Null, "active")]), None);
        assert_eq!(apart(&json!({})), None);
    }

    /// What GitHub makes of an empty list it does not say.
    #[test]
    fn the_types_of_an_event_are_told_or_not() {
        for (event, wants) in [
            ("", Some(false)),
            ("{ types: }", Some(false)),
            ("{ types: [closed] }", Some(true)),
            ("{ types: Closed }", Some(true)),
            ("{ Types: [closed] }", Some(true)),
            ("{ types: [opened] }", Some(false)),
            ("{ types: [] }", None),
            ("{ types: '' }", None),
            ("{ types: [7] }", None),
        ] {
            let event: Yaml = serde_yaml_ng::from_str(event).unwrap();
            assert_eq!(has_type(&event, &["closed"]), wants, "{event:?}");
        }
    }

    #[test]
    fn a_workflow_that_checks_it_is_found() {
        for (flow, places, wants) in [
            ("on: pull_request", [true, true, false], Some(true)),
            ("on: [push]", [true, true, false], Some(true)),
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
        // Only what somebody or GitHub switched off is off.
        for (state, is_on) in [
            ("active", true),
            ("deleted", true),
            ("disabled_inactivity", false),
            ("disabled_fork", false),
        ] {
            let one = json!({ "total_count": 1, "workflows": [{ "path": ".github/workflows/ci.yml", "state": state }] });
            assert_eq!(switched(&one).unwrap()["ci.yml"], is_on, "{state}");
            let scan = json!({ "total_count": 1, "workflows": [{ "path": "dynamic/github-code-scanning/codeql", "state": state }] });
            assert_eq!(scans(&scan), Some(is_on), "{state}");
        }
        let bots = json!({ "total_count": 1, "workflows": [{ "path": "dynamic/dependabot/dependabot-updates", "state": "active" }] });
        assert_eq!((scans(&told), scans(&bots)), (Some(false), Some(false)));
        assert_eq!(
            (
                scans(&json!({ "total_count": 3, "workflows": [] })),
                scans(&json!({}))
            ),
            (None, None)
        );
        let part = json!({ "total_count": 3, "workflows": told["workflows"] });
        assert_eq!(switched(&part), None);
        assert_eq!(super::apart(&part), None);
        assert_eq!(switched(&json!({})), None);
        let mut files = json!({ "nodes": [
            { "path": "a", "changeType": "MODIFIED" }, { "path": "b", "changeType": "ADDED" }
        ] });
        assert_eq!(paths(&files), Some(vec!["a".to_string(), "b".into()]));
        assert_eq!(moved(&files), 0);
        files["nodes"][1]["changeType"] = json!("RENAMED");
        assert_eq!((moved(&files), moved(&Value::Null)), (1, 0));
        assert_eq!(paths(&json!({ "nodes": [{ "path": null }] })), None);
    }
}
