//! What a merge deploys, as far as GitHub shows it: for the person who reads its
//! line and for whoever called it. It decides nothing and holds nothing up.
//!
//! - Workflows that the push of the merge starts by its files, and those that
//!   follow them, when they have an environment or a name that says so. One whose
//!   last runs on the branch were all skipped may still run. One that wants another
//!   repository by its `if:` never does: see [`never_runs`].
//! - Those that start with what the merge does to pull requests: see [`pulls`].
//! - Environments that were deployed with the last commits of the branch by
//!   somebody else than a workflow, as Vercel does.

use std::time::Duration;

use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::Deploys;
use super::super::branches::takes;
use super::super::local::path_in;
use super::super::skipped::never_runs;
use super::super::workflows::{self, on};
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
            all.sure.extend(deployed);
            all.is_unknown |= !are_all;
        }
        None => all.is_unknown = true,
    }
    all.is_unknown |= !are_all;
    for name in named {
        if !all.sure.contains(&name) && !all.maybe.contains(&name) {
            all.maybe.push(name);
        }
    }
    all
}

/// The workflows as they are after the merge, by the names of their files, and
/// whether each could be read: a file that it changes counts as it brings it.
pub(super) fn after(around: &Around) -> (Vec<(&str, Yaml)>, bool) {
    let mut is_all = !around.is_cut;
    let mut flows = Vec::new();
    let is_changed = |file: &str| {
        let path = format!(".github/workflows/{file}");
        around.names().any(|name| *name == path)
    };
    for (commit, is_brought) in [(around.into(), false), (around.newest(), true)] {
        let Some(read) = workflows::read(commit) else {
            is_all = false;
            continue;
        };
        for (file, flow) in read {
            if is_changed(file) != is_brought {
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

pub(in super::super) fn name_of<'a>(file: &'a str, flow: &'a Yaml) -> &'a str {
    flow.get("name").and_then(Yaml::as_str).unwrap_or(file)
}

/// Those that start with the merge and deploy something, the sure ones first, and
/// whether nothing was left untold.
fn found(around: &Around, base: &str) -> (Vec<Found>, bool) {
    let (flows, is_all) = after(around);
    let is_on = |file: &str| around.is_on(file);
    let mut started: Vec<(usize, bool)> = Vec::new();
    let is_on = |file: &str, flow: &Yaml| is_on(file) && !is_foreign(flow, around.repository());
    for (n, (file, flow)) in flows.iter().enumerate() {
        let Some(push) = on(flow, "push").filter(|_| is_on(file, flow)) else {
            continue;
        };
        let starts = [takes(push, base), around.touches(push)];
        if starts.contains(&Some(false)) {
            continue;
        }
        // Nobody can tell: it may, and that is said with its name.
        started.push((n, !starts.contains(&None)));
    }
    // Each round finds those that follow one of the last.
    loop {
        let follows = |(n, (file, flow)): (usize, &(&str, Yaml))| {
            let after = on(flow, "workflow_run").filter(|_| is_on(file, flow))?;
            let is_new = started.iter().all(|(known, _)| *known != n);
            let is_there = takes(after, base) != Some(false);
            let is_one = started
                .iter()
                .any(|(known, _)| names(after, name_of(flows[*known].0, &flows[*known].1)));
            (is_new && is_there && is_one).then_some((n, false))
        };
        let more: Vec<_> = flows.iter().enumerate().filter_map(follows).collect();
        if more.is_empty() {
            break;
        }
        started.extend(more);
    }
    let mut all: Vec<Found> = started
        .into_iter()
        .map(|(n, is_sure)| (n, is_sure, deploys(&flows, n, Looks::Real)))
        .filter(|(_, _, deploys)| *deploys != Is::No)
        .map(|(n, is_sure, deploys)| Found {
            file: flows[n].0.to_string(),
            name: name_of(flows[n].0, &flows[n].1).to_string(),
            is_sure: is_sure && deploys == Is::Yes,
        })
        .collect();
    all.sort_by_key(|one| !one.is_sure);
    (all, is_all)
}

/// Whether `workflow_run` is about a workflow of that name.
pub(in super::super) fn names(event: &Yaml, name: &str) -> bool {
    match event.get("workflows") {
        Some(Yaml::String(one)) => one == name,
        Some(Yaml::Sequence(all)) => all.iter().any(|one| one.as_str() == Some(name)),
        _ => false,
    }
}

/// What counts as a deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Looks {
    Real,
    /// Also one that is there for a look.
    Previews,
}

impl Looks {
    fn counts(self, environment: &str) -> bool {
        self == Self::Previews || !is_preview(environment)
    }
}

/// Whether a workflow deploys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Is {
    No,
    /// A job of it runs a workflow of another repository, which nobody reads here.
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
        && !pulls::cleans(name_of(file, flow))
        && deploys(&flows, n, Looks::Previews) != Is::Yes
}

/// Whether it wants another repository than the one it is in. Without the name of
/// that nobody can tell.
pub(in super::super) fn is_foreign(flow: &Yaml, repository: Option<&str>) -> bool {
    repository.is_some_and(|repository| never_runs(flow, repository))
}

pub(super) fn deploys(flows: &[(&str, Yaml)], n: usize, looks: Looks) -> Is {
    let (file, flow) = &flows[n];
    let says = format!("{} {file}", name_of(file, flow)).to_lowercase();
    let is_named = SAYS_SO.iter().any(|word| says.contains(word))
        || (looks == Looks::Previews && is_preview(&says));
    match is_named {
        true => Is::Yes,
        false => environment(flows, n, looks, &mut Vec::new()),
    }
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
    if texts(jobs).iter().any(|name| looks.counts(name)) {
        return Is::Yes;
    }
    let mut found = Is::No;
    for (_, job) in jobs.as_mapping().into_iter().flatten() {
        let Some(called) = job.get("uses").and_then(Yaml::as_str) else {
            continue;
        };
        let path = path_in(called).flatten();
        let is = match path
            .as_deref()
            .and_then(|path| path.strip_prefix(".github/workflows/"))
        {
            None => Is::Maybe,
            Some(called) => {
                let at = flows.iter().position(|(file, _)| *file == called);
                at.map_or(Is::No, |at| environment(flows, at, looks, seen))
            }
        };
        found = found.max(is);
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
    let (flows, _) = after(around);
    let of_flows: Vec<String> = flows
        .iter()
        .flat_map(|(_, flow)| texts(flow.get("jobs").unwrap_or(&Yaml::Null)))
        .collect();
    let is_of_flow = |name: &str| {
        let is_it = |text: &String| text == name || (text.contains("${{") && text.contains(name));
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

/// The text of each `environment` in the jobs of a workflow.
fn texts(jobs: &Yaml) -> Vec<String> {
    let jobs = jobs.as_mapping().into_iter().flatten();
    let of_job = |(_, job): (&Yaml, &Yaml)| {
        let it = job.get("environment")?;
        let name = it.as_str().or_else(|| it.get("name")?.as_str())?;
        Some(name.to_string())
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

    use super::super::around::tests::around;
    use super::*;

    /// The workflows at the branch it goes into, and the files it changes.
    fn told(flows: &[(&str, &str)], files: &[&str]) -> Vec<(String, bool)> {
        let (found, is_all) = found(&around([&[], flows, &[]], files), "main");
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
        assert_eq!(names(&[quiet], &[deploy], path), (0, true));
        assert_eq!(names(&[], &[deploy], path), (0, true));
        // The branch changed it meanwhile, and the pull request did not.
        assert_eq!(names(&[quiet], &[deploy], &["b"]), (1, true));
        assert_eq!(names(&[], &[("a.yml", "on: 7")], &["b"]), (0, false));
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
