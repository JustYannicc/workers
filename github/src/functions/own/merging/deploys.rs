//! What a merge deploys, as far as GitHub shows it: for the person who reads its
//! line and for whoever called it. It decides nothing and holds nothing up.
//!
//! - Workflows that the push of the merge starts by its files, and those that
//!   follow them, when they have an environment or a name that says so. One whose
//!   last runs on the branch were all skipped may still run. One that wants another
//!   repository by its `if:` never does: see [`never_runs`]. GitHub reads those that
//!   follow from the default branch alone, wherever the merge goes.
//! - Those that start with what the merge does to pull requests: see [`pulls`].
//! - Environments that were deployed with the last commits of the branch by
//!   somebody else than a workflow, as Vercel does.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::Deploys;
use super::super::branches::takes;
use super::super::follows::{At, Flows, following, name_of};
use super::super::local::path_in;
use super::super::skipped::never_runs;
use super::super::workflows::{self, on, text};
use super::around::Around;
use super::pulls;
use crate::config::Config;
use crate::reads::gh::rest;
use crate::repo::Repo;

/// What is asked of the branch it goes into.
pub(super) const OF_PAST: &str = "{ ... on Commit { history(first: 10) { nodes { deployments(first: 10) { totalCount nodes { environment } } } } } }";

const SAYS_SO: [&str; 3] = ["deploy", "release", "publish"];
/// So many of its last runs have to be skipped, or all there are.
const LAST: usize = 5;
/// The last runs of so many are looked at.
const MOST: usize = 6;
const WITHIN: Duration = Duration::from_secs(3);

/// One that starts with the merge.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    file: String,
    name: String,
    /// The push itself starts it. Another one follows a workflow, when that went as
    /// it has to.
    is_sure: bool,
}

/// A workflow by all that tells it from another one: two files can have the same name,
/// and a fork has the files of its original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Workflow {
    pub repository: Option<String>,
    pub file: String,
    pub name: String,
}

/// `listed`: what the configuration says of the repository, first of all. None
/// when it can't be read.
pub(super) async fn look(
    cfg: &Config,
    to: &Repo,
    around: Option<&Around>,
    listed: Option<Vec<String>>,
    within: Duration,
) -> Deploys {
    let mut all = Deploys {
        is_unknown: listed.is_none(),
        sure: listed.unwrap_or_default(),
        maybe: Vec::new(),
    };
    let Some((around, base)) = around.and_then(|around| Some((around, around.base()?))) else {
        all.is_unknown = true;
        return all;
    };
    let (found, is_all) = found(around, base);
    all.is_unknown |= !is_all;
    let known = found.iter().map(|one| Workflow {
        repository: around.repository().map(str::to_string),
        file: one.file.clone(),
        name: one.name.clone(),
    });
    let (known, mut places) = (known.collect(), all.sure.clone());
    let within = within.min(WITHIN);
    let events = pulls::look(cfg, to, around, base, within);
    let (ran, (named, are_all)) = tokio::join!(ran(cfg, to, base, found, within), events);
    for (one, ran) in ran {
        match ran {
            Some(true) if one.is_sure => all.sure.push(one.name),
            // Skipped until now, it can run with this one: a release often asks for a
            // word in the message.
            _ => all.maybe.push(one.name),
        }
    }
    match environments(around) {
        Some((deployed, are_all)) => {
            places.extend(deployed.iter().cloned());
            all.sure.extend(deployed);
            all.is_unknown |= !are_all;
        }
        None => all.is_unknown = true,
    }
    all.is_unknown |= !are_all;
    all.maybe.extend(beside(named, known, &places));
    all
}

/// The names of those that are not `known` yet. One that has the name of a place is said
/// with that.
fn beside(named: Vec<Workflow>, mut known: Vec<Workflow>, places: &[String]) -> Vec<String> {
    let mut more = Vec::new();
    for one in named {
        if !known.contains(&one) && !places.contains(&one.name) {
            more.push(one.name.clone());
            known.push(one);
        }
    }
    more
}

/// The workflows as they are after the merge, by the names of their files, and
/// whether each could be read: a file that it changes counts as it brings it.
pub(super) fn after(around: &Around) -> (Flows<'_>, bool) {
    let mut is_all = !around.is_cut;
    let mut flows = Vec::new();
    for (commit, is_brought) in [(around.into(), false), (around.newest(), true)] {
        let Some(read) = workflows::read(commit) else {
            is_all = false;
            continue;
        };
        for (file, flow) in read {
            if is_changed(around, file) != is_brought {
                continue;
            }
            match flow {
                Some(flow) => flows.push((file, flow)),
                None => is_all = false,
            }
        }
    }
    (flows, is_all)
}

fn is_changed(around: &Around, file: &str) -> bool {
    let path = format!(".github/workflows/{file}");
    around.names().any(|name| *name == path)
}

/// Where the two versions of a file are that both sides have.
pub(super) type Pair = [usize; 2];

/// The same with the version of the branch it goes into, for each file that the merge
/// changes and does not take away. The branch may have changed it too since the two split
/// off, and then the merged file has something of both. So it may do what either does.
pub(super) fn both(around: &Around) -> (Flows<'_>, Vec<Pair>, bool) {
    let (mut flows, mut is_all) = after(around);
    let mut pairs = Vec::new();
    for (file, theirs) in workflows::read(around.into()).into_iter().flatten() {
        if !is_changed(around, file) {
            continue;
        }
        let own = flows.iter().position(|(name, _)| *name == file);
        match (own, theirs) {
            (Some(own), Some(theirs)) if theirs != flows[own].1 => {
                pairs.push([own, flows.len()]);
                flows.push((file, theirs));
            }
            (Some(_), None) => is_all = false,
            _ => {}
        }
    }
    (flows, pairs, is_all)
}

/// With the other version of each of these: what starts the one may start the file that
/// comes of both, and what deploys may stand in the other. `pairs`: those of the first set.
pub(super) fn with_pairs(mut found: Vec<At>, pairs: &[Pair]) -> Vec<At> {
    for [own, theirs] in pairs {
        let has = |n: &usize| found.contains(&(0, *n));
        match (has(own), has(theirs)) {
            (true, false) => found.push((0, *theirs)),
            (false, true) => found.push((0, *own)),
            _ => {}
        }
    }
    found
}

