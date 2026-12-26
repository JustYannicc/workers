//! Whether a pull request changes a workflow that checks it. A person decides then:
//! what is green was made by the changed one. It counts when the branch it goes into
//! has that workflow, with the workflows and actions of the same repository that it
//! runs. Any other change under `.github` is said, and asks nobody.

use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::quoted;
use super::super::local::{is_workflow_elsewhere, path_in};
use super::super::workflows;
use super::around::Around;

const WORKFLOWS: &str = ".github/workflows/";
const ACTIONS: &str = ".github/actions/";
/// What makes a folder an action.
const MANIFESTS: [&str; 2] = ["action.yml", "action.yaml"];

pub(super) type Flows<'a> = Vec<(&'a str, Option<Yaml>)>;

/// What a workflow runs of its own repository, and whether all of it could be read.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Runs {
    /// The names of their files.
    pub flows: Vec<String>,
    /// Their folders, from the root.
    actions: Vec<String>,
    is_unread: bool,
    /// It runs a workflow of another repository, which can run an action of this one.
    is_elsewhere: bool,
}

/// Why a person is asked: none when it changes none of these.
pub(super) fn changed(around: &Around) -> Option<String> {
    // Without these nobody knows what listens, and that asks by itself.
    let flows = workflows::read(around.into())?;
    let checks = around.at_base()?;
    let named = |file: &str| quoted(file, 60);
    for file in checks.files.keys() {
        if let Some(may) = is_changed(around, file) {
            let changes = if may { "may change" } else { "changes" };
            return Some(format!("it {changes} {}, which checks it", named(file)));
        }
    }
    for file in checks.files.keys() {
        let runs = runs(file, &flows);
        let what =
            |what: &str| format!("it changes {what}, which {} runs to check it", named(file));
        if let Some(other) = runs
            .flows
            .iter()
            .find(|it| is_changed(around, it).is_some())
        {
            return Some(what(&named(other)));
        }
        if let Some(path) = around.names().find(|path| is_in_action(path, &runs)) {
            return Some(what(&named(path)));
        }
        if may_change(around, &runs) {
            return Some(format!(
                "it may change what {} runs to check it",
                named(file)
            ));
        }
    }
    None
}

/// Whether it changes a workflow of the branch it goes into: true when it only may,
/// since GitHub did not tell every name.
fn is_changed(around: &Around, file: &str) -> Option<bool> {
    let path = format!("{WORKFLOWS}{file}");
    if around.names().any(|name| *name == path) {
        return Some(false);
    }
    if around.are_all {
        return None;
    }
    let (now, there) = (text(around.newest(), file), text(around.into(), file));
    (now.is_none() || now != there).then_some(true)
}

fn text<'a>(commit: &'a Value, file: &str) -> Option<&'a str> {
    let files = commit["workflows"]["object"]["entries"].as_array()?;
    let one = files.iter().find(|one| one["name"] == file)?;
    one["object"]["text"].as_str()
}

fn is_manifest(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    MANIFESTS.contains(&name)
}

