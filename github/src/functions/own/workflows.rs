//! Whether a call starts something: GitHub runs a workflow for a comment, a
//! label, a push or a run that ended, and most of them with the repository's
//! secrets.
//!
//! What the workflows themselves say is all that is read, on the default branch
//! and in the commit that GitHub takes them from. A script or an action that
//! they call can look at the labels too, and nothing here sees it.

use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::local::is_unread;
use super::{branches, conditions};

/// What is asked of a commit: its workflows, and what tells "none" from "not
/// said".
pub(crate) const OF_COMMIT: &str = r#"{ ... on Commit {
      oid message tree { entries { name } }
      github: file(path: ".github") { oid object { ... on Tree { entries { name } } } }
      workflows: file(path: ".github/workflows") {
        object { ... on Tree { entries { name object { ... on Blob { text isTruncated } } } } }
      }
    } }"#;

/// What is asked of the commit that a new branch starts at: whether its workflows,
/// and the actions beside them, are those of the default branch.
pub(super) const OF_START: &str = r#"{ ... on Commit {
      oid message github: file(path: ".github") { oid }
    } }"#;

/// An event of GitHub's, and those of its types that count: none for all.
pub(super) type Event = (&'static str, &'static [&'static str]);

/// Where GitHub reads workflows for a call, beside the default branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Also<'a> {
    /// The commit that a push builds on.
    Commit(&'a str),
    /// Where a new branch starts: at a commit, or at the end of a branch.
    Start(&'a str),
    StartOf(&'a str),
    /// The newest commit of the pull request and the branch it goes into, since
    /// GitHub merges the two; with the one that it is to go into from now on.
    Pull(Option<&'a str>),
    /// The commit of the run.
    Run,
}

/// What a call does that a workflow can start with.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Acts<'a> {
    /// It sets or takes away a label, or runs again what one started.
    pub labels: bool,
    pub events: &'static [Event],
    /// The branch it makes, or commits to.
    pub pushes: Option<&'a str>,
    /// The message of its commit.
    pub message: Option<&'a str>,
    pub also: Option<Also<'a>>,
}

impl Acts<'_> {
    pub(super) fn any(&self) -> bool {
        self.labels || !self.events.is_empty() || self.pushes.is_some()
    }

    /// The commit that is pushed, as git finds it.
    pub(super) fn pushed(&self) -> Option<String> {
        match self.also.filter(|_| self.any())? {
            Also::Commit(commit) | Also::Start(commit) => Some(commit.to_string()),
            Also::StartOf(branch) => Some(format!("refs/heads/{branch}")),
            Also::Pull(_) | Also::Run => None,
        }
    }

    /// The branch that the pull request is to go into.
    pub(super) fn onto(&self) -> Option<String> {
        match self.also.filter(|_| self.any())? {
            Also::Pull(onto) => onto.map(|branch| format!("refs/heads/{branch}")),
            _ => None,
        }
    }
}

/// One workflow is looked at for this.
struct Case<'a> {
    acts: &'a Acts<'a>,
    /// What the number of the call is, when GitHub said it.
    kind: Option<&'a str>,
    /// Of the commit that is pushed.
    message: Option<&'a str>,
}

/// Why the call may start something in this repository.
pub(super) fn start(there: &Value, acts: &Acts) -> Option<String> {
    if acts.pushes == Some("gh-pages") {
        return Some("GitHub Pages may publish what is on gh-pages".into());
    }
    let item = &there["item"];
    let kind = item["__typename"].as_str();
    let head = &there["head"];
    let mut commits = vec![head];
    let mut pushed = head;
    match acts.also {
        Some(Also::Commit(_)) => {
            pushed = &there["pushed"];
            commits.push(pushed);
        }
        Some(Also::Start(_) | Also::StartOf(_)) => {
            pushed = &there["pushed"];
            // One that has others can start them now, or with a pull request.
            let is_there = pushed["oid"].is_string() && head["oid"].is_string();
            if !is_there || pushed["github"]["oid"] != head["github"]["oid"] {
                return Some("its .github is not the one of the default branch".into());
            }
        }
        Some(Also::Pull(onto)) if kind != Some("Issue") => {
            let newest = &item["commits"]["nodes"][0]["commit"];
            if !newest["oid"].is_string() || newest["oid"] != item["headRefOid"] {
                return Some("GitHub does not say which commit is its newest".into());
            }
            commits.extend([newest, &item["baseRef"]["target"]]);
            commits.extend(onto.map(|_| &there["onto"]["target"]));
        }
        Some(Also::Run) => commits.push(&there["commit"]),
        Some(Also::Pull(_)) | None => {}
    }
    let case = Case {
        acts,
        kind,
        message: acts.message.or_else(|| pushed["message"].as_str()),
    };
    commits.into_iter().find_map(|commit| at(commit, &case))
}

/// Whether the workflow of a run, by its path, is one of those that were read.
pub(super) fn is_read(there: &Value, path: &str) -> bool {
    let is_it = |file: &Value| {
        let name = file["name"].as_str();
        name.is_some_and(|name| path == format!(".github/workflows/{name}"))
    };
    [&there["head"], &there["commit"]].iter().any(|commit| {
        let files = commit["workflows"]["object"]["entries"].as_array();
        files.is_some_and(|files| files.iter().any(is_it))
    })
}

/// Each workflow of a commit by the name of its file: none for one that can't be
/// read, and none at all when GitHub does not say which it has.
pub(super) fn read(commit: &Value) -> Option<Vec<(&str, Option<Yaml>)>> {
    let Files::These(files) = files(commit) else {
        return matches!(files(commit), Files::None).then(Vec::new);
    };
    let mut all = Vec::new();
    for file in files {
        let name = file["name"].as_str()?;
        if !is_workflow(name) {
            continue;
        }
        let whole = file["object"]["isTruncated"] == false;
        let text = file["object"]["text"].as_str().filter(|_| whole);
        let read = text.and_then(|text| serde_yaml_ng::from_str::<Yaml>(text).ok());
        all.push((
            name,
            read.filter(|read| !has_merge(read) && says_when(read)),
        ));
    }
    Some(all)
}

/// GitHub takes files with one of these endings alone. It says nothing about capitals.
fn is_workflow(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".yml") || name.ends_with(".yaml")
}

/// What an event says under a key. GitHub does not say whether capitals count there.
pub(super) fn part<'a>(event: &'a Yaml, key: &str) -> Option<&'a Yaml> {
    let is_it = |name: &Yaml| name.as_str().is_some_and(|n| n.eq_ignore_ascii_case(key));
    let mut all = event.as_mapping()?.iter();
    all.find(|(name, _)| is_it(name)).map(|(_, more)| more)
}