/// Those that start with the merge and deploy something, the sure ones first, and
/// whether nothing was left untold.
fn found(around: &Around, base: &str) -> (Vec<Found>, bool) {
    let (now, pairs, is_all) = both(around);
    let (default, is_whole) = pulls::flows(around.at_default());
    let sets = [(&now, around.may_be_default()), (&default, true)];
    let is_on = |file: &str, flow: &Yaml| around.runs(file, flow);
    let (mut started, mut sure) = (Vec::new(), Vec::new());
    for (n, (file, flow)) in now.iter().enumerate() {
        let Some(push) = on(flow, "push").filter(|_| is_on(file, flow)) else {
            continue;
        };
        let starts = [takes(push, base), around.touches(push)];
        if starts.contains(&Some(false)) {
            continue;
        }
        // Nobody can tell: it may, and that is said with its name.
        started.push(((0, n), true));
        let is_theirs = pairs.iter().any(|[_, theirs]| *theirs == n);
        sure.push(!starts.contains(&None) && !is_theirs);
    }
    let found = following(&sets, started, &[base], around.apart.as_deref(), is_on);
    let is_deploy = |(set, n): &At| deploys(sets[*set].0, *n, Looks::Real) != Is::No;
    let is_all = is_all && !found.lost.iter().any(is_deploy);
    let mut all: Vec<Found> = Vec::new();
    for (at, (set, n)) in with_pairs(found.all, &pairs).into_iter().enumerate() {
        let flows = sets[set].0;
        let is = deploys(flows, n, Looks::Real);
        let (file, name) = (flows[n].0, name_of(flows[n].0, &flows[n].1));
        // It can be in both.
        let is_new = all.iter().all(|one| one.file != file || one.name != name);
        if is != Is::No && is_new {
            all.push(Found {
                file: file.to_string(),
                name,
                is_sure: is == Is::Yes && sure.get(at) == Some(&true),
            });
        }
    }
    all.sort_by_key(|one| !one.is_sure);
    (all, is_all && is_whole)
}

/// What counts as a deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Looks {
    Real,
    /// Also one that is there for a look.
    Previews,
}

impl Looks {
    /// Whether an environment counts. One that only the run knows may be a preview.
    fn counts(self, environment: &str) -> Is {
        let (outside, inside) = apart(environment);
        match (is_preview(&outside), is_preview(&inside)) {
            _ if self == Self::Previews => Is::Yes,
            (true, _) => Is::No,
            (_, true) => Is::Maybe,
            _ => Is::Yes,
        }
    }
}

/// A text without its expressions, and what stands in these.
fn apart(text: &str) -> (String, String) {
    let (mut outside, mut inside, mut rest) = (String::new(), String::new(), text);
    while let Some((before, after)) = rest.split_once("${{") {
        let (expression, after) = after.split_once("}}").unwrap_or((after, ""));
        outside.push_str(before);
        inside.push_str(expression);
        rest = after;
    }
    (outside + rest, inside)
}

/// Whether a workflow deploys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Is {
    No,
    /// A job of it runs a workflow of another repository, which nobody reads here, or its
    /// environment may be a preview.
    Maybe,
    Yes,
}

/// Whether a workflow says neither by its name nor by its jobs that it is there for
/// something else than a check, nor by an `if:` that it is for another repository.
pub(super) fn is_check(around: &Around, file: &str) -> bool {
    let (flows, _) = after(around);
    let Some(n) = flows.iter().position(|(name, _)| *name == file) else {
        return true;
    };
    let flow = &flows[n].1;
    !is_foreign(flow, around.repository())
        && !pulls::cleans(&name_of(file, flow))
        && !is_named(&flows[n], Looks::Previews)
        && environment(&flows, n, Looks::Previews, &mut Vec::new()) != Is::Yes
}

/// Whether it wants another repository than the one it is in. Without the name of
/// that nobody can tell.
pub(in super::super) fn is_foreign(flow: &Yaml, repository: Option<&str>) -> bool {
    repository.is_some_and(|repository| never_runs(flow, repository))
}

/// Whether it says by its own name, or by that of its file, that it deploys.
fn is_named((file, flow): &(&str, Yaml), looks: Looks) -> bool {
    let says = format!("{} {file}", name_of(file, flow)).to_lowercase();
    SAYS_SO.iter().any(|word| says.contains(word))
        || (looks == Looks::Previews && is_preview(&says))
}

/// By its name or by an environment, also of the workflows that it calls, all the way
/// down.
pub(super) fn deploys(flows: &[(&str, Yaml)], n: usize, looks: Looks) -> Is {
    let (mut open, mut seen) = (vec![n], BTreeSet::from([n]));
    while let Some(one) = open.pop() {
        if is_named(&flows[one], looks) {
            return Is::Yes;
        }
        let calls = calls(flows, one).0.into_iter();
        open.extend(calls.filter(|called| seen.insert(*called)));
    }
    environment(flows, n, looks, &mut Vec::new())
}

/// The workflows of the same folder that its jobs call, each once, and whether one runs a
/// workflow of another repository. A file can be there in two versions, and a call may be
/// about either.
fn calls(flows: &[(&str, Yaml)], n: usize) -> (BTreeSet<usize>, bool) {
    let (mut found, mut is_elsewhere) = (BTreeSet::new(), false);
    let jobs = flows[n].1.get("jobs").and_then(Yaml::as_mapping);
    for (_, job) in jobs.into_iter().flatten() {
        let Some(called) = job.get("uses").and_then(Yaml::as_str) else {
            continue;
        };
        let path = path_in(called).flatten();
        let file = path.as_deref();
        match file.and_then(|path| path.strip_prefix(".github/workflows/")) {
            None => is_elsewhere = true,
            Some(called) => {
                let all = flows.iter().enumerate();
                found.extend(all.filter_map(|(n, (file, _))| (*file == called).then_some(n)));
            }
        }
    }
    (found, is_elsewhere)
}

