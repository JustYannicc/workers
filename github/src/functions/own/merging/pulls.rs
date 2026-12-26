//! What a merge starts beside its push: it closes its pull request, and when the
//! branch it goes into is itself what another open pull request comes from, that
//! one gets a new commit. GitHub runs workflows for both, also in the original of
//! a fork. Mostly an `if:` in them decides, which nobody reads here: so each may
//! deploy, and none surely does.

use std::time::Duration;

use serde_json::{Map, Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::branches::takes;
use super::super::workflows::{self, OF_COMMIT, on};
use super::around::{Around, has_type};
use super::deploys::{Is, Looks, after, deploys, environment, is_foreign, name_of, names};
use crate::config::Config;
use crate::reads::gh::graphql;
use crate::repo::Repo;

/// What is asked of the branch it goes into.
pub(super) const OF_FROM: &str =
    "{ totalCount nodes { baseRefName repository { id nameWithOwner } } }";

/// So many other places are looked at. With more of them it is "may deploy".
const MOST: usize = 3;
/// What only takes away again says so in its name.
const CLEANS: [&str; 6] = ["clean", "tear", "delete", "remove", "destroy", "stop"];

type Flows<'a> = Vec<(&'a str, Yaml)>;

/// Where another pull request goes that comes from the branch of the merge.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Other {
    repository: String,
    base: String,
    /// It is the repository of the merge.
    is_here: bool,
}

/// None when GitHub does not say all of them, or there are too many.
fn others(around: &Around) -> Option<Vec<Other>> {
    let from = around.fed();
    let nodes = from["nodes"].as_array()?;
    let mut all: Vec<Other> = Vec::new();
    for one in nodes {
        let there = &one["repository"];
        let other = Other {
            repository: there["nameWithOwner"].as_str()?.to_string(),
            base: one["baseRefName"].as_str()?.to_string(),
            is_here: there["id"].is_string() && there["id"] == around.data["r0"]["id"],
        };
        if !all.contains(&other) {
            all.push(other);
        }
    }
    (from["totalCount"] == nodes.len() && all.len() <= MOST).then_some(all)
}

fn question(others: &[Other]) -> (String, Value) {
    let (mut takes, mut asks, mut vars) = (Vec::new(), String::new(), Map::new());
    for (n, other) in others.iter().enumerate() {
        let (owner, name) = other.repository.split_once('/').unwrap_or_default();
        let base = format!("refs/heads/{}", other.base);
        for (what, value) in [("o", owner), ("n", name), ("b", base.as_str())] {
            takes.push(format!("${what}{n}: String!"));
            vars.insert(format!("{what}{n}"), json!(value));
        }
        asks.push_str(&format!(
            "
  p{n}: repository(owner: $o{n}, name: $n{n}) {{
    default: object(expression: \"HEAD\") {OF_COMMIT}
    into: ref(qualifiedName: $b{n}) {{ target {OF_COMMIT} }}
  }}"
        ));
    }
    let query = format!("query({}) {{{asks}\n}}", takes.join(", "));
    (query, Value::Object(vars))
}

pub(super) fn documents() -> Vec<(&'static str, String)> {
    let other = Other {
        repository: "acme/shop".into(),
        base: "main".into(),
        is_here: true,
    };
    vec![("merging, where others go", question(&[other]).0)]
}

/// The workflows of a commit that can be read, and whether these are all.
fn flows(commit: &Value) -> (Flows<'_>, bool) {
    let Some(read) = workflows::read(commit) else {
        return (Vec::new(), false);
    };
    let many = read.len();
    let read: Flows = read
        .into_iter()
        .filter_map(|(file, flow)| Some((file, flow?)))
        .collect();
    let is_all = read.len() == many;
    (read, is_all)
}

/// What happens to a pull request.
struct Event<'a> {
    kind: &'static str,
    /// The branch it goes into, which a filter goes by.
    into: &'a str,
    /// The branch it comes from: a workflow that follows one goes by that.
    from: Option<&'a str>,
    /// What it changes: none when nobody looked.
    files: Option<&'a Around>,
    looks: Looks,
    /// Where it happens, by the name GitHub has for it now.
    repository: Option<&'a str>,
}