/// Whether nothing is listed there. What GitHub makes of an empty list it does not say.
pub(super) fn is_empty(list: &Yaml) -> bool {
    match list {
        Yaml::Null => true,
        Yaml::String(one) => one.trim().is_empty(),
        Yaml::Sequence(all) => all.is_empty(),
        _ => false,
    }
}

/// A value as GitHub takes it where a text belongs: a number and a boolean are one too.
pub(super) fn text(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(text) => Some(text.clone()),
        Yaml::Bool(is) => Some(is.to_string()),
        Yaml::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

enum Files<'a> {
    None,
    These(&'a [Value]),
    Unknown,
}

fn files(commit: &Value) -> Files<'_> {
    let has = |folder: &Value, name: &str| {
        let entries = folder["entries"].as_array()?;
        let names: Option<Vec<&str>> = entries.iter().map(|e| e["name"].as_str()).collect();
        Some(names?.contains(&name))
    };
    for (folder, name) in [
        (&commit["tree"], ".github"),
        (&commit["github"]["object"], "workflows"),
    ] {
        match has(folder, name) {
            Some(true) => {}
            Some(false) => return Files::None,
            None => return Files::Unknown,
        }
    }
    match commit["workflows"]["object"]["entries"].as_array() {
        Some(files) => Files::These(files),
        None => Files::Unknown,
    }
}