/// Whether one of its jobs has an environment, also one in a file of the same folder
/// that it calls. `seen`: each counts once, so that those which call each other come
/// to an end.
pub(in super::super) fn environment(
    flows: &[(&str, Yaml)],
    n: usize,
    looks: Looks,
    seen: &mut Vec<usize>,
) -> Is {
    if seen.contains(&n) {
        return Is::No;
    }
    seen.push(n);
    let jobs = flows[n].1.get("jobs").unwrap_or(&Yaml::Null);
    let own = texts(jobs).iter().map(|name| looks.counts(name)).max();
    let mut found = own.unwrap_or(Is::No);
    if found == Is::Yes {
        return Is::Yes;
    }
    let (calls, is_elsewhere) = calls(flows, n);
    if is_elsewhere {
        found = Is::Maybe;
    }
    for called in calls {
        found = found.max(environment(flows, called, looks, seen));
    }
    found
}

pub(in super::super) fn is_preview(environment: &str) -> bool {
    environment.to_lowercase().contains("preview")
}

/// What was deployed with the last commits of the branch, each once. One that a
/// workflow names is up to that workflow: GitHub files it under the branch also
/// when a person started it by hand. And whether GitHub gave all of them.
fn environments(around: &Around) -> Option<(Vec<String>, bool)> {
    let ((flows, _), (default, _)) = (after(around), pulls::flows(around.at_default()));
    // One that never runs deployed nothing: also one that only follows, and stands where
    // GitHub reads no such workflow.
    let is_dead = |flow: &Yaml| !around.may_be_default() && only_follows(flow);
    let here = flows.iter().filter(|(_, flow)| !is_dead(flow));
    let there = default.iter();
    let there = there.filter(|(_, flow)| on(flow, "workflow_run").is_some());
    let of_flows: Vec<String> = here
        .chain(there)
        .filter(|(file, flow)| around.runs(file, flow))
        .flat_map(|(_, flow)| texts(flow.get("jobs").unwrap_or(&Yaml::Null)))
        .collect();
    let is_of_flow = |name: &str| {
        // In an expression it is a text of its own.
        let quoted = format!("'{name}'");
        let is_it = |text: &String| text == name || apart(text).1.contains(&quoted);
        of_flows.iter().any(is_it)
    };
    let mut all: Vec<String> = Vec::new();
    let mut are_all = true;
    for commit in around.past()?["nodes"].as_array()? {
        let deployed = commit["deployments"]["nodes"].as_array()?;
        are_all &= commit["deployments"]["totalCount"] == deployed.len();
        for one in deployed {
            let name = one["environment"].as_str()?;
            if !is_preview(name) && !is_of_flow(name) && all.iter().all(|known| known != name) {
                all.push(name.to_string());
            }
        }
    }
    Some((all, are_all))
}

/// Whether nothing else than another workflow starts it.
fn only_follows(flow: &Yaml) -> bool {
    let is_it = |name: &Yaml| {
        let name = name.as_str().unwrap_or_default();
        name.eq_ignore_ascii_case("workflow_run")
    };
    match flow.get("on") {
        Some(Yaml::Sequence(all)) => all.iter().all(is_it),
        Some(Yaml::Mapping(all)) => all.keys().all(is_it),
        Some(one) => is_it(one),
        None => false,
    }
}

/// The text of each `environment` in the jobs of a workflow.
fn texts(jobs: &Yaml) -> Vec<String> {
    let jobs = jobs.as_mapping().into_iter().flatten();
    let of_job = |(_, job): (&Yaml, &Yaml)| {
        let it = job.get("environment")?;
        text(it).or_else(|| text(it.get("name")?))
    };
    jobs.filter_map(of_job).collect()
}

/// Each with whether it ran by itself lately: none when GitHub did not say in time.
async fn ran(
    cfg: &Config,
    to: &Repo,
    base: &str,
    found: Vec<Found>,
    within: Duration,
) -> Vec<(Found, Option<bool>)> {
    let mut looks = tokio::task::JoinSet::new();
    for (n, one) in found.iter().enumerate().take(MOST) {
        let (host, owner, name) = to.parts();
        let path = format!(
            "repos/{owner}/{name}/actions/workflows/{}/runs?branch={}&per_page=20&exclude_pull_requests=true",
            escaped(&one.file),
            escaped(base)
        );
        let (cfg, host) = (cfg.clone(), host.map(str::to_string));
        looks.spawn(async move {
            let told = rest(&cfg, host.as_deref(), &path).await.ok();
            (n, told.as_ref().and_then(is_running))
        });
    }
    let mut told = vec![None; found.len()];
    let all = async {
        while let Some(look) = looks.join_next().await {
            if let Ok((n, is)) = look {
                told[n] = is;
            }
        }
    };
    // What came by then counts.
    tokio::time::timeout(within, all).await.ok();
    found.into_iter().zip(told).collect()
}

/// Whether one of the last runs that nobody started by hand was more than skipped.
/// One that never ran may well do so now.
fn is_running(told: &Value) -> Option<bool> {
    let runs = told["workflow_runs"].as_array()?.iter();
    let by_itself = |run: &&Value| run["event"] == "push" || run["event"] == "workflow_run";
    let mut last = runs.filter(by_itself).take(LAST).peekable();
    Some(last.peek().is_none() || last.any(|run| run["conclusion"] != "skipped"))
}