/// The names of those that may start with it and deploy. `sets`: workflows, with
/// the events for which GitHub reads them there.
fn started(event: &Event, sets: &[(&Flows, &[&str])], is_on: impl Fn(&str) -> bool) -> Vec<String> {
    let may_start = |flow: &Yaml, name: &str| {
        let Some(more) = on(flow, name) else {
            return false;
        };
        let by_files = match event.files {
            Some(around) => around.touches(more),
            None => None,
        };
        let all = [
            has_type(more, &[event.kind]),
            takes(more, event.into),
            by_files,
        ];
        !all.contains(&Some(false))
    };
    let is_on = |file: &str, flow: &Yaml| is_on(file) && !is_foreign(flow, event.repository);
    // Each by its set and its place in it.
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (set, (flows, events)) in sets.iter().enumerate() {
        for (n, (file, flow)) in flows.iter().enumerate() {
            if is_on(file, flow) && events.iter().any(|name| may_start(flow, name)) {
                found.push((set, n));
            }
        }
    }
    let name = |(set, n): (usize, usize)| {
        let (file, flow) = &sets[set].0[n];
        name_of(file, flow)
    };
    // Each round finds those that follow one of the last.
    loop {
        let mut more = Vec::new();
        for (set, (flows, _)) in sets.iter().enumerate() {
            for (n, (file, flow)) in flows.iter().enumerate() {
                let Some(after) = on(flow, "workflow_run").filter(|_| is_on(file, flow)) else {
                    continue;
                };
                let is_there = event
                    .from
                    .is_none_or(|from| takes(after, from) != Some(false));
                let follows = found.iter().any(|one| names(after, name(*one)));
                if is_there && follows && !found.contains(&(set, n)) {
                    more.push((set, n));
                }
            }
        }
        if more.is_empty() {
            break;
        }
        found.extend(more);
    }
    let mut all: Vec<String> = Vec::new();
    for (set, n) in found {
        let name = name((set, n));
        // One that only takes away, by its name, unless it has an environment.
        let is_real = || environment(sets[set].0, n, Looks::Real, &mut Vec::new()) == Is::Yes;
        if event.kind == "closed" && cleans(name) && !is_real() {
            continue;
        }
        if deploys(sets[set].0, n, event.looks) != Is::No && all.iter().all(|known| known != name) {
            all.push(name.to_string());
        }
    }
    all
}

/// Whether a word of its name says that it only takes away.
pub(super) fn cleans(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric());
    words.any(|word| CLEANS.iter().any(|clean| word.starts_with(clean)))
}

/// With the closing of the pull request itself, and whether that is all.
fn closed(around: &Around, base: &str) -> (Vec<String>, bool) {
    let (now, is_all) = after(around);
    let (default, is_whole) = flows(&around.data["r0"]["default"]);
    let event = Event {
        kind: "closed",
        into: base,
        from: around.head(),
        files: Some(around),
        looks: Looks::Real,
        repository: around.repository(),
    };
    let sets = [
        (&now, &["pull_request", "pull_request_target"][..]),
        (&default, &["pull_request_target"]),
    ];
    let all = started(&event, &sets, |file| around.is_on(file));
    (all, is_all && is_whole)
}

/// With the new commit of each other one. `told`: what GitHub says of the places
/// where these go.
fn pushed(around: &Around, base: &str, others: &[Other], told: &Value) -> (Vec<String>, bool) {
    let (now, mut is_all) = after(around);
    let mut all = Vec::new();
    for (n, other) in others.iter().enumerate() {
        let there = &told[format!("p{n}")];
        let (into, is_whole) = flows(&there["into"]["target"]);
        let (default, is_known) = flows(&there["default"]);
        is_all &= is_whole && is_known;
        let event = Event {
            kind: "synchronize",
            into: &other.base,
            from: Some(base),
            // It changes more than this merge brings.
            files: None,
            looks: Looks::Previews,
            repository: Some(&other.repository),
        };
        // From a merge of the two for the first event, as at the pull request here.
        let sets = [
            (&now, &["pull_request"][..]),
            (&into, &["pull_request", "pull_request_target"]),
            (&default, &["pull_request_target"]),
        ];
        // Which are switched off elsewhere nobody asked.
        all.extend(started(&event, &sets, |file| {
            !other.is_here || around.is_on(file)
        }));
    }
    (all, is_all)
}