fn at(commit: &Value, case: &Case) -> Option<String> {
    let unknown = || Some("GitHub does not say which workflows it has".to_string());
    let files = match files(commit) {
        Files::None => return None,
        Files::These(files) => files,
        Files::Unknown => return unknown(),
    };
    for file in files {
        let Some(name) = file["name"].as_str() else {
            return unknown();
        };
        if !is_workflow(name) {
            continue;
        }
        let text = file["object"]["text"].as_str();
        let whole = file["object"]["isTruncated"] == false;
        let why = match text.filter(|_| whole) {
            Some(text) => looks(text, case),
            None => Some("can't be read"),
        };
        if let Some(why) = why {
            return Some(format!("its workflow {name:?} {why}"));
        }
    }
    None
}

/// What one workflow has to do with the call, or why nobody can tell.
fn looks(text: &str, case: &Case) -> Option<&'static str> {
    let acts = case.acts;
    let Ok(workflow) = serde_yaml_ng::from_str::<Yaml>(text) else {
        return Some("can't be read");
    };
    if has_merge(&workflow) {
        return Some("can't be read");
    }
    if !says_when(&workflow) {
        return Some("does not say what starts it");
    }
    for (event, types) in acts.events {
        let is_of_others = match case.kind {
            Some("Issue") => event.starts_with("pull_request"),
            Some("PullRequest") => *event == "issues",
            _ => false,
        };
        if !is_of_others && starts_with(&workflow, event, types) {
            return Some("starts with what this does");
        }
    }
    if let Some(branch) = acts.pushes {
        // The end of a run on that branch is as good as a push to it.
        for event in ["push", "workflow_run"] {
            if let Some(event) = on(&workflow, event)
                && let Some(why) = branches::picks(event, branch)
            {
                return Some(why);
            }
        }
        let is_new = !matches!(acts.also, Some(Also::Commit(_)));
        // One that another calls decides by the branch of that one.
        let by_push = ["push", "create", "workflow_run", "workflow_call"];
        if by_push.iter().any(|event| on(&workflow, event).is_some())
            && let Some(why) = conditions::picks(&workflow, branch, case.message, is_new)
        {
            return Some(why);
        }
    }
    if !acts.labels {
        return None;
    }
    // Without its types `issues` is every one of them. The others have to name
    // a label, which is found below.
    let every_type =
        on(&workflow, "issues").is_some_and(|issues| part(issues, "types").is_none_or(is_empty));
    if every_type {
        return Some("starts with a label");
    }
    search(&workflow)
}

fn says_when(workflow: &Yaml) -> bool {
    match workflow.get("on") {
        Some(Yaml::String(_) | Yaml::Mapping(_)) => true,
        Some(Yaml::Sequence(events)) => events.iter().all(Yaml::is_string),
        _ => false,
    }
}

/// GitHub does not say what it makes of a `<<`, and it can hide any key.
fn has_merge(value: &Yaml) -> bool {
    match value {
        Yaml::Sequence(all) => all.iter().any(has_merge),
        Yaml::Mapping(all) => all
            .iter()
            .any(|(key, value)| key == "<<" || has_merge(value)),
        Yaml::Tagged(tagged) => has_merge(&tagged.value),
        _ => false,
    }
}

static NO_MORE: Yaml = Yaml::Null;

/// What the workflow says of an event that starts it.
pub(super) fn on<'a>(workflow: &'a Yaml, event: &str) -> Option<&'a Yaml> {
    let is_it = |name: &Yaml| name.as_str().is_some_and(|n| n.eq_ignore_ascii_case(event));
    match workflow.get("on")? {
        Yaml::Sequence(all) => all.iter().any(is_it).then_some(&NO_MORE),
        Yaml::Mapping(all) => all
            .iter()
            .find(|(name, _)| is_it(name))
            .map(|(_, more)| more),
        one => is_it(one).then_some(&NO_MORE),
    }
}