/// As a part of an address.
pub(in super::super) fn escaped(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
        byte if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
        byte => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::around::tests::{around, into_default};
    use super::*;

    /// The workflows at the default branch, where it goes, and the files it changes.
    fn told(flows: &[(&str, &str)], files: &[&str]) -> Vec<(String, bool)> {
        told_of(&into_default(&[], flows, files))
    }

    fn told_of(around: &Around) -> Vec<(String, bool)> {
        let (found, is_all) = found(around, "main");
        assert!(is_all);
        found
            .into_iter()
            .map(|one| (one.name, one.is_sure))
            .collect()
    }

    #[test]
    fn a_workflow_that_starts_and_deploys_is_found() {
        let job = "jobs: { a: { runs-on: x } }";
        let to = "jobs: { a: { environment: live } }";
        for (flow, wants) in [
            (
                format!("name: Deploy it\non: push\n{job}"),
                Some("Deploy it"),
            ),
            (format!("name: CI\non: push\n{job}"), None),
            (format!("name: CI\non: push\n{to}"), Some("CI")),
            (
                "name: CI\non: push\njobs: { a: { environment: { name: live, url: x } } }".into(),
                Some("CI"),
            ),
            (
                "name: CI\non: push\njobs: { a: { environment: pr-preview } }".into(),
                None,
            ),
            (
                format!("name: Release\non: {{ push: {{ tags: ['v*'] }} }}\n{to}"),
                None,
            ),
            (
                format!("name: Release\non: {{ push: {{ branches: [next] }} }}\n{to}"),
                None,
            ),
            (
                format!("name: Release\non: {{ push: {{ paths: ['server/**'] }} }}\n{to}"),
                None,
            ),
            (
                format!("name: Release\non: {{ push: {{ paths: ['docs/**'] }} }}\n{to}"),
                Some("Release"),
            ),
            (
                format!("name: Release\non: [pull_request, workflow_dispatch]\n{to}"),
                None,
            ),
        ] {
            let got = told(&[("a.yml", &flow)], &["docs/a.md"]);
            let wants: Vec<_> = wants
                .into_iter()
                .map(|name| (name.to_string(), true))
                .collect();
            assert_eq!(got, wants, "{flow}");
        }
        // Without a name it is the file's, which can say it too.
        let flow = format!("on: push\n{job}");
        assert_eq!(
            told(&[("publish.yml", &flow)], &["a"]),
            [("publish.yml".into(), true)]
        );
        let named = format!("name: Engine\non: push\n{job}");
        assert_eq!(
            told(&[("deploy-engine.yml", &named)], &["a"]),
            [("Engine".into(), true)]
        );
    }

    #[test]
    fn one_that_follows_another_may() {
        let ci = ("ci.yml", "name: CI\non: push\njobs: { a: { runs-on: x } }");
        let after = |of: &str, more: &str| {
            format!(
                "name: Publish {of}\non: {{ workflow_run: {{ workflows: [{of}]{more} }} }}\njobs: {{ a: {{ runs-on: x }} }}"
            )
        };
        let (first, other) = (after("CI", ", branches: [main]"), after("Nightly", ""));
        let (second, elsewhere) = (after("Publish CI", ""), after("CI", ", branches: [next]"));
        let got = told(
            &[
                ("a.yml", &second),
                ("b.yml", &first),
                ("c.yml", &other),
                ("d.yml", &elsewhere),
                ci,
            ],
            &["a"],
        );
        assert_eq!(
            got,
            [
                ("Publish CI".to_string(), false),
                ("Publish Publish CI".into(), false)
            ]
        );
        // The sure one is said first.
        let now = ("z.yml", "name: Deploy\non: push\njobs: {}");
        let got = told(&[("b.yml", &first), ci, now], &["a"]);
        assert_eq!(
            got,
            [("Deploy".to_string(), true), ("Publish CI".into(), false)]
        );
    }

    #[test]
    fn one_that_follows_one_without_a_name_may() {
        let job = "jobs: { a: { runs-on: x } }";
        let after = |name: &str, of: &str| {
            format!("name: {name}\non: {{ workflow_run: {{ workflows: [{of}] }} }}\n{job}")
        };
        let plain = format!("on: push\n{job}");
        let named = format!("name: CI\non: push\n{job}");
        let by_path = after("Publish by path", ".github/workflows/plain.yml");
        let by_file = after("Publish by file", "plain.yml");
        // That one has a name, and does not go by its path.
        let other = after("Publish other", ".github/workflows/ci.yml");
        let got = told(
            &[
                ("a.yml", &by_path),
                ("b.yml", &by_file),
                ("c.yml", &other),
                ("ci.yml", &named),
                ("plain.yml", &plain),
            ],
            &["a"],
        );
        let wants = ["Publish by path", "Publish by file"].map(|name| (name.to_string(), false));
        assert_eq!(got, wants);
    }

    #[test]
    fn two_files_can_have_the_same_name() {
        let first = "name: Release\non: push\njobs: {}";
        let after = "name: Release\non: { workflow_run: { workflows: [Release] } }\njobs: {}";
        let got = told(&[("a.yml", first), ("b.yml", after)], &["a"]);
        assert_eq!(got, [("Release".into(), true), ("Release".into(), false)]);
        // Beside what the push starts.
        let at = |repository: &str, file: &str, name: &str| Workflow {
            repository: Some(repository.into()),
            file: file.into(),
            name: name.into(),
        };
        let of = |file: &str, name: &str| at("mira/shop", file, name);
        let more = |named: &[Workflow]| {
            let known = vec![of("a.yml", "Release")];
            beside(named.to_vec(), known, &["live".to_string()])
        };
        assert_eq!(more(&[of("b.yml", "Release")]), ["Release"]);
        // It is that one, or was said already.
        let docs = of("d.yml", "Docs");
        assert_eq!(
            more(&[of("a.yml", "Release"), docs.clone(), docs]),
            ["Docs"]
        );
        // The original of a fork has the same file, and runs it too.
        assert_eq!(more(&[at("acme/shop", "a.yml", "Release")]), ["Release"]);
    }

    const CI: (&str, &str) = ("ci.yml", "name: CI\non: push\njobs: { a: { runs-on: x } }");
    const SHIP: &str =
        "name: Ship\non: { workflow_run: { workflows: [CI] } }\njobs: { a: { environment: live } }";

    fn may(names: &[&str]) -> Vec<(String, bool)> {
        names.iter().map(|name| (name.to_string(), false)).collect()
    }

    /// GitHub reads those that follow from the default branch, wherever the merge goes.
    #[test]
    fn one_that_follows_is_read_from_the_default_branch() {
        let ship = ("ship.yml", SHIP);
        let old = ("ship.yml", "name: Ship\non: workflow_dispatch");
        let of = |into: &[(&str, &str)], default: &[(&str, &str)]| {
            told_of(&around([&[], into, default], &["a"]))
        };
        assert_eq!(of(&[CI], &[ship]), may(&["Ship"]));
        // Another version of it where the merge goes says nothing, and one that is there
        // alone never starts.
        assert_eq!(of(&[CI, old], &[CI, ship]), may(&["Ship"]));
        assert_eq!(of(&[CI, ship], &[CI, old]), []);
        assert_eq!(of(&[CI, ship], &[CI]), []);
        // What runs with the push is read where that goes.
        assert_eq!(of(&[], &[CI, ship]), []);
        // One that it calls is beside it.
        let calls = SHIP.replace("environment: live", "uses: ./.github/workflows/x.yml");
        let calls = ("up.yml", calls.as_str());
        let called = (
            "x.yml",
            "on: workflow_call\njobs: { a: { environment: live } }",
        );
        assert_eq!(of(&[CI], &[calls, called]), may(&["Ship"]));
        assert_eq!(of(&[CI, called], &[calls]), []);
    }

    /// Those run on the default branch, whatever started the first one.
    #[test]
    fn one_that_follows_a_follower_is_found_there_too() {
        let next = |more: &str| {
            format!("name: Deploy it\non: {{ workflow_run: {{ workflows: [Ship]{more} }} }}")
        };
        for (more, wants) in [
            ("", &["Ship", "Deploy it"][..]),
            (", branches: [trunk]", &["Ship", "Deploy it"]),
        ] {
            let next = next(more);
            let default = [("a.yml", next.as_str()), ("ship.yml", SHIP)];
            let got = told_of(&around([&[], &[CI], &default], &["a"]));
            assert_eq!(got, may(wants), "{more}");
        }
        // One that the push starts can be a follower too.
        let both = "name: Ship\non: { push: , workflow_run: { workflows: [CI] } }\njobs: {}";
        let next = next(", branches: [trunk]");
        let all = [CI, ("a.yml", next.as_str()), ("ship.yml", both)];
        let got = told(&all, &["a"]);
        assert_eq!(got, may(&["Deploy it"]));
        // Also one that the merge itself brings.
        let paths = [".github/workflows/a.yml", ".github/workflows/ship.yml"];
        let got = told_of(&into_default(&all, &[CI], &paths));
        assert_eq!(got, may(&["Deploy it"]));
        // The first one goes by where the merge goes.
        let elsewhere = SHIP.replace("[CI]", "[CI], branches: [trunk]");
        let default = [("ship.yml", elsewhere.as_str())];
        let got = told_of(&around([&[], &[CI], &default], &["a"]));
        assert_eq!(got, []);
    }

    #[test]
    fn a_default_branch_that_nobody_can_read_is_said() {
        let ship = ("ship.yml", SHIP);
        // Nobody knows whether it is the same branch: what is there may follow.
        let mut some = around([&[], &[CI, ship], &[]], &["a"]);
        some.data["r0"]["default"] = Value::Null;
        let (all, is_all) = found(&some, "main");
        assert_eq!((all.len(), is_all), (1, false));
        // One of its files.
        let odd = around([&[], &[CI], &[("ship.yml", "on: 7")]], &["a"]);
        assert_eq!(found(&odd, "main"), (Vec::new(), false));
    }

    #[test]
    fn a_merge_into_the_default_branch_goes_by_what_it_brings() {
        let ship = ("ship.yml", SHIP);
        assert_eq!(told(&[CI, ship], &["a"]), may(&["Ship"]));
        // A new one.
        let path = &[".github/workflows/ship.yml"][..];
        let brings = into_default(&[CI, ship], &[CI], path);
        assert_eq!(told_of(&brings), may(&["Ship"]));
        // A branch that was made there just now is at the same commit. So one that the
        // merge changes is said by both of its names.
        let renamed = SHIP.replace("Ship", "Send");
        let brings = into_default(&[CI, ("ship.yml", &renamed)], &[CI, ship], path);
        assert_eq!(told_of(&brings), may(&["Send", "Ship"]));
        // Into another branch it brings nothing that follows.
        let brings = around([&[CI, ship], &[CI], &[CI]], path);
        assert_eq!(told_of(&brings), []);
    }

    /// GitHub takes patterns there.
    #[test]
    fn one_that_names_others_by_a_pattern_follows() {
        let job = "jobs: { a: { runs-on: x } }";
        for (name, of, wants) in [
            ("Build", "'*'", true),
            ("Build", "'Build*'", true),
            ("Build all", "'Build*'", true),
            ("Docs", "'Build*'", false),
            ("Build", "['*', '!Docs']", true),
            ("Docs", "['*', '!Docs']", false),
            ("Build + Test", "'Build \\+ Test'", true),
            ("Build Test", "'Build \\+ Test'", false),
            // Nobody can tell.
            ("Build1", "'Build[12]'", true),
            ("Docs", "[]", true),
        ] {
            let first = format!("name: {name}\non: push\n{job}");
            let after =
                format!("name: Release\non: {{ workflow_run: {{ workflows: {of} }} }}\n{job}");
            let got = told(&[("a.yml", &first), ("b.yml", &after)], &["a"]);
            let wants = if wants { may(&["Release"]) } else { Vec::new() };
            assert_eq!(got, wants, "{name} {of}");
        }
        let whatever = "name: Release\non: [workflow_run]\njobs: {}";
        assert_eq!(told(&[CI, ("b.yml", whatever)], &["a"]), may(&["Release"]));
    }

    /// It can have another name at each branch.
    #[test]
    fn a_first_one_counts_by_each_of_its_names() {
        let build = ("ci.yml", CI.1.replace("CI", "Build"));
        for of in ["CI", "Build"] {
            let ship = SHIP.replace("[CI]", &format!("[{of}]"));
            let default = [("ci.yml", build.1.as_str()), ("ship.yml", ship.as_str())];
            let got = told_of(&around([&[], &[CI], &default], &["a"]));
            assert_eq!(got, may(&["Ship"]), "{of}");
        }
    }

    /// Such as the one that builds GitHub Pages.
    #[test]
    fn one_that_follows_what_has_no_file_may() {
        let ship = SHIP.replace("[CI]", "[pages-build-deployment]");
        let quiet = "name: Look\non: { workflow_run: { workflows: [pages-build-deployment] } }\njobs: { a: { runs-on: x } }";
        let of = |flow: &str, apart: Option<&[&str]>| {
            let mut some = into_default(&[], &[CI, ("ship.yml", flow)], &["a"]);
            some.apart = apart.map(|all| all.iter().map(|name| name.to_string()).collect());
            let (all, is_all) = found(&some, "main");
            (all.len(), is_all)
        };
        assert_eq!(
            of(&ship, Some(&["CodeQL", "pages-build-deployment"])),
            (1, true)
        );
        // There is none of that name.
        assert_eq!(of(&ship, Some(&["CodeQL"])), (0, true));
        // Nobody knows which there are.
        assert_eq!(of(&ship, None), (0, false));
        assert_eq!(of(quiet, None), (0, true));
        assert_eq!(of(SHIP, None), (1, true));
        let either = SHIP.replace("[CI]", "[Docs, '!CI']");
        assert_eq!(of(&either, None), (0, false));
        let elsewhere = ship.replace("deployment]", "deployment], branches: [next]");
        assert_eq!(of(&elsewhere, None), (0, true));
    }

    #[test]
    fn an_environment_that_may_be_a_preview_may_be_none() {
        for (environment, wants) in [
            ("live", Some(true)),
            ("2024", Some(true)),
            ("{ name: 2024 }", Some(true)),
            ("\"${{ inputs.where }}\"", Some(true)),
            ("pr-preview", None),
            ("\"preview-${{ github.event.number }}\"", None),
            (
                "\"${{ github.ref_name == 'main' && 'live' || 'preview' }}\"",
                Some(false),
            ),
        ] {
            let flow =
                format!("name: CI\non: push\njobs: {{ a: {{ environment: {environment} }} }}");
            let got = told(&[("a.yml", &flow)], &["a"]);
            let wants: Vec<_> = wants.into_iter().map(|is| ("CI".to_string(), is)).collect();
            assert_eq!(got, wants, "{environment}");
        }
    }

    /// One that a workflow names is up to that one, where it runs at all.
    #[test]
    fn an_environment_is_up_to_a_workflow_that_runs() {
        let past = json!({ "history": { "nodes": [
            { "deployments": { "totalCount": 1, "nodes": [{ "environment": "live" }] } }
        ] } });
        let of = |mut some: Around| {
            some.data["r0"]["item"]["baseRef"]["past"] = past.clone();
            environments(&some).unwrap().0
        };
        let ship = ("ship.yml", SHIP);
        // It follows, and stands where GitHub reads it, or not.
        assert_eq!(of(around([&[], &[CI], &[ship]], &["a"])), [""; 0]);
        assert_eq!(of(around([&[], &[CI, ship], &[CI]], &["a"])), ["live"]);
        assert_eq!(of(into_default(&[], &[CI, ship], &["a"])), [""; 0]);
        let by_hand = SHIP.replace("on: { ", "on: { workflow_dispatch: , ");
        let some = around([&[], &[CI, ("ship.yml", &by_hand)], &[CI]], &["a"]);
        assert_eq!(of(some), [""; 0]);
        // Switched off, and a copy of somebody else's.
        let mut off = into_default(&[], &[CI, ship], &["a"]);
        off.on = Some([("ship.yml".to_string(), false)].into());
        assert_eq!(of(off), ["live"]);
        let theirs = SHIP.replace("a: { ", "a: { if: \"github.repository == 'mira/shop'\", ");
        let theirs = into_default(&[], &[CI, ("ship.yml", &theirs)], &["a"]);
        assert_eq!(of(theirs), ["live"]);
        // An expression names it as a text of its own.
        for (text, wants) in [("'live'", 0), ("'alive'", 1)] {
            let named = format!("\"${{{{ inputs.now && {text} }}}}\"");
            let flow = SHIP.replace("environment: live", &format!("environment: {named}"));
            let some = into_default(&[], &[("ship.yml", &flow)], &["a"]);
            assert_eq!(of(some).len(), wants, "{text}");
        }
    }

    /// A number and a boolean are a name too, and an empty one is none.
    #[test]
    fn a_name_is_what_github_takes_for_one() {
        let job = "jobs: { a: { environment: live } }";
        for (name, of, wants) in [
            ("2024", "2024", Some("2024")),
            ("2024", "'2024'", Some("2024")),
            ("true", "true", Some("true")),
            ("2024", ".github/workflows/a.yml", None),
            ("\"\"", ".github/workflows/a.yml", Some("a.yml")),
            ("", ".github/workflows/a.yml", Some("a.yml")),
            ("\"\"", "a.yml", Some("a.yml")),
        ] {
            let first = format!("name: {name}\non: push\n{job}");
            for of in [of.to_string(), format!("[{of}]")] {
                let after =
                    format!("name: Then\non: {{ workflow_run: {{ workflows: {of} }} }}\n{job}");
                let got = told(&[("a.yml", &first), ("b.yml", &after)], &["a"]);
                let is_named = wants.unwrap_or("2024");
                assert_eq!(got[0], (is_named.to_string(), true), "{name}");
                assert_eq!(got.len() == 2, wants.is_some(), "{name} {of}");
            }
        }
    }

    #[test]
    fn a_workflow_with_the_name_of_a_place_is_said_once() {
        let named = vec![Workflow {
            repository: None,
            file: "a.yml".into(),
            name: "live".into(),
        }];
        assert_eq!(beside(named, Vec::new(), &["live".to_string()]), [""; 0]);
    }

    #[test]
    fn a_job_in_another_file_counts() {
        // As GitHub recommends it, too.
        for at in ["./", "$/", "$/x/../"] {
            let main = format!(
                "name: Main\non: push\njobs: {{ a: {{ uses: {at}.github/workflows/x.yml }} }}"
            );
            for (job, wants) in [("environment: live", 1), ("runs-on: x", 0)] {
                let called = format!("on: workflow_call\njobs: {{ a: {{ {job} }} }}");
                let got = told(&[("a.yml", &main), ("x.yml", &called)], &["a"]);
                assert_eq!(got.len(), wants, "{at} {job}");
                assert!(got.iter().all(|(_, is_sure)| *is_sure), "{at}");
            }
        }
        let calls = |file: &str| {
            format!("name: Main\non: push\njobs: {{ a: {{ uses: ./.github/workflows/{file} }} }}")
        };
        let called = "on: workflow_call\njobs: { a: { environment: live } }";
        let (one, two) = (calls("x.yml"), calls("a.yml"));
        assert_eq!(
            told(&[("a.yml", &one), ("x.yml", called)], &["a"]),
            [("Main".into(), true)]
        );
        assert_eq!(told(&[("a.yml", &one)], &["a"]), []);
        // One that calls itself comes to an end, and so do many that call each other.
        let jobs: Vec<String> = (0..30)
            .map(|n| format!("j{n}: {{ uses: ./.github/workflows/f{n}.yml }}"))
            .collect();
        let each = format!("on: push\njobs: {{ {} }}", jobs.join(", "));
        let names: Vec<String> = (0..30).map(|n| format!("f{n}.yml")).collect();
        let all: Vec<(&str, &str)> = names
            .iter()
            .map(|name| (name.as_str(), each.as_str()))
            .collect();
        assert_eq!(told(&all, &["a"]), []);
        assert_eq!(told(&[("a.yml", &two)], &["a"]), []);
    }

    /// It has no environment, and says it by its name or by that of its file.
    #[test]
    fn one_that_calls_a_deploy_by_its_name_is_one() {
        let calls = |file: &str| {
            format!("name: CI\non: push\njobs: {{ a: {{ uses: ./.github/workflows/{file} }} }}")
        };
        let next = |name: &str, file: &str| {
            format!(
                "name: {name}\non: workflow_call\njobs: {{ a: {{ uses: ./.github/workflows/{file} }} }}"
            )
        };
        let last = |name: &str| {
            format!("name: {name}\non: workflow_call\njobs: {{ a: {{ runs-on: x }} }}")
        };
        let sure = [("CI".to_string(), true)];
        let of = |all: &[(&str, &str)]| told(all, &["a"]);
        // At once, by the one name or the other.
        let (first, by_file) = (calls("x.yml"), calls("deploy.yml"));
        let (ship, quiet) = (last("Deploy the shop"), last("Tests"));
        assert_eq!(of(&[("ci.yml", &first), ("x.yml", &ship)]), sure);
        assert_eq!(of(&[("ci.yml", &by_file), ("deploy.yml", &quiet)]), sure);
        // Over two steps.
        let step = next("Build", "y.yml");
        let over = |end: &str| {
            of(&[
                ("ci.yml", first.as_str()),
                ("x.yml", step.as_str()),
                ("y.yml", end),
            ])
        };
        assert_eq!(over(&ship), sure);
        // In a circle, with one that deploys in it and without.
        assert_eq!(over(&next("Publish", "ci.yml")), sure);
        assert_eq!(over(&next("Lint", "x.yml")), []);
        // One that is none.
        assert_eq!(of(&[("ci.yml", &first), ("x.yml", &quiet)]), []);
        // One that nobody can read: there may be more.
        let some = into_default(&[], &[("ci.yml", &first), ("x.yml", "on: 7")], &["a"]);
        assert_eq!(found(&some, "main"), (Vec::new(), false));
        // What checks it stays a check, whatever it calls.
        let some = into_default(&[], &[("ci.yml", &first), ("x.yml", &ship)], &["a"]);
        assert!(is_check(&some, "ci.yml"));
        assert!(!is_check(&some, "x.yml"));
    }

    #[test]
    fn what_another_repository_runs_may_deploy() {
        let of = |uses: &str, more: &str| {
            format!("name: Main\non: push\njobs: {{ a: {{ uses: \"{uses}\" }}{more} }}")
        };
        let away = of("mira/tools/.github/workflows/x.yml@v1", "");
        assert_eq!(told(&[("a.yml", &away)], &["a"]), [("Main".into(), false)]);
        let both = of(
            "mira/tools/.github/workflows/x.yml@v1",
            ", b: { environment: live }",
        );
        assert_eq!(told(&[("a.yml", &both)], &["a"]), [("Main".into(), true)]);
        // Also behind one of its own.
        let own = of("./.github/workflows/b.yml", "");
        let second =
            "on: workflow_call\njobs: { a: { uses: mira/tools/.github/workflows/x.yml@v1 } }";
        assert_eq!(
            told(&[("a.yml", &own), ("b.yml", second)], &["a"]),
            [("Main".into(), false)]
        );
    }

    #[test]
    fn a_copy_of_somebody_elses_is_left_out() {
        let of = |name: &str| {
            format!(
                "name: Release\non: push\njobs: {{ a: {{ if: \"github.repository == '{name}'\" }} }}"
            )
        };
        assert_eq!(told(&[("a.yml", &of("mira/shop"))], &["a"]), []);
        let own = of("Acme/shop");
        assert_eq!(told(&[("a.yml", &own)], &["a"]), [("Release".into(), true)]);
        // Nobody knows which one this is.
        let theirs = of("mira/shop");
        let mut some = around([&[], &[("a.yml", &theirs)], &[]], &["a"]);
        some.data["r0"]["nameWithOwner"] = Value::Null;
        assert_eq!(found(&some, "main").0.len(), 1);
    }

    #[test]
    fn what_the_merge_brings_counts() {
        let deploy = ("a.yml", "name: Deploy\non: push\njobs: {}");
        let quiet = ("a.yml", "name: Deploy\non: workflow_dispatch\njobs: {}");
        let path = &[".github/workflows/a.yml"][..];
        let names = |newest: &[(&str, &str)], into: &[(&str, &str)], files: &[&str]| {
            let (found, is_all) = found(&around([newest, into, &[]], files), "main");
            (found.len(), is_all)
        };
        assert_eq!(names(&[deploy], &[quiet], path), (1, true));
        assert_eq!(names(&[], &[deploy], path), (0, true));
        // Nobody knows whether the branch had it before the two split off: it may.
        assert_eq!(names(&[quiet], &[deploy], path), (1, true));
        assert_eq!(names(&[quiet], &[quiet], path), (0, true));
        assert_eq!(names(&[quiet], &[("a.yml", "on: 7")], path), (0, false));
        // The branch changed it meanwhile, and the pull request did not.
        assert_eq!(names(&[quiet], &[deploy], &["b"]), (1, true));
        assert_eq!(names(&[], &[("a.yml", "on: 7")], &["b"]), (0, false));
    }

    /// The merged file has something of each side.
    #[test]
    fn a_workflow_that_both_sides_changed_may_do_what_either_does() {
        let path = &[".github/workflows/ci.yml"][..];
        let of = |brings: &str, theirs: &str| {
            told_of(&into_default(
                &[("ci.yml", brings)],
                &[("ci.yml", theirs)],
                path,
            ))
        };
        let by_hand = "name: CI\non: workflow_dispatch\njobs: { a: { environment: live } }";
        let live = "name: CI\non: push\njobs: { a: { environment: live } }";
        // It starts by the one, and deploys by the other: neither does both.
        let plain = "name: CI\non: push\njobs: { a: { runs-on: x } }";
        assert_eq!(of(by_hand, plain), may(&["CI"]));
        assert_eq!(of(plain, by_hand), may(&["CI"]));
        assert_eq!(of(by_hand, live), may(&["CI"]));
        // What it brings is there, whatever the branch had.
        assert_eq!(of(live, by_hand), [("CI".to_string(), true)]);
        // Each by its name, where that is another one too.
        let renamed = live.replace("CI", "Ship");
        let both = [("CI".to_string(), true), ("Ship".into(), false)];
        assert_eq!(of(live, &renamed), both);
        let quiet = "name: CI\non: workflow_dispatch\njobs: { a: { runs-on: x } }";
        assert_eq!(of(quiet, plain), []);
        // One that it calls, in either version.
        let calls = "name: Main\non: push\njobs: { a: { uses: ./.github/workflows/ci.yml } }";
        let main = ("main.yml", calls);
        for (brings, theirs) in [(quiet, by_hand), (by_hand, quiet)] {
            let into = [main, ("ci.yml", theirs)];
            let got = told_of(&into_default(&[("ci.yml", brings)], &into, path));
            assert_eq!(got.len(), 1, "{got:?}");
            assert_eq!(got[0].0, "Main");
        }
    }

    #[test]
    fn what_can_not_be_told_is_not_left_out() {
        let paths = (
            "a.yml",
            "name: Deploy\non: { push: { paths: ['server/**'] } }\njobs: {}",
        );
        let mut some = around([&[], &[paths], &[]], &["docs/a.md"]);
        assert_eq!(found(&some, "main"), (Vec::new(), true));
        some.are_all = false;
        let (all, is_all) = found(&some, "main");
        assert!(is_all && all.len() == 1 && !all[0].is_sure, "{all:?}");
        some.is_cut = true;
        assert!(!found(&some, "main").1);
        // Switched off it never starts.
        some.on = Some([("a.yml".to_string(), false)].into());
        assert_eq!(found(&some, "main").0, []);
        some.data["r0"]["item"]["baseRef"]["target"] = Value::Null;
        assert!(!found(&some, "main").1);
    }

    #[test]
    fn an_environment_of_nobodys_workflow_is_said() {
        let flow = "on: workflow_dispatch\njobs: { a: { environment: staging }, b: { environment: \"${{ inputs.live && 'cloud' || 'other' }}\" } }";
        let mut some = around([&[], &[("a.yml", flow)], &[]], &["a"]);
        let all = [
            vec!["Production", "staging"],
            vec![],
            vec!["cloud", "Production", "Preview", "docs"],
        ];
        let commits = all.map(|names| {
            let nodes: Vec<Value> = names.iter().map(|n| json!({ "environment": n })).collect();
            json!({ "deployments": { "totalCount": nodes.len(), "nodes": nodes } })
        });
        some.data["r0"]["item"]["baseRef"]["past"] = json!({ "history": { "nodes": commits } });
        let wants = vec!["Production".to_string(), "docs".into()];
        assert_eq!(environments(&some), Some((wants.clone(), true)));
        // More than GitHub gives at once.
        some.data["r0"]["item"]["baseRef"]["past"]["history"]["nodes"][0]["deployments"]["totalCount"] =
            json!(11);
        assert_eq!(environments(&some), Some((wants, false)));
        some.data["r0"]["item"]["baseRef"]["past"] = Value::Null;
        assert_eq!(environments(&some), None);
    }

    #[test]
    fn the_last_runs_tell_whether_it_really_runs() {
        let runs = |all: &[(&str, &str)]| {
            let one =
                |(event, ended): &(&str, &str)| json!({ "event": event, "conclusion": ended });
            let all: Vec<Value> = all.iter().map(one).collect();
            is_running(&json!({ "workflow_runs": all }))
        };
        let skipped = ("push", "skipped");
        assert_eq!(runs(&[]), Some(true));
        assert_eq!(runs(&[skipped]), Some(false));
        assert_eq!(runs(&[skipped, ("workflow_run", "failure")]), Some(true));
        // Started by hand, or long ago.
        assert_eq!(
            runs(&[("workflow_dispatch", "success"), skipped]),
            Some(false)
        );
        let mut old = vec![skipped; LAST];
        old.push(("push", "success"));
        assert_eq!(runs(&old), Some(false));
        assert_eq!(is_running(&json!({})), None);
        // It runs right now.
        let now = json!({ "workflow_runs": [{ "event": "push", "conclusion": null }] });
        assert_eq!(is_running(&now), Some(true));
        assert_eq!(escaped("release/1 #ü"), "release%2F1%20%23%C3%BC");
    }
}
