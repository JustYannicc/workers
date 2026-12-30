//! What a merge starts beside its push: it closes its pull request, and when the
//! branch it goes into is itself what another open pull request comes from, that
//! one gets a new commit. GitHub runs workflows for both, also in the original of
//! a fork. Mostly an `if:` in them decides, which nobody reads here: so each may
//! deploy, and none surely does.

use std::time::Duration;

use serde_json::{Map, Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::branches::takes;
use super::super::follows::{At, Flows, following, name_of};
use super::super::workflows::{self, OF_COMMIT, on};
use super::around::{Around, has_kind, has_type, may_be_same};
use super::deploys::{
    Is, Looks, Pair, Workflow, both, deploys, environment, is_foreign, with_pairs,
};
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
pub(super) fn flows(commit: &Value) -> (Flows<'_>, bool) {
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
    /// The branches where what `pull_request` starts may run: a workflow that follows one
    /// goes by that. Empty when nobody knows.
    runs_on: Vec<&'a str>,
    /// What it changes: none when nobody looked.
    files: Option<&'a Around>,
    looks: Looks,
    /// Where it happens, by the name GitHub has for it now.
    repository: Option<&'a str>,
    /// The workflows of GitHub's own there: none when nobody asked.
    apart: Option<&'a [String]>,
    /// The files that are in the first set in two versions.
    pairs: &'a [Pair],
}

/// GitHub reads these from the commit that they are about. A merge queue makes a group
/// of its own, and an app such as Vercel says of a new commit where it is deployed.
const OF_COMMITS: [&str; 3] = ["merge_group", "deployment", "deployment_status"];
/// And these from the default branch: the branch can be deleted with the merge, and an
/// app says of a new commit what it thinks of it.
const OF_DEFAULT: [&str; 5] = ["delete", "check_run", "check_suite", "status", "page_build"];
/// What happens to an issue that the merge closes. GitHub also changes the status of one
/// then, and has a type for that.
const OF_ISSUE: [&str; 2] = ["closed", "status_changed"];

/// Those that may start with it and deploy. `sets`: workflows, with the events for which
/// GitHub reads them there, and whether it does so for those that follow another one. And
/// whether nothing was left untold.
fn started(
    event: &Event,
    sets: &[(&Flows, &[&str], bool)],
    is_on: impl Fn(&str) -> bool,
) -> (Vec<Workflow>, bool) {
    let may_start = |flow: &Yaml, name: &str| {
        let Some(more) = on(flow, name) else {
            return false;
        };
        match name {
            "pull_request" | "pull_request_target" => {}
            "issues" => return has_kind(more, &OF_ISSUE) != Some(false),
            "merge_group" => return takes(more, event.into) != Some(false),
            _ => return true,
        }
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
    let mut found: Vec<(At, bool)> = Vec::new();
    for (set, (flows, events, _)) in sets.iter().enumerate() {
        for (n, (file, flow)) in flows.iter().enumerate() {
            let mut by = events
                .iter()
                .filter(|name| may_start(flow, name))
                .peekable();
            if is_on(file, flow) && by.peek().is_some() {
                // The other events run on the default branch, or nobody can tell.
                found.push(((set, n), by.all(|name| *name == "pull_request")));
            }
        }
    }
    let read: Vec<_> = sets.iter().map(|(flows, _, is)| (*flows, *is)).collect();
    let found = following(&read, found, &event.runs_on, event.apart, is_on);
    let is_deploy = |(set, n): &At| deploys(sets[*set].0, *n, event.looks) != Is::No;
    let is_all = !found.lost.iter().any(is_deploy);
    let mut all: Vec<Workflow> = Vec::new();
    for (set, n) in with_pairs(found.all, event.pairs) {
        let (file, flow) = &sets[set].0[n];
        let name = name_of(file, flow);
        // One that only takes away, by its name, unless it has an environment.
        let is_real = || environment(sets[set].0, n, Looks::Real, &mut Vec::new()) == Is::Yes;
        if event.kind == "closed" && cleans(&name) && !is_real() {
            continue;
        }
        // It can be in more than one of the sets.
        let one = Workflow {
            repository: event.repository.map(str::to_string),
            file: file.to_string(),
            name,
        };
        if deploys(sets[set].0, n, event.looks) != Is::No && !all.contains(&one) {
            all.push(one);
        }
    }
    (all, is_all)
}

/// Whether a word of its name says that it only takes away.
pub(super) fn cleans(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric());
    words.any(|word| CLEANS.iter().any(|clean| word.starts_with(clean)))
}

/// With the closing of the pull request itself, and whether that is all.
fn closed(around: &Around, base: &str) -> (Vec<Workflow>, bool) {
    let (now, pairs, is_all) = both(around);
    let (default, is_whole) = flows(around.at_default());
    let event = Event {
        kind: "closed",
        into: base,
        // What a merged one starts runs on the branch that it went into, by GitHub's
        // documents. The event that a follower gets can name the other one.
        runs_on: around.head().map_or_else(Vec::new, |head| vec![head, base]),
        files: Some(around),
        looks: Looks::Real,
        repository: around.repository(),
        apart: around.apart.as_deref(),
        pairs: &pairs,
    };
    let is_default = around.may_be_default();
    let mut of_default = [&["pull_request_target"][..], &OF_DEFAULT].concat();
    let mut of_now = [&["pull_request", "pull_request_target"][..], &OF_COMMITS].concat();
    if is_default {
        of_now.extend(OF_DEFAULT);
    }
    if around.may_close() {
        // From the default branch, which then has what the merge brings.
        of_default.push("issues");
        of_now.push("issues");
    }
    let sets = [
        (&now, &of_now[..], is_default),
        (&default, &of_default[..], true),
    ];
    let (all, is_found) = started(&event, &sets, |file| around.is_on(file));
    (all, is_all && is_whole && is_found)
}

/// With the new commit of each other one. `told`: what GitHub says of the places
/// where these go.
fn pushed(around: &Around, base: &str, others: &[Other], told: &Value) -> (Vec<Workflow>, bool) {
    let (now, pairs, mut is_all) = both(around);
    let mut all = Vec::new();
    for (n, other) in others.iter().enumerate() {
        let there = &told[format!("p{n}")];
        let (into, is_whole) = flows(&there["into"]["target"]);
        let (default, is_known) = flows(&there["default"]);
        is_all &= is_whole && is_known;
        let event = Event {
            kind: "synchronize",
            into: &other.base,
            runs_on: vec![base],
            // It changes more than this merge brings.
            files: None,
            looks: Looks::Previews,
            repository: Some(&other.repository),
            apart: around.apart.as_deref().filter(|_| other.is_here),
            pairs: &pairs,
        };
        let is_now = other.is_here && around.may_be_default();
        let is_into = may_be_same(&there["into"]["target"], &there["default"]);
        // From a merge of the two for the first event, as at the pull request here.
        let sets = [
            (&now, &["pull_request"][..], is_now),
            (&into, &["pull_request", "pull_request_target"], is_into),
            (&default, &["pull_request_target"], true),
        ];
        // Which are switched off elsewhere nobody asked.
        let is_on = |file: &str| !other.is_here || around.is_on(file);
        let (more, is_found) = started(&event, &sets, is_on);
        all.extend(more);
        is_all &= is_found;
    }
    (all, is_all)
}

/// All of them, and whether nothing was left untold.
pub(super) async fn look(
    cfg: &Config,
    to: &Repo,
    around: &Around,
    base: &str,
    within: Duration,
) -> (Vec<Workflow>, bool) {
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
    use super::super::around::tests::{around, commit, into_default};
    use super::*;

    const JOB: &str = "jobs: { a: { runs-on: x } }";
    const LIVE: &str = "jobs: { a: { environment: live } }";

    fn workflow(file: &str, name: &str) -> Workflow {
        Workflow {
            repository: Some("acme/shop".into()),
            file: file.into(),
            name: name.into(),
        }
    }

    /// GitHub's documents: `issues` "will only trigger a workflow run if the workflow file
    /// exists on the default branch", with the "last commit on default branch". `closed` is
    /// one of its types, and "by default, all activity types trigger workflows". Without
    /// `types` they "also run for `status_changed`", for example when an issue is closed. "When
    /// you merge a linked pull request into the default branch of a repository, its linked
    /// issue is automatically closed", and into another branch nothing is.
    #[test]
    fn what_the_closing_of_an_issue_starts_may_deploy() {
        let flow = |types: &str| format!("name: Release\non: {{ issues: {types} }}\n{JOB}");
        let with = |around: &mut Around, linked: Value, message: &str| {
            let item = &mut around.data["r0"]["item"];
            item["closingIssuesReferences"]["totalCount"] = linked;
            item["brings"]["nodes"][0]["commit"]["message"] = json!(message);
        };
        for (types, wants) in [
            ("", 1),
            ("{ types: [closed] }", 1),
            ("{ types: [status_changed] }", 1),
            ("{ types: [opened, closed] }", 1),
            ("{ types: [opened] }", 0),
        ] {
            let flow = flow(types);
            let mut some = into_default(&[], &[("a.yml", &flow)], &["a"]);
            with(&mut some, json!(1), "Work");
            let (found, is_all) = closed(&some, "main");
            assert_eq!((found.len(), is_all), (wants, true), "{types}");
        }
        let flow = flow("{ types: [closed] }");
        let own = [("a.yml", flow.as_str())];
        for (linked, message, wants) in [
            (json!(0), "Work", 0),
            // These link nothing, and close it all the same.
            (json!(0), "Fixes #12", 1),
            // The word can stand at the end of what comes before it.
            (json!(0), "#12", 0),
            // GitHub does not say.
            (Value::Null, "Work", 1),
        ] {
            let mut some = into_default(&[], &own, &["a"]);
            with(&mut some, linked.clone(), message);
            assert_eq!(closed(&some, "main").0.len(), wants, "{linked} {message}");
        }
        // The title of a squash, more commits than were told, and no title.
        for (at, value) in [
            ("/title", json!("Retry, closes #3")),
            ("/brings/nodes/0/commit/message", json!("Work\n\nFixes: #3")),
            ("/brings/totalCount", json!(101)),
            ("/title", Value::Null),
        ] {
            let mut some = into_default(&[], &own, &["a"]);
            *some.data["r0"]["item"].pointer_mut(at).unwrap() = value;
            assert_eq!(closed(&some, "main").0.len(), 1, "{at}");
        }
        // A word at the end of the title stands before what the message begins with.
        let mut some = into_default(&[], &own, &["a"]);
        with(&mut some, json!(0), "#12");
        some.data["r0"]["item"]["title"] = json!("Retry fixes");
        assert_eq!(closed(&some, "main").0.len(), 1);
        // It is read at the default branch, and a merge into another one closes none.
        let mut some = around([&[], &own, &own], &["a"]);
        with(&mut some, json!(1), "Fixes #12");
        assert_eq!(closed(&some, "next"), (Vec::new(), true));
        // One that the merge brings is there by then.
        let mut some = into_default(&own, &[], &[".github/workflows/a.yml"]);
        with(&mut some, json!(1), "Work");
        assert_eq!(closed(&some, "main").0.len(), 1);
    }

    /// It starts by the version of the branch, and deploys by the one that the merge brings.
    #[test]
    fn a_workflow_that_both_sides_changed_may_start_with_the_closing() {
        let closes = format!("name: CI\non: {{ pull_request: {{ types: [closed] }} }}\n{JOB}");
        let live = format!("name: CI\non: workflow_dispatch\n{LIVE}");
        let path = &[".github/workflows/a.yml"][..];
        for (brings, theirs) in [(&live, &closes), (&closes, &live)] {
            let some = around([&[("a.yml", brings)], &[("a.yml", theirs)], &[]], path);
            assert_eq!(closed(&some, "main"), (vec![workflow("a.yml", "CI")], true));
        }
    }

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
            [workflow("a.yml", "Release")]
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
            // As GitHub's documents have it for one that is merged.
            (", branches: [main]", 1),
            (", branches: [next]", 0),
        ] {
            let second = after(more);
            let all = [("a.yml", first), ("b.yml", second.as_str())];
            assert_eq!(
                closed(&into_default(&[], &all, &["a"]), "main").0.len(),
                wants,
                "{more}"
            );
        }
    }

    #[test]
    fn one_that_follows_one_without_a_name_may_deploy() {
        let first = format!("on: {{ pull_request: {{ types: [closed] }} }}\n{JOB}");
        let (plain, named) = (first.clone(), format!("name: Tidy\n{first}"));
        for (first, of, wants) in [
            (&plain, ".github/workflows/a.yml", 1),
            (&plain, "a.yml", 1),
            (&plain, ".github/workflows/b.yml", 0),
            // It has a name, and does not go by its path.
            (&named, ".github/workflows/a.yml", 0),
        ] {
            let after =
                format!("name: Publish\non: {{ workflow_run: {{ workflows: [{of}] }} }}\n{JOB}");
            let all = [("a.yml", first.as_str()), ("b.yml", after.as_str())];
            let found = closed(&into_default(&[], &all, &["a"]), "main").0;
            assert_eq!(found.len(), wants, "{of}: {found:?}");
        }
    }

    #[test]
    fn two_files_with_the_same_name_are_both_said() {
        let on = |event: &str| format!("name: Release\non: {{ {event} }}\n{JOB}");
        let first = on("pull_request_target: { types: [closed] }");
        let after = on("workflow_run: { workflows: [Release] }");
        let all = [("a.yml", first.as_str()), ("b.yml", after.as_str())];
        // Each is in both places, and said once.
        let found = closed(&into_default(&[], &all, &["a"]), "main").0;
        let wants = ["a.yml", "b.yml"].map(|file| workflow(file, "Release"));
        assert_eq!(found, wants);
    }

    /// A run of `pull_request_target` is one of the default branch, and so is one that
    /// follows: nobody knows its name here.
    #[test]
    fn one_that_runs_on_the_default_branch_is_followed_there() {
        let after = format!(
            "name: Publish\non: {{ workflow_run: {{ workflows: [Tidy], branches: [trunk] }} }}\n{JOB}"
        );
        for (more, wants) in [
            ("pull_request: { types: [closed] }", 0),
            ("pull_request_target: { types: [closed] }", 1),
            // It starts with the closing, and follows another one too.
            (
                "pull_request: { types: [closed] }, workflow_run: { workflows: [First] }",
                1,
            ),
        ] {
            let tidy = format!("name: Tidy\non: {{ {more} }}\n{JOB}");
            let first =
                format!("name: First\non: {{ pull_request: {{ types: [closed] }} }}\n{JOB}");
            let all = [
                ("a.yml", tidy.as_str()),
                ("b.yml", after.as_str()),
                ("c.yml", first.as_str()),
            ];
            let found = closed(&into_default(&[], &all, &["a"]), "main").0;
            assert_eq!(found.len(), wants, "{more}: {found:?}");
            // Also when the merge itself brings them.
            let paths = all.map(|(file, _)| format!(".github/workflows/{file}"));
            let paths = paths.each_ref().map(String::as_str);
            let found = closed(&into_default(&all, &[], &paths), "main").0;
            assert_eq!(found.len(), wants, "{more}: {found:?}");
        }
    }

    /// A queue tries it first, the branch can go, and an app says something of it.
    #[test]
    fn what_else_comes_of_a_merge_may_deploy() {
        for (on, wants) in [
            ("merge_group", [1, 0]),
            ("{ merge_group: { branches: [main] } }", [1, 0]),
            ("{ merge_group: { branches: [next] } }", [0, 0]),
            ("deployment", [1, 0]),
            ("deployment_status", [1, 0]),
            // GitHub reads these from the default branch alone.
            ("delete", [0, 1]),
            ("{ check_run: { types: [completed] } }", [0, 1]),
            ("check_suite", [0, 1]),
            ("status", [0, 1]),
            ("page_build", [0, 1]),
            // Nothing of this comes with a merge itself.
            ("workflow_dispatch", [0, 0]),
            ("{ schedule: [{ cron: '0 5 * * *' }] }", [0, 0]),
            ("release", [0, 0]),
        ] {
            for (name, job, counts) in [
                ("Release", JOB, true),
                ("Look", LIVE, true),
                ("Look", JOB, false),
                ("Clean up the release", JOB, false),
            ] {
                let flow = format!("name: {name}\non: {on}\n{job}");
                let own = [("a.yml", flow.as_str())];
                let at = |place: usize, n: usize| if place == n { &own[..] } else { &[] };
                let of =
                    |place| closed(&around([&[], at(place, 0), at(place, 1)], &["a"]), "main").0;
                let got = [0, 1].map(|place| of(place).len());
                let wants = wants.map(|many| if counts { many } else { 0 });
                assert_eq!(got, wants, "{name} {flow}");
                let both = closed(&into_default(&[], &own, &["a"]), "main").0;
                assert_eq!(both.len(), wants[0].max(wants[1]), "{flow}");
                // One that the merge brings there is read already.
                let path = &[".github/workflows/a.yml"][..];
                let brought = closed(&into_default(&own, &[], path), "main").0;
                assert_eq!(brought.len(), both.len(), "{flow}");
            }
        }
    }

    /// As after a push: GitHub reads those from the default branch alone.
    #[test]
    fn one_that_follows_is_read_from_the_default_branch() {
        let first = format!("name: Tidy\non: {{ pull_request: {{ types: [closed] }} }}\n{JOB}");
        let first = ("a.yml", first.as_str());
        let after =
            format!("name: Publish\non: {{ workflow_run: {{ workflows: [Tidy] }} }}\n{JOB}");
        let after = ("b.yml", after.as_str());
        let of = |into: &[(&str, &str)], default: &[(&str, &str)]| {
            closed(&around([&[], into, default], &["a"]), "main").0
        };
        assert_eq!(of(&[first], &[after]), [workflow("b.yml", "Publish")]);
        assert_eq!(of(&[first, after], &[first]), []);
    }

    /// The same for the new commit of another pull request, by the default branch there.
    #[test]
    fn one_that_follows_elsewhere_is_read_there() {
        let first = format!("name: Look\non: pull_request\n{JOB}");
        let first = ("a.yml", first.as_str());
        let after =
            format!("name: Publish\non: {{ workflow_run: {{ workflows: [Look] }} }}\n{JOB}");
        let after = ("b.yml", after.as_str());
        // Where it follows: at the merge, at the branch the other one goes into, and at
        // the default branch of that.
        let of = |places: [bool; 3], is_here: bool, is_default: bool| {
            let at = |n: usize| {
                if places[n] {
                    vec![first, after]
                } else {
                    vec![first]
                }
            };
            let some = match is_default {
                true => into_default(&[], &at(0), &["a"]),
                false => around([&[], &at(0), &[]], &["a"]),
            };
            let there = Other {
                repository: "acme/shop".into(),
                base: "next".into(),
                is_here,
            };
            let told = json!({ "p0": { "into": { "target": commit("i", &at(1)) }, "default": commit("d", &at(2)) } });
            pushed(&some, "develop", &[there], &told).0.len()
        };
        for (is_here, is_default, wants) in [
            (true, true, [1, 0, 1]),
            (true, false, [0, 0, 1]),
            (false, true, [0, 0, 1]),
        ] {
            let each = [0, 1, 2].map(|n| of([n == 0, n == 1, n == 2], is_here, is_default));
            assert_eq!(each, wants, "{is_here} {is_default}");
        }
    }

    /// A fork has the files of its original, and each runs its own.
    #[test]
    fn the_same_file_elsewhere_is_another_workflow() {
        let flow = format!("name: Release\non: pull_request\n{JOB}");
        let some = into_default(&[], &[("a.yml", &flow)], &["a"]);
        let there = ["mira/shop", "acme/shop"].map(|repository| Other {
            repository: repository.into(),
            base: "main".into(),
            is_here: repository == "acme/shop",
        });
        let found = pushed(&some, "main", &there, &Value::Null).0;
        let places: Vec<_> = found.iter().map(|one| one.repository.as_deref()).collect();
        assert_eq!(places, [Some("mira/shop"), Some("acme/shop")]);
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