fn starts_with(workflow: &Yaml, event: &str, types: &[&str]) -> bool {
    let Some(more) = on(workflow, event) else {
        return false;
    };
    // Those that can't be read count.
    let counts = |one: &Yaml| {
        one.as_str()
            .is_none_or(|one| types.iter().any(|t| t.eq_ignore_ascii_case(one)))
    };
    types.is_empty()
        || match part(more, "types") {
            // Opened, reopened and pushed to: nothing that a call here does.
            None | Some(Yaml::Null) => false,
            Some(list) if is_empty(list) => true,
            Some(Yaml::Sequence(all)) => all.iter().any(counts),
            Some(one) => counts(one),
        }
}

fn search(value: &Yaml) -> Option<&'static str> {
    match value {
        Yaml::String(text) => {
            let mut text = text.to_ascii_lowercase();
            text.retain(|c| !c.is_whitespace());
            if text.contains("label") {
                Some("looks at labels")
            } else if text.contains("tojson(github") || text.contains("event_path") {
                Some("reads all of the event")
            } else {
                None
            }
        }
        Yaml::Sequence(all) => all.iter().find_map(search),
        Yaml::Mapping(all) => all.iter().find_map(|(key, value)| {
            if key == "uses" && value.as_str().is_some_and(is_unread) {
                return Some("runs a file that is not read here");
            }
            search(key).or_else(|| search(value))
        }),
        Yaml::Tagged(tagged) => search(&tagged.value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const QUIET: &str = "on: [push, pull_request]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v5\n      - run: make test # no label\n";

    const LABELS: Acts = Acts {
        labels: true,
        events: &[],
        pushes: None,
        message: None,
        also: None,
    };

    fn looks(text: &str, acts: &Acts, kind: Option<&str>) -> Option<&'static str> {
        let message = acts.message;
        super::looks(
            text,
            &Case {
                acts,
                kind,
                message,
            },
        )
    }

    #[test]
    fn a_workflow_says_what_it_has_to_do_with_labels() {
        for quiet in [
            QUIET,
            "on: push",
            "'on': { issues: { types: [opened, closed] } }",
            "on: { pull_request: }",
            "on: push\njobs: { a: { uses: ./.github/workflows/b.yml } }",
            "on: push\njobs: { a: { uses: $/.github/workflows/b.yml } }",
            "on: push\njobs: { a: { steps: [{ uses: actions/checkout@v5 }] } }",
        ] {
            assert_eq!(looks(quiet, &LABELS, None), None, "{quiet}");
        }
        for (text, why) in [
            ("on: issues", "starts with a label"),
            ("on: [push, issues]", "starts with a label"),
            ("on: { issues: }", "starts with a label"),
            ("on: { issues: { types: } }", "starts with a label"),
            ("on: { issues: { types: [] } }", "starts with a label"),
            ("on: { issues: { Types: '' } }", "starts with a label"),
            (
                "on: { pull_request: { types: [labeled] } }",
                "looks at labels",
            ),
            (
                "on: { issues: { types: [\"unla\\x62eled\"] } }",
                "looks at labels",
            ),
            ("on: label", "looks at labels"),
            (
                "on: push\njobs: { a: { if: \"contains(github.event.pull_request.LABELS.*.name, 'x')\" } }",
                "looks at labels",
            ),
            (
                "on: push\nenv: { E: \"${{ toJSON( github.event ) }}\" }",
                "reads all of the event",
            ),
            (
                "on: push\njobs: { a: { steps: [{ run: 'jq . $GITHUB_EVENT_PATH' }] } }",
                "reads all of the event",
            ),
            (
                "on: push\njobs: { a: { uses: acme/ci/.github/workflows/a.yml@v1 } }",
                "runs a file that is not read here",
            ),
            (
                "on: push\njobs: { a: { steps: [{ uses: ./.github/actions/a }] } }",
                "runs a file that is not read here",
            ),
            (
                "on: push\njobs: { a: { steps: [{ uses: $/.github/actions/a }] } }",
                "runs a file that is not read here",
            ),
            (
                "on: push\njobs: { a: { steps: [{ uses: ./../a }] } }",
                "runs a file that is not read here",
            ),
            ("jobs: {}", "does not say what starts it"),
            ("", "does not say what starts it"),
            ("../other.yml", "does not say what starts it"),
            ("on: [push", "can't be read"),
        ] {
            assert_eq!(looks(text, &LABELS, None), Some(why), "{text}");
        }
    }

    /// GitHub does not say whether capitals count.
    #[test]
    fn a_file_counts_by_its_ending() {
        for (name, is) in [
            ("a.yml", true),
            ("a.YAML", true),
            ("a.yml.md", false),
            ("yml", false),
        ] {
            assert_eq!(is_workflow(name), is, "{name}");
        }
    }

    #[test]
    fn an_empty_list_of_types_may_be_all_of_them() {
        let edited: &[Event] = &[("pull_request", &["edited"])];
        let acts = Acts {
            events: edited,
            ..Acts::default()
        };
        for (types, wants) in [("[]", true), ("''", true), ("[opened]", false), ("", false)] {
            let text = format!("on: {{ pull_request: {{ types: {types} }} }}");
            assert_eq!(looks(&text, &acts, None).is_some(), wants, "{types}");
        }
    }

    #[test]
    fn a_folder_that_is_not_there_is_told_from_one_that_is_not_said() {
        let of = |names: &[&str]| {
            let entries: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
            json!({ "entries": entries })
        };
        let file = |name: &str, text: Value, cut: bool| json!({ "entries": [{ "name": name, "object": { "text": text, "isTruncated": cut } }] });
        let repo = |workflows: Value| {
            json!({ "head": {
                "tree": of(&["src", ".github"]),
                "github": { "object": of(&["workflows"]) },
                "workflows": { "object": workflows }
            } })
        };
        for quiet in [
            json!({ "head": { "tree": of(&["src"]) } }),
            json!({ "head": { "tree": of(&[".github"]), "github": { "object": of(&["CODEOWNERS"]) } } }),
            repo(file("ci.yml", json!(QUIET), false)),
            repo(file("labels.md", json!("on: issues"), false)),
        ] {
            assert_eq!(start(&quiet, &LABELS), None, "{quiet}");
        }
        for unknown in [
            json!({}),
            json!({ "head": { "tree": { "entries": [{ "name": null }] } } }),
            json!({ "head": { "tree": of(&[".github"]), "github": null } }),
            repo(Value::Null),
            repo(json!({ "entries": [{ "object": null }] })),
            repo(file("ci.yaml", Value::Null, false)),
            repo(file("ci.yml", json!(QUIET), true)),
            repo(json!({ "entries": [{ "name": "ci.yml", "object": null }] })),
            repo(file("ci.yml", json!("on: issues"), false)),
        ] {
            assert!(start(&unknown, &LABELS).is_some(), "{unknown}");
        }
    }

    #[test]
    fn a_workflow_that_listens_is_found() {
        let said = |text: &str, events, kind| {
            let acts = Acts {
                events,
                ..Acts::default()
            };
            looks(text, &acts, kind).is_some()
        };
        const COMMENT: &[Event] = &[("issue_comment", &[])];
        for text in [
            "on: issue_comment",
            "on: [push, Issue_Comment]",
            "on: { issue_comment: }",
            "on: { issue_comment: { types: [created] } }",
            "on: [push, { issue_comment: }]",
            "on: 7",
            "on: [",
        ] {
            assert!(said(text, COMMENT, None), "{text}");
        }
        for text in [
            QUIET,
            "on: issues",
            "on: { push: { branches: [issue_comment] } }",
        ] {
            assert!(!said(text, COMMENT, None), "{text}");
        }
        const EDITED: &[Event] = &[("issues", &[]), ("pull_request", &["edited"])];
        for (text, issue, pull) in [
            ("on: issues", true, false),
            ("on: { issues: { types: [closed] } }", true, false),
            ("on: pull_request", false, false),
            ("on: { pull_request: { types: } }", false, false),
            ("on: { pull_request: { types: [opened] } }", false, false),
            (
                "on: { pull_request: { types: [opened, Edited] } }",
                false,
                true,
            ),
            ("on: { pull_request: { types: edited } }", false, true),
            ("on: { pull_request: { types: [7] } }", false, true),
            ("on: { pull_request: { types: { edited: } } }", false, true),
            (
                "on: { pull_request_target: { types: [edited] } }",
                false,
                false,
            ),
        ] {
            assert_eq!(said(text, EDITED, Some("Issue")), issue, "{text}");
            assert_eq!(said(text, EDITED, Some("PullRequest")), pull, "{text}");
            assert_eq!(said(text, EDITED, None), issue || pull, "{text}");
        }
    }

    #[test]
    fn a_push_is_found_by_its_filter_and_its_conditions() {
        let said = |text: &str| {
            let acts = Acts {
                pushes: Some("release/1"),
                message: Some("Fix it"),
                ..Acts::default()
            };
            looks(text, &acts, None).is_some()
        };
        let decides = "jobs: { a: { if: \"github.ref == 'refs/heads/release/1'\" } }";
        for loud in [
            "on: { push: { branches: ['release/**'] } }",
            "on: { workflow_run: { workflows: [CI], branches: ['release/**'] } }",
            &format!("on: push\n{decides}"),
            &format!("on: create\n{decides}"),
            &format!("on: {{ workflow_run: {{ workflows: [CI] }} }}\n{decides}"),
            &format!("on: workflow_call\n{decides}"),
            "on: push\njobs: { a: { if: \"contains(github.event.head_commit.message, 'fix')\" } }",
        ] {
            assert!(said(loud), "{loud}");
        }
        for quiet in [
            QUIET,
            "on: { push: { tags: ['v*'] } }",
            "on: { push: { branches-ignore: [main] } }",
            "on: { push: { paths: [src] } }",
            "on: { pull_request: { branches: ['release/**'] } }",
            "on: { workflow_run: { workflows: [CI] } }",
            &format!("on: pull_request\n{decides}"),
        ] {
            assert!(!said(quiet), "{quiet}");
        }
    }

    #[test]
    fn a_merged_key_cannot_be_read() {
        for text in [
            "on: push\n<<: { on: issues }",
            "on: push\njobs:\n  a:\n    steps:\n      - <<: { if: x }",
        ] {
            assert_eq!(looks(text, &Acts::default(), None), Some("can't be read"));
        }
    }

    fn commit(on: &str) -> Value {
        json!({
            "oid": "c",
            "message": "Fix it, deploy",
            "tree": { "entries": [{ "name": ".github" }] },
            "github": { "oid": on, "object": { "entries": [{ "name": "workflows" }] } },
            "workflows": { "object": { "entries": [
                { "name": "a.yml", "object": { "text": on, "isTruncated": false } }
            ] } }
        })
    }

    /// GitHub runs a push from the commit that is pushed, and what happens to a
    /// pull request from its commit and the branch it goes into.
    #[test]
    fn the_workflows_of_the_other_commits_count_too() {
        let quiet = "on: push";
        let places = json!({
            "head": commit(quiet), "pushed": commit(quiet), "commit": commit(quiet),
            "onto": { "target": commit(quiet) },
            "item": {
                "__typename": "PullRequest", "headRefOid": "c",
                "commits": { "nodes": [{ "commit": commit(quiet) }] },
                "baseRef": { "target": commit(quiet) }
            }
        });
        let (newest, base) = ("/item/commits/nodes/0/commit", "/item/baseRef/target");
        for (also, read) in [
            (None, &["/head"][..]),
            (Some(Also::Commit("c")), &["/head", "/pushed"]),
            (Some(Also::Run), &["/head", "/commit"]),
            (Some(Also::Pull(None)), &["/head", newest, base]),
            (
                Some(Also::Pull(Some("next"))),
                &["/head", newest, base, "/onto/target"],
            ),
        ] {
            let acts = Acts {
                events: &[("create", &[]), ("pull_request", &["labeled"])],
                also,
                ..Acts::default()
            };
            assert_eq!(start(&places, &acts), None, "{also:?}");
            for place in ["/head", "/pushed", "/commit", newest, base, "/onto/target"] {
                let listens = "on: { create: , pull_request: { types: [labeled] } }";
                for now in [commit(listens), Value::Null, json!({ "oid": "c" })] {
                    let mut there = places.clone();
                    *there.pointer_mut(place).unwrap() = now;
                    let is_asked = start(&there, &acts).is_some();
                    assert_eq!(is_asked, read.contains(&place), "{also:?} {place}");
                }
            }
        }
        // An issue has no commit.
        let acts = Acts {
            also: Some(Also::Pull(None)),
            events: &[("issues", &[])],
            ..Acts::default()
        };
        let issue = json!({ "head": commit(quiet), "item": { "__typename": "Issue" } });
        assert_eq!(start(&issue, &acts), None);
        // Somebody pushed between the two answers.
        let mut there = places.clone();
        there["item"]["headRefOid"] = json!("d");
        assert!(start(&there, &acts).is_some());
        there["item"]["headRefOid"] = Value::Null;
        assert!(start(&there, &acts).is_some());
    }

    /// Or a pull request into it, and a label, would start what an old commit
    /// has.
    #[test]
    fn a_branch_starts_where_the_workflows_are_the_same() {
        let old = "on: { pull_request: { types: [labeled] } }";
        for also in [Also::Start("c"), Also::StartOf("b")] {
            let acts = Acts {
                pushes: Some("fix"),
                also: Some(also),
                ..Acts::default()
            };
            let asks = |head: Value, from: Value| {
                start(&json!({ "head": head, "pushed": from }), &acts).is_some()
            };
            let bare = json!({ "oid": "c", "tree": { "entries": [] }, "github": null });
            assert!(!asks(commit("on: push"), commit("on: push")));
            assert!(!asks(bare.clone(), bare.clone()));
            assert!(asks(commit("on: push"), commit(old)));
            assert!(asks(commit("on: push"), bare.clone()));
            assert!(asks(bare.clone(), commit("on: push")));
            assert!(asks(commit("on: push"), Value::Null));
            assert!(asks(bare.clone(), Value::Null));
        }
        // It has the message of the commit it starts at.
        let by_message = "on: push\njobs: { a: { if: \"contains(github.event.head_commit.message, 'deploy')\" } }";
        let acts = Acts {
            pushes: Some("fix"),
            ..Acts::default()
        };
        assert!(start(&json!({ "head": commit(by_message) }), &acts).is_some());
    }

    #[test]
    fn a_run_is_of_a_workflow_that_was_read() {
        let one =
            |name: &str| json!({ "workflows": { "object": { "entries": [{ "name": name }] } } });
        let there = json!({ "head": one("a.yml"), "commit": one("b.yml") });
        for (path, wants) in [
            (".github/workflows/a.yml", true),
            (".github/workflows/b.yml", true),
            (".github/workflows/c.yml", false),
            ("a.yml", false),
            ("dynamic/pages/pages-build-deployment", false),
            ("", false),
        ] {
            assert_eq!(is_read(&there, path), wants, "{path}");
        }
        assert!(!is_read(&Value::Null, ".github/workflows/a.yml"));
    }

    #[test]
    fn a_commit_makes_no_branch() {
        let text = "on: push\njobs: { a: { if: github.event.created } }";
        for (also, wants) in [
            (Some(Also::Commit("c")), false),
            (Some(Also::Start("c")), true),
            (Some(Also::StartOf("b")), true),
            (None, true),
        ] {
            let acts = Acts {
                pushes: Some("fix"),
                message: Some("Fix it"),
                also,
                ..Acts::default()
            };
            assert_eq!(looks(text, &acts, None).is_some(), wants, "{also:?}");
        }
    }
}