/// The names of all of them, and whether nothing was left untold.
pub(super) async fn look(
    cfg: &Config,
    to: &Repo,
    around: &Around,
    base: &str,
    within: Duration,
) -> (Vec<String>, bool) {
    let (mut all, mut is_all) = closed(around, base);
    match others(around) {
        None => is_all = false,
        Some(others) if others.is_empty() => {}
        Some(others) => {
            let (question, vars) = question(&others);
            let told = graphql(cfg, to.parts().0, &question, vars);
            let told = tokio::time::timeout(within, told).await;
            let told = told.ok().and_then(Result::ok);
            let told = told.map(|found| found.data).unwrap_or_default();
            let (more, are_all) = pushed(around, base, &others, &told);
            all.extend(more);
            is_all &= are_all;
        }
    }
    (all, is_all)
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::{around, commit};
    use super::*;

    const JOB: &str = "jobs: { a: { runs-on: x } }";
    const LIVE: &str = "jobs: { a: { environment: live } }";

    #[test]
    fn what_the_closing_starts_may_deploy() {
        let one = |flow: &str, places: [bool; 3], files: &[&str]| {
            let own = [("a.yml", flow)];
            let at = |n: usize| if places[n] { &own[..] } else { &[] };
            closed(&around([at(0), at(1), at(2)], files), "main")
        };
        let into = [false, true, false];
        for (flow, wants) in [
            (
                format!("name: Release\non: {{ pull_request: {{ types: [closed] }} }}\n{JOB}"),
                true,
            ),
            (
                format!("name: CI\non: {{ pull_request: {{ types: closed }} }}\n{LIVE}"),
                true,
            ),
            (
                format!("name: CI\non: {{ pull_request: {{ types: [closed] }} }}\n{JOB}"),
                false,
            ),
            (format!("name: Release\non: pull_request\n{JOB}"), false),
            (
                format!("name: Release\non: {{ pull_request: {{ types: [opened] }} }}\n{JOB}"),
                false,
            ),
            (
                format!(
                    "name: Release\non: {{ pull_request: {{ types: [closed], branches: [next] }} }}\n{JOB}"
                ),
                false,
            ),
            (
                format!(
                    "name: Release\non: {{ pull_request: {{ types: [closed], paths: ['server/**'] }} }}\n{JOB}"
                ),
                false,
            ),
            (
                format!(
                    "name: Release\non: {{ pull_request: {{ types: [closed], paths: ['docs/**'] }} }}\n{JOB}"
                ),
                true,
            ),
            // A preview goes when its pull request does.
            (
                "name: CI\non: { pull_request: { types: [closed] } }\njobs: { a: { environment: pr-preview } }"
                    .to_string(),
                false,
            ),
        ] {
            let (found, is_all) = one(&flow, into, &["docs/a.md"]);
            assert_eq!((found.len(), is_all), (usize::from(wants), true), "{flow}");
        }
        // A copy of somebody's project asks for the name of theirs.
        for (name, wants) in [("mira/shop", 0), ("acme/shop", 1)] {
            let flow = format!(
                "name: Release\non: {{ pull_request: {{ types: [closed] }} }}\njobs: {{ a: {{ if: \"github.repository == '{name}'\" }} }}"
            );
            assert_eq!(one(&flow, into, &["a"]).0.len(), wants, "{name}");
        }
        for name in [
            "Clean up the release",
            "Release-teardown",
            "Stop deploy",
            "Delete release",
            "Removes a deploy",
            "DESTROY release",
        ] {
            let on = format!("name: {name}\non: {{ pull_request: {{ types: [closed] }} }}");
            let preview = "jobs: { a: { environment: pr-preview } }";
            // An environment says more than its name does.
            for (jobs, wants) in [(JOB, 0), (preview, 0), (LIVE, 1)] {
                let flow = format!("{on}\n{jobs}");
                assert_eq!(one(&flow, into, &["a"]).0.len(), wants, "{name} {jobs}");
            }
        }
        assert!(!cleans("Release nonstop") && !cleans("Deploy it"));
        // Where GitHub reads each event.
        let target =
            format!("name: Release\non: {{ pull_request_target: {{ types: [closed] }} }}\n{JOB}");
        let pull = target.replace("_target", "");
        for (flow, places, wants) in [
            (&target, [false, false, true], 1),
            (&target, [false, true, true], 1),
            (&pull, [false, false, true], 0),
            // It is not one of those after the merge, unless the merge brings it.
            (&pull, [true, false, false], 0),
        ] {
            assert_eq!(
                one(flow, places, &["a"]).0.len(),
                wants,
                "{places:?} {flow}"
            );
        }
        assert_eq!(
            one(&pull, [true, false, false], &[".github/workflows/a.yml"]).0,
            ["Release"]
        );
        // Switched off, and not read.
        let off = [("a.yml", pull.as_str())];
        let mut some = around([&[], &off, &[]], &["a"]);
        some.on = Some([("a.yml".to_string(), false)].into());
        assert_eq!(closed(&some, "main"), (Vec::new(), true));
        some.data["r0"]["default"] = Value::Null;
        assert!(!closed(&some, "main").1);
    }

    #[test]
    fn one_that_follows_goes_by_the_branch_it_comes_from() {
        let first =
            "name: Tidy\non: { pull_request: { types: [closed] } }\njobs: { a: { runs-on: x } }";
        let after = |more: &str| {
            format!("name: Publish\non: {{ workflow_run: {{ workflows: [Tidy]{more} }} }}\n{JOB}")
        };
        for (more, wants) in [
            ("", 1),
            (", branches: [backoff]", 1),
            (", branches: [main]", 0),
        ] {
            let second = after(more);
            let all = [("a.yml", first), ("b.yml", second.as_str())];
            assert_eq!(
                closed(&around([&[], &all, &[]], &["a"]), "main").0.len(),
                wants,
                "{more}"
            );
        }
    }

    fn from(all: Value, total: usize) -> Around {
        let mut some = around([&[], &[], &[]], &["a"]);
        some.data["r0"]["id"] = json!("R");
        some.data["r0"]["item"]["baseRef"]["from"] = json!({ "totalCount": total, "nodes": all });
        some
    }

    fn other(repository: &str, id: &str, base: &str) -> Value {
        json!({ "baseRefName": base, "repository": { "id": id, "nameWithOwner": repository } })
    }

    #[test]
    fn the_others_from_that_branch_are_told_whole() {
        let one = other("acme/shop", "R", "main");
        let two = other("mira/shop", "R2", "main");
        let found = others(&from(json!([one, one, two]), 3)).unwrap();
        let told: Vec<_> = found
            .iter()
            .map(|it| (it.repository.as_str(), it.is_here))
            .collect();
        assert_eq!(told, [("acme/shop", true), ("mira/shop", false)]);
        assert_eq!(others(&from(json!([]), 0)), Some(Vec::new()));
        assert_eq!(others(&from(json!([one]), 11)), None);
        assert_eq!(others(&from(Value::Null, 0)), None);
        assert_eq!(others(&Around::default()), None);
        let many: Vec<Value> = (0..4)
            .map(|n| other("acme/shop", "R", &format!("b{n}")))
            .collect();
        assert_eq!(others(&from(json!(many), 4)), None);
        for part in ["baseRefName", "repository"] {
            let mut part_of = one.clone();
            part_of[part] = Value::Null;
            assert_eq!(others(&from(json!([part_of]), 1)), None, "{part}");
        }
        let (query, vars) = question(&found);
        assert!(query.contains("p1: repository(owner: $o1") && !query.contains("mira"));
        assert_eq!(
            (&vars["o1"], &vars["b1"]),
            (&json!("mira"), &json!("refs/heads/main"))
        );
    }

    #[test]
    fn a_new_commit_of_another_one_may_deploy() {
        let of = |flow: &str, place: usize, is_here: bool| {
            let own = [("a.yml", flow)];
            let at = |n: usize| if place == n { &own[..] } else { &[] };
            let mut some = around([&[], at(0), &[]], &["docs/a.md"]);
            let there = Other {
                repository: "acme/shop".into(),
                base: "main".into(),
                is_here,
            };
            let told = json!({ "p0": { "into": { "target": commit("i", at(1)) }, "default": commit("d", at(2)) } });
            let (all, is_all) = pushed(&some, "develop", std::slice::from_ref(&there), &told);
            assert!(is_all);
            some.on = Some([("a.yml".to_string(), false)].into());
            let off = pushed(&some, "develop", &[there], &told).0;
            assert_eq!(off.len(), if is_here { 0 } else { all.len() }, "{flow}");
            all.len()
        };
        let pull = |more: &str, name: &str, job: &str| {
            format!("name: {name}\non: {{ pull_request: {{ {more} }} }}\n{job}")
        };
        for (flow, wants) in [
            (pull("", "Deploy", JOB), 1),
            (pull("", "CI", LIVE), 1),
            (pull("", "CI", JOB), 0),
            // Here a look counts.
            (pull("", "Web preview", JOB), 1),
            (
                pull("", "CI", "jobs: { a: { environment: pr-preview } }"),
                1,
            ),
            (pull("types: [synchronize]", "Deploy", JOB), 1),
            (pull("types: [opened, closed]", "Deploy", JOB), 0),
            (pull("branches: [main]", "Deploy", JOB), 1),
            (pull("branches: [develop]", "Deploy", JOB), 0),
            // It changes more files than those of the merge.
            (pull("paths: ['server/**']", "Deploy", JOB), 1),
        ] {
            for (place, is_here) in [(0, true), (1, true), (1, false)] {
                assert_eq!(of(&flow, place, is_here), wants, "{place} {flow}");
            }
            assert_eq!(of(&flow, 2, true), 0, "{flow}");
        }
        let target = pull("", "Deploy", JOB).replace("pull_request", "pull_request_target");
        assert_eq!(
            [
                of(&target, 0, true),
                of(&target, 1, true),
                of(&target, 2, false)
            ],
            [0, 1, 1]
        );
        // Nobody said what is there.
        let there = Other {
            repository: "acme/shop".into(),
            base: "main".into(),
            is_here: true,
        };
        let some = around([&[], &[], &[]], &["a"]);
        assert_eq!(
            pushed(&some, "develop", &[there], &Value::Null),
            (Vec::new(), false)
        );
    }
}
