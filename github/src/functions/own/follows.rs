//! Which workflow follows which: with `workflow_run` one starts when another one ran.
//! GitHub reads those from the default branch alone.

use serde_yaml_ng::Value as Yaml;

use super::branches::{fits_name, takes, takes_name};
use super::workflows::{on, part, text};

/// The workflows of a commit by the names of their files.
pub(super) type Flows<'a> = Vec<(&'a str, Yaml)>;

/// The name that it gives itself. An empty one is none.
fn own_name(flow: &Yaml) -> Option<String> {
    let name = flow.get("name").and_then(text);
    name.filter(|name| !name.trim().is_empty())
}

pub(super) fn name_of(file: &str, flow: &Yaml) -> String {
    own_name(flow).unwrap_or_else(|| file.to_string())
}

/// What it may be called there. One without a name goes by its path at GitHub. Whether
/// that also counts here GitHub's documents don't say, so it does.
fn names_of(file: &str, flow: &Yaml) -> Vec<String> {
    let by_file = || vec![file.to_string(), format!(".github/workflows/{file}")];
    own_name(flow).map_or_else(by_file, |name| vec![name])
}

/// Whether `event`, a `workflow_run`, takes a workflow of that name. Without a list that
/// can be read nobody can tell, and it may.
fn takes_it(event: &Yaml, name: &str) -> bool {
    part(event, "workflows").and_then(|listed| takes_name(listed, name)) != Some(false)
}

/// Whether it follows that workflow. `versions`: the same file at each branch that
/// matters, since it can have another name there.
pub(super) fn comes_after<'a>(
    event: &Yaml,
    file: &str,
    versions: impl IntoIterator<Item = &'a Yaml>,
) -> bool {
    let mut names = versions.into_iter().flat_map(|flow| names_of(file, flow));
    names.any(|name| takes_it(event, &name))
}

/// The versions of a file in these.
pub(super) fn versions<'a, 'f: 'a>(
    flows: impl IntoIterator<Item = &'a (&'f str, Yaml)>,
    file: &str,
) -> impl Iterator<Item = &'a Yaml> {
    let flows = flows.into_iter();
    flows.filter_map(move |(name, flow)| (*name == file).then_some(flow))
}

/// Whether it names a workflow that is none of these: one of GitHub's own has no file.
fn names_another<'a, 'f: 'a>(
    event: &Yaml,
    flows: impl IntoIterator<Item = &'a (&'f str, Yaml)>,
) -> bool {
    let known: Vec<String> = flows
        .into_iter()
        .flat_map(|(file, flow)| names_of(file, flow))
        .collect();
    let is_other = |one: &Yaml| {
        let one = text(one).filter(|one| !one.starts_with('!'));
        one.is_some_and(|one| {
            known
                .iter()
                .all(|name| fits_name(&one, name, false) == Some(false))
        })
    };
    match part(event, "workflows") {
        Some(Yaml::Sequence(all)) => all.iter().any(is_other),
        listed => listed.is_some_and(is_other),
    }
}

/// A workflow by its set and its place in it.
pub(super) type At = (usize, usize);

/// What starts, and what then follows.
#[derive(Debug, Default)]
pub(super) struct Followed {
    /// The first ones, and those that follow one of them.
    pub all: Vec<At>,
    /// Those that name a workflow which nobody found.
    pub lost: Vec<At>,
}

/// `sets`: workflows, and whether GitHub reads those that follow there. `started`: the
/// first ones, and whether each surely runs on one of `branches`; without any of these
/// nobody knows. The others run on the default branch, and what its name is nobody asked.
/// `apart`: the names of those of GitHub's own, which have no file: none when they were
/// not told. They run when they want.
pub(super) fn following(
    sets: &[(&Flows, bool)],
    mut started: Vec<(At, bool)>,
    branches: &[&str],
    apart: Option<&[String]>,
    is_on: impl Fn(&str, &Yaml) -> bool,
) -> Followed {
    let first = started.len();
    let mut lost = Vec::new();
    let every = || sets.iter().flat_map(|(flows, _)| flows.iter());
    // Each round finds those that follow one of the last.
    loop {
        let mut more = Vec::new();
        for (set, (flows, _)) in sets.iter().enumerate().filter(|(_, (_, is_read))| *is_read) {
            for (n, (file, flow)) in flows.iter().enumerate() {
                let Some(after) = on(flow, "workflow_run").filter(|_| is_on(file, flow)) else {
                    continue;
                };
                // One of the first ones can follow another one too.
                let is_new = started[first..].iter().all(|(at, _)| *at != (set, n));
                let may_be_there = |branch: &&str| takes(after, branch) != Some(false);
                let is_there = branches.is_empty() || branches.iter().any(may_be_there);
                let follows = |((set, n), is_known): &(At, bool)| {
                    let file = sets[*set].0[*n].0;
                    (is_there || !is_known) && comes_after(after, file, versions(every(), file))
                };
                let is_apart = |name: &String| is_there && takes_it(after, name);
                if is_new
                    && (started.iter().any(follows) || apart.into_iter().flatten().any(is_apart))
                {
                    more.push(((set, n), false));
                } else if apart.is_none()
                    && is_there
                    && !lost.contains(&(set, n))
                    && names_another(after, every())
                {
                    lost.push((set, n));
                }
            }
        }
        if more.is_empty() {
            let all = started.into_iter().map(|(at, _)| at).collect();
            return Followed { all, lost };
        }
        started.extend(more);
    }
}