/// Whether a file belongs to one of its actions. These can run others, which are not
/// read here: so each manifest counts, and all that is where actions mostly are. Of
/// one in the root its manifest counts alone.
fn is_in_action(path: &str, runs: &Runs) -> bool {
    let is_in = |folder: &String| {
        let rest = path.strip_prefix(folder.as_str());
        // The folder itself is a link, or a repository of its own.
        !folder.is_empty() && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    !runs.actions.is_empty()
        && (is_manifest(path) || path.starts_with(ACTIONS) || runs.actions.iter().any(is_in))
}

/// Whether it may change something that it runs and nobody can tell.
fn may_change(around: &Around, runs: &Runs) -> bool {
    let is_here = |folder: &String| folder.starts_with(".github/");
    let github = |commit: &Value| commit["github"]["oid"].as_str().map(str::to_string);
    let (now, there) = (github(around.newest()), github(around.into()));
    let is_same = now.is_some() && now == there && runs.actions.iter().all(is_here);
    let is_open = runs.is_unread || runs.is_elsewhere || !runs.actions.is_empty();
    match around.are_all {
        _ if is_same || !is_open => false,
        false => true,
        true => {
            let counts = |path: &String| path.starts_with(".github/") || is_manifest(path);
            let is_action = |path: &String| path.starts_with(ACTIONS);
            (runs.is_unread && around.names().any(counts))
                || (runs.is_elsewhere && around.names().any(is_action))
        }
    }
}

/// `flows`: the workflows of the branch it goes into.
pub(super) fn runs(file: &str, flows: &Flows) -> Runs {
    let mut found = Runs::default();
    let mut open = vec![file.to_string()];
    let mut seen: Vec<String> = Vec::new();
    while let Some(one) = open.pop() {
        if seen.contains(&one) {
            continue;
        }
        let flow = flows.iter().find(|(name, _)| *name == one);
        let Some((_, Some(flow))) = flow else {
            found.is_unread = true;
            seen.push(one);
            continue;
        };
        for used in uses(flow) {
            // What another repository has is not changed here.
            found.is_elsewhere |= is_workflow_elsewhere(used);
            let Some(path) = path_in(used) else {
                continue;
            };
            match path
                .as_deref()
                .map(|path| (path, path.strip_prefix(WORKFLOWS)))
            {
                Some((_, Some(other))) => open.push(other.to_string()),
                Some((folder, None)) => found.actions.push(folder.to_string()),
                None => found.is_unread = true,
            }
        }
        seen.push(one);
    }
    seen.retain(|one| one != file);
    found.flows = seen;
    found
}

/// All that its jobs and their steps use.
fn uses(flow: &Yaml) -> Vec<&str> {
    let jobs = flow.get("jobs").and_then(Yaml::as_mapping);
    let mut all = Vec::new();
    for (_, job) in jobs.into_iter().flatten() {
        let steps = job.get("steps").and_then(Yaml::as_sequence);
        let each = std::iter::once(job).chain(steps.into_iter().flatten());
        all.extend(each.filter_map(|one| one.get("uses")?.as_str()));
    }
    all
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::around::tests::around;
    use super::*;

    const CI: &str = "on: pull_request\njobs: { a: { steps: [{ uses: actions/checkout@v5 }] } }";

    /// The workflows at its newest commit and at the branch it goes into.
    fn of(newest: &[(&str, &str)], base: &[(&str, &str)], files: &[&str]) -> Option<String> {
        changed(&around([newest, base, &[]], files))
    }

    fn says(got: Option<String>, words: &str) {
        let got = got.expect("a reason");
        assert!(got.contains(words), "{words}: {got}");
    }

    #[test]
    fn a_change_of_what_checks_it_asks() {
        let ci = [("ci.yml", CI)];
        let path = &[".github/workflows/ci.yml"][..];
        let words = "it changes \"ci.yml\", which checks it";
        for on in ["pull_request", "push", "pull_request_target"] {
            let flow = format!("on: {on}\njobs: {{}}");
            let base = [("ci.yml", flow.as_str())];
            // Deleted, changed in whatever way, and the same as before.
            says(of(&[], &base, path), words);
            says(
                of(&[("ci.yml", "on: workflow_dispatch")], &base, path),
                words,
            );
            says(of(&base, &base, path), words);
            // It did not touch it, though the branch has another one by now.
            assert_eq!(of(&[], &base, &["docs/a.md"]), None);
        }
        // The first one, and one that does not check it.
        assert_eq!(of(&ci, &[], path), None);
        for quiet in [
            "on: workflow_dispatch",
            "on: { push: { branches: [main] } }",
            "on: { pull_request: { paths: ['server/**'] } }",
        ] {
            assert_eq!(of(&ci, &[("ci.yml", quiet)], path), None, "{quiet}");
        }
        let other = [".github/dependabot.yml", ".github/workflows/next.yml"];
        assert_eq!(of(&ci, &ci, &other), None);
        // Switched off it checks nothing.
        let mut off = around([&ci, &ci, &[]], path);
        off.on = Some([("ci.yml".to_string(), false)].into());
        assert_eq!(changed(&off), None);
        // One that can't be read may check it.
        says(of(&[], &[("ci.yml", "on: 7")], path), words);
    }

    #[test]
    fn a_name_that_is_not_told_can_be_that_one() {
        let ci = [("ci.yml", CI)];
        let part = |newest: &[(&str, &str)]| {
            let mut some = around([newest, &ci, &[]], &["docs/a.md"]);
            some.are_all = false;
            changed(&some)
        };
        assert_eq!(part(&ci), None);
        let words = "it may change \"ci.yml\", which checks it";
        says(part(&[]), words);
        says(part(&[("ci.yml", "on: pull_request")]), words);
    }

    #[test]
    fn what_it_runs_counts_too() {
        let ci = "on: pull_request\njobs: { a: { uses: ./.github/workflows/build.yml }, b: { steps: [{ uses: ./tools/lint }] } }";
        let build = "on: workflow_call\njobs: { a: { uses: ./.github/workflows/deep.yml }, b: { uses: ./.github/workflows/build.yml } }";
        let deep =
            "on: workflow_call\njobs: { a: { steps: [{ uses: './.github/actions/setup/' }] } }";
        let all = [("build.yml", build), ("ci.yml", ci), ("deep.yml", deep)];
        for path in [
            ".github/workflows/build.yml",
            ".github/workflows/deep.yml",
            ".github/actions/setup/index.js",
            ".github/actions/other/run.sh",
            "tools/lint/run.sh",
            "elsewhere/action.yaml",
        ] {
            let name = path.trim_start_matches(WORKFLOWS);
            let words = format!("it changes \"{name}\", which \"ci.yml\" runs to check it");
            says(of(&all, &all, &["docs/a.md", path]), &words);
        }
        for path in [
            "tools/linter.sh",
            "tools/a.sh",
            ".github/dependabot.yml",
            "docs/a.md",
        ] {
            assert_eq!(of(&all, &all, &[path]), None, "{path}");
        }
        // Without an action of its own a manifest is a file like others.
        let plain = [("ci.yml", CI)];
        assert_eq!(of(&plain, &plain, &["elsewhere/action.yml"]), None);
        // An action in the root: not every file is a part of it.
        let root = [("ci.yml", "on: push\njobs: { a: { steps: [{ uses: ./ }] } }")];
        assert_eq!(of(&root, &root, &["src/index.js"]), None);
        says(of(&root, &root, &["action.yml"]), "\"action.yml\"");
    }

    /// Both ways to name what is in the same repository.
    #[test]
    fn a_reference_to_the_repository_itself_counts() {
        let flow = |uses: &str| format!("on: pull_request\njobs: {{ a: {{ uses: {uses} }} }}");
        let step = |on: &str, uses: &str| {
            format!("on: {on}\njobs: {{ a: {{ steps: [{{ uses: {uses} }}] }} }}")
        };
        for at in ["./", "$/", "$//", "$/x/../"] {
            // A workflow, an action, and one behind the other.
            let test = flow(&format!("{at}.github/workflows/test.yml"));
            let lint = step("pull_request", &format!("{at}tools/lint"));
            let called = step("workflow_call", &format!("{at}tools/deep"));
            let plain = "on: workflow_call\njobs: {}";
            for (ci, called, path) in [
                (&test, plain, ".github/workflows/test.yml"),
                (&lint, plain, "tools/lint/index.js"),
                (&test, called.as_str(), "tools/deep/index.js"),
                // The folder can be a link itself.
                (&lint, plain, "tools/lint"),
            ] {
                let all = [("ci.yml", ci.as_str()), ("test.yml", called)];
                says(of(&all, &all, &[path]), "\"ci.yml\" runs to check it");
                assert_eq!(of(&all, &all, &["tools/linter.js"]), None, "{at}");
            }
        }
        // One that leads out of the repository: nobody can tell what it is.
        let out = step("pull_request", "$/../x");
        let all = [("ci.yml", out.as_str())];
        says(of(&all, &all, &[".github/x.sh"]), "may change what");
        // A workflow of another repository can run an action of this one.
        let away = flow("mira/tools/.github/workflows/x.yml@v1");
        let all = [("ci.yml", away.as_str())];
        says(
            of(&all, &all, &[".github/actions/x/run.sh"]),
            "may change what",
        );
        assert_eq!(of(&all, &all, &[".github/dependabot.yml"]), None);
    }

    #[test]
    fn what_it_runs_may_not_be_told() {
        let ci = "on: pull_request\njobs: { a: { uses: ./.github/workflows/gone.yml } }";
        let words = "it may change what \"ci.yml\" runs to check it";
        let all = [("ci.yml", ci)];
        says(of(&all, &all, &[".github/x.sh"]), words);
        assert_eq!(of(&all, &all, &["docs/a.md"]), None);
        // An action, and not every name.
        let ci = "on: pull_request\njobs: { a: { steps: [{ uses: ./.github/actions/x }] } }";
        let all = [("ci.yml", ci)];
        let part = |oids: [Value; 2]| {
            let mut some = around([&all, &all, &[]], &["docs/a.md"]);
            some.are_all = false;
            let [now, there] = oids;
            let item = &mut some.data["r0"]["item"];
            item["commits"]["nodes"][0]["commit"]["github"]["oid"] = now;
            item["baseRef"]["target"]["github"]["oid"] = there;
            changed(&some)
        };
        assert_eq!(part([json!("g"), json!("g")]), None);
        says(part([json!("g"), json!("h")]), words);
        says(part([Value::Null, Value::Null]), words);
    }
}
