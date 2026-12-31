//! A run that is started by hand: which workflow, on what, with which inputs, also
//! those that it takes by itself, and what it deploys as far as its file shows it.

use std::collections::BTreeMap;

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::super::line::{LINE, quoted, short, whole};
use super::super::follows::{comes_after, name_of, versions};
use super::super::merging::deploys::{Is, Looks, environment, escaped, is_preview};
use super::super::workflows::{self, OF_COMMIT, on, text};
use super::{Asked, Problem, SEE_REF, all_of};
use crate::config::Config;
use crate::functions::writes::whole_commit;
use crate::functions::{argv, push_opt};
use crate::reads::gh::rest;
use crate::reads::refs::{self, Kind, Tip};
use crate::repo::{Repo, Word};

pub(super) const ID: &str = crate::functions::actions::WORKFLOW_RUN_ID;

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct Request {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// The name of the workflow's file (e.g. "release.yml"), or its numeric id.
    pub workflow: Word,
    /// Branch or tag to run on. It has to be named.
    #[serde(rename = "ref")]
    pub r#ref: Option<String>,
    /// The commit that `ref` is at, by its whole id: github::ref::view gives it. It has
    /// to be named, and with another one by then nothing runs (`head_moved`).
    pub head_sha: Option<String>,
    /// The workflow's inputs. One that it does not have, or that is missing and has to
    /// be there, is refused.
    pub inputs: Option<BTreeMap<String, String>>,
}

pub(super) fn query() -> String {
    format!(
        "query($owner: String!, $name: String!, $branch: String!, $tag: String!, $commit: GitObjectID!) {{
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner
    {}
    at: object(oid: $commit) {OF_COMMIT}
    default: object(expression: \"HEAD\") {OF_COMMIT}
    pulls: object(oid: $commit) {{ ... on Commit {{ associatedPullRequests(first: 100) {{ totalCount nodes {{ state autoMergeRequest(includeStack: true) {{ enabledAt }} }} }} }} }}
  }}
}}",
        refs::asks("{ ... on Commit { oid } }")
    )
}

const MAY: &str = ", which may publish or deploy with the repository's secrets";
const DEPLOYS: &str = ", which deploys";
/// The same for what has no environment, beside what has one.
const MORE: [&str; 2] = [
    ", and may publish with the repository's secrets",
    ", and may publish",
];
/// So much room is always kept for that: also for the start of a name.
const OF_DEPLOYS: usize = 60;
/// A check of it can be the last thing that auto-merge waits for: in fewer letters where
/// there is no room, and that much is always kept.
const MERGES: [&str; 2] = [", and auto-merge may merge then", ", may auto-merge"];
const NO_DEFAULTS: &str = ", defaults unknown";
/// Of a name that can be the one or the other: in one word where there is no room.
const EITHER: [&str; 2] = ["branch or tag ", "ref "];
/// GitHub takes no more inputs than these.
const MANY: usize = 25;

/// An input as the file has it.
struct Input {
    name: String,
    default: Option<String>,
    is_needed: bool,
}

/// None when that can't be read; and none within it when nobody starts it by hand.
fn inputs(flow: &Yaml) -> Option<Option<Vec<Input>>> {
    let Some(event) = on(flow, "workflow_dispatch") else {
        return Some(None);
    };
    let Some(all) = event.get("inputs").filter(|all| !all.is_null()) else {
        return Some(Some(Vec::new()));
    };
    let read = |(name, of): (&Yaml, &Yaml)| {
        Some(Input {
            name: name.as_str()?.to_string(),
            default: of.get("default").and_then(text),
            is_needed: of.get("required") == Some(&Yaml::Bool(true)),
        })
    };
    let all: Option<Vec<_>> = all.as_mapping()?.iter().map(read).collect();
    all.map(Some)
}

impl Request {
    fn sha(&self) -> String {
        let sha = self.head_sha.as_deref().unwrap_or_default();
        sha.to_ascii_lowercase()
    }
    fn on(&self) -> &str {
        self.r#ref.as_deref().unwrap_or_default()
    }

    /// The name of its file: the call says it, or GitHub.
    fn file<'a>(&'a self, seen: &'a Value) -> Option<&'a str> {
        let told = seen["file"]["path"].as_str();
        let told = told.and_then(|path| path.strip_prefix(".github/workflows/"));
        let given = self.workflow.as_str();
        let is_file = given.ends_with(".yml") || given.ends_with(".yaml");
        told.or(is_file.then_some(given))
    }

    /// The workflows at that commit that can be read, and which of them it is: none in
    /// the first when nobody knows, and in the second when it can't be read.
    fn flows<'a>(&self, seen: &'a Value) -> Option<Flows<'a>> {
        let read = workflows::read(&seen["r0"]["at"])?;
        let file = self.file(seen)?;
        let is_there = read.iter().any(|(name, _)| *name == file);
        let many = read.len();
        let flows: Vec<_> = read
            .into_iter()
            .filter_map(|(name, flow)| Some((name, flow?)))
            .collect();
        let found = match flows.iter().position(|(name, _)| *name == file) {
            Some(n) => Found::At(n),
            None if is_there => Found::Unread,
            None => Found::Nowhere,
        };
        Some(Flows {
            is_all: flows.len() == many,
            all: flows,
            found,
        })
    }

    fn given(&self) -> impl Iterator<Item = (&String, &String)> {
        self.inputs.iter().flatten()
    }

    /// What an input is in this run.
    fn value(&self, inputs: &[Input], name: &str) -> Option<String> {
        let given = self
            .given()
            .find(|(given, _)| given.eq_ignore_ascii_case(name));
        let default = || {
            inputs
                .iter()
                .find(|one| one.name.eq_ignore_ascii_case(name))?
                .default
                .clone()
        };
        given.map(|(_, value)| value.clone()).or_else(default)
    }

    /// Where it deploys to, by the environments of its jobs. `None` for one whose name
    /// only the run knows. And whether a job of it has none: that one may publish as well.
    fn deploys(&self, flows: &Flows, n: usize) -> (Vec<Option<String>>, bool) {
        let (flows, is_all) = (&flows.all, flows.is_all);
        let inputs = inputs(&flows[n].1).flatten().unwrap_or_default();
        let (mut all, mut has_others) = (Vec::new(), false);
        for job in jobs_of(&flows[n].1) {
            let Some(to) = environment_of(job) else {
                has_others = true;
                continue;
            };
            let name = match (to.contains("${{"), input_in(&to)) {
                (false, _) => Some(to.clone()),
                (true, Some(input)) => match self.value(&inputs, input) {
                    // An empty one is none.
                    Some(value) if value.is_empty() => {
                        has_others = true;
                        continue;
                    }
                    value => value,
                },
                (true, None) => None,
            };
            let is_look = name.as_deref().is_some_and(is_preview);
            has_others |= is_look;
            if !is_look && !all.contains(&name) {
                all.push(name);
            }
        }
        // A file that it calls can have one: what its name is there nobody follows here.
        let called = environment(&without_own(flows, n), n, Looks::Real, &mut Vec::new());
        // One that can't be read can have one too.
        let is_unread = !is_all && jobs_of(&flows[n].1).any(|job| job.get("uses").is_some());
        let is_maybe = called == Is::Maybe || is_unread;
        let is_more = called == Is::Yes || (is_maybe && !all.is_empty());
        if is_more && !all.contains(&None) {
            all.push(None);
        }
        (all, has_others)
    }
}

fn jobs_of(flow: &Yaml) -> impl Iterator<Item = &Yaml> {
    let jobs = flow.get("jobs").and_then(Yaml::as_mapping);
    jobs.into_iter().flatten().map(|(_, job)| job)
}

fn environment_of(job: &Yaml) -> Option<String> {
    let to = job.get("environment")?;
    let name = text(to).or_else(|| text(to.get("name")?));
    name.filter(|name| !name.is_empty())
}

/// Whether another workflow follows it, which may publish too. Those are the ones of the
/// default branch.
fn is_followed(seen: &Value, one: &(&str, Yaml)) -> bool {
    let Some(others) = workflows::read(&seen["r0"]["default"]) else {
        return true;
    };
    let read = |(file, flow)| Some((file, flow?));
    let known: Vec<_> = others.iter().cloned().filter_map(read).collect();
    let is_there = known.len() == others.len();
    let follows = |(_, other): &(&str, Yaml)| {
        let after = on(other, "workflow_run");
        let its = || versions(known.iter().chain([one]), one.0);
        after.is_some_and(|after| comes_after(after, one.0, its()))
    };
    !is_there || known.iter().any(follows)
}

/// The same workflows, where the jobs of this one have no environment themselves.
fn without_own<'a>(flows: &[(&'a str, Yaml)], n: usize) -> Vec<(&'a str, Yaml)> {
    let mut flows = flows.to_vec();
    let jobs = flows[n].1.get_mut("jobs");
    for (_, job) in jobs.and_then(Yaml::as_mapping_mut).into_iter().flatten() {
        if let Some(job) = job.as_mapping_mut() {
            job.remove("environment");
        }
    }
    flows
}

/// Whether auto-merge is on for a pull request that has this commit. It may be when GitHub
/// does not say, or not of all of them.
fn may_merge(seen: &Value) -> bool {
    let of = &seen["r0"]["pulls"]["associatedPullRequests"];
    let is_off = |pull: &Value| {
        let is_done = matches!(pull["state"].as_str(), Some("CLOSED" | "MERGED"));
        is_done || pull.get("autoMergeRequest").is_some_and(Value::is_null)
    };
    let all = of["nodes"].as_array();
    let all = all.filter(|all| of["totalCount"] == all.len());
    !all.is_some_and(|all| all.iter().all(is_off))
}

/// The input that is the whole of a text, as in `${{ inputs.stage }}`.
fn input_in(text: &str) -> Option<&str> {
    let inside = text.trim().strip_prefix("${{")?.strip_suffix("}}")?.trim();
    let name = inside
        .strip_prefix("inputs.")
        .or_else(|| inside.strip_prefix("github.event.inputs."))?;
    let is_name = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    name.chars().all(is_name).then_some(name)
}

struct Flows<'a> {
    all: Vec<(&'a str, Yaml)>,
    /// None of them was left out, since it can't be read.
    is_all: bool,
    found: Found,
}

enum Found {
    At(usize),
    /// It is there, and can't be read.
    Unread,
    Nowhere,
}

/// `, with a="1", b="2" and 3 more`, in at most so many letters: at least how many.
fn list(what: &str, all: &[(String, String)], most: usize) -> String {
    let named = |(name, value): &(String, String)| {
        let is_plain = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
        let name = if is_plain && name.len() <= 40 {
            name.clone()
        } else {
            quoted(name, 40)
        };
        format!("{name}={}", quoted(value, 40))
    };
    let with = |shown: usize| {
        let names: Vec<String> = all[..shown].iter().map(named).collect();
        let rest = match (shown, all.len() - shown) {
            (_, 0) => String::new(),
            (0, 1) => "1 input".into(),
            (0, more) => format!("{more} inputs"),
            (_, more) => format!(" and {more} more"),
        };
        format!(", {what} {}{rest}", names.join(", "))
    };
    if all.is_empty() {
        return String::new();
    }
    let mut ways = (1..=all.len()).rev().map(with);
    let fits = ways.find(|way| way.chars().count() <= most);
    fits.unwrap_or_else(|| with(0))
}

fn long(text: &str) -> usize {
    text.chars().count()
}

impl Asked for Request {
    const ID: &'static str = ID;
    const DESCRIBE: &'static str = "github::workflow::run::describe";
    const DESC: &'static str = "Start a workflow by hand (workflow_dispatch) on a branch or a tag, which have to be named, at the commit that head_sha says: github::ref::view gives it. A person is always asked.";

    fn repo(&self) -> &Repo {
        &self.repo
    }
    fn commit(&self) -> Option<&str> {
        self.head_sha.as_deref()
    }

    fn lacks(&self) -> Option<Problem> {
        if self.on().trim().is_empty() {
            return Some((
                "no_ref",
                "It needs ref, the branch or the tag to run on.".into(),
            ));
        }
        let sha = whole_commit("head_sha", self.head_sha.as_deref());
        if !matches!(sha, Ok(Some(_))) {
            let why =
                format!("It needs head_sha, the whole id of the commit that ref is at: {SEE_REF}.");
            return Some(("no_commit", why));
        }
        // GitHub takes them for the same one.
        let mut seen = std::collections::BTreeSet::new();
        let twice = self
            .given()
            .find(|(name, _)| !seen.insert(name.to_lowercase()));
        twice.map(|(name, _)| {
            let why = format!(
                "The input {} is there twice, in other capitals.",
                quoted(name, 60)
            );
            ("input_twice", why)
        })
    }

    async fn look(&self, cfg: &Config) -> Result<Value, Error> {
        let (host, owner, name) = self.repo.parts();
        let [branch, tag] = refs::values(self.on());
        let vars = json!({ "owner": owner, "name": name, "branch": branch, "tag": tag, "commit": self.sha() });
        let path = format!(
            "repos/{owner}/{name}/actions/workflows/{}",
            escaped(self.workflow.as_str())
        );
        let query = query();
        let (found, file) = tokio::join!(all_of(cfg, host, &query, vars), rest(cfg, host, &path));
        let file = match file {
            Ok(file) => file,
            Err(Error::Remote { code, .. }) if code == "not_found" => Value::Null,
            Err(error) => return Err(error),
        };
        let mut seen = found?;
        seen["file"] = file;
        Ok(seen)
    }

    fn problem(&self, seen: &Value, is_all: bool) -> Option<Problem> {
        let (on, there) = (whole(self.on()), &seen["r0"]);
        if is_all {
            match refs::tip(there) {
                Tip::Both => {
                    let of = self.on();
                    let why = format!(
                        "There is a branch and a tag {on}: write refs/heads/{of} or refs/tags/{of}."
                    );
                    return Some(("ambiguous_ref", why));
                }
                Tip::Lost => {
                    let why = format!("{on} is there, and leads to no commit that can be read.");
                    return Some(("no_such_commit", why));
                }
                Tip::Neither => {
                    return Some(("no_such_ref", format!("There is no branch or tag {on}.")));
                }
                Tip::At(_, at)
                    if !at["oid"]
                        .as_str()
                        .is_some_and(|at| at.eq_ignore_ascii_case(&self.sha())) =>
                {
                    let now = at["oid"].as_str().unwrap_or_default();
                    return Some((
                        "head_moved",
                        format!("{on} is at {now} now, and not at {}.", self.sha()),
                    ));
                }
                Tip::At(..) => {}
            }
            let state = seen["file"]["state"].as_str();
            match state {
                None => {
                    return Some((
                        "no_such_workflow",
                        format!("There is no workflow {}.", whole(self.workflow.as_str())),
                    ));
                }
                Some(state) if state.starts_with("disabled") => {
                    return Some(("switched_off", "That workflow is switched off.".into()));
                }
                Some(_) => {}
            }
            if self.file(seen).is_none() {
                return Some((
                    "no_such_workflow",
                    "GitHub runs that one by itself, and it has no file.".into(),
                ));
            }
        }
        let Some(flows) = self.flows(seen) else {
            let why = "GitHub does not say which workflows that commit has. Try again later.";
            return is_all.then(|| ("github_error", why.into()));
        };
        let flow = match flows.found {
            Found::At(n) => &flows.all[n].1,
            // Nobody knows what it takes. GitHub refuses what does not fit.
            Found::Unread => return None,
            Found::Nowhere => {
                return Some((
                    "not_there",
                    "The commit does not have that workflow.".into(),
                ));
            }
        };
        let inputs = match inputs(flow) {
            None => return None,
            Some(None) => return Some((
                "not_by_hand",
                "That workflow does not start by hand: it has no workflow_dispatch at that commit."
                    .into(),
            )),
            Some(Some(inputs)) => inputs,
        };
        let is_known = |name: &str| inputs.iter().any(|one| one.name.eq_ignore_ascii_case(name));
        if let Some((name, _)) = self.given().find(|(name, _)| !is_known(name)) {
            let names: Vec<&str> = inputs.iter().map(|one| one.name.as_str()).collect();
            let why = format!(
                "The workflow has no input {}. It has: {}.",
                quoted(name, 60),
                quoted(&names.join(", "), 400)
            );
            return Some(("unknown_input", why));
        }
        let missing = inputs.iter().find(|one| {
            one.is_needed && one.default.is_none() && self.value(&inputs, &one.name).is_none()
        });
        missing.map(|one| {
            (
                "input_missing",
                format!("The workflow needs the input {}.", quoted(&one.name, 60)),
            )
        })
    }

    fn fits(&self) -> bool {
        self.fixed() <= LINE
    }

    fn line(&self, seen: &Value) -> String {
        let flows = self.flows(seen);
        let at = match &flows {
            Some(flows) => match flows.found {
                Found::At(n) => Some((flows, n)),
                _ => None,
            },
            None => None,
        };
        let kind = match refs::tip(&seen["r0"]) {
            // A whole name says it itself.
            Tip::At(Kind::Tag, _) if self.is_either() => "tag ",
            Tip::At(..) => "",
            _ if self.is_either() => {
                let spare = LINE.saturating_sub(self.fixed());
                EITHER[usize::from(spare < long(EITHER[0]) - long(EITHER[1]))]
            }
            _ => "",
        };
        let given = shown(self.workflow.as_str());
        let of_it = self.file(seen).map(shown);
        // The call can have its number, and a person reads the file.
        let file = of_it.filter(|file| long(file) <= long(&given).max(OF_AN_ID));
        let file = &file.unwrap_or(given);
        let start = self.start(file, kind);
        // The start of the call as it was counted, and as it is now.
        let of_kind = if self.is_either() { long(EITHER[1]) } else { 0 };
        let mut left = (LINE + of_kind).saturating_sub(self.fixed() + long(kind));
        // What the shortest words for the deploy leave of their room.
        let (to, has_others) = at
            .map(|(flows, n)| self.deploys(flows, n))
            .unwrap_or_default();
        let is_more = has_others || at.is_none_or(|(flows, n)| is_followed(seen, &flows.all[n]));
        let mut deploys = deploys(&to, is_more, OF_DEPLOYS + left);
        let is_merging = may_merge(seen);
        // The words about secrets give way then: what runs by default says more.
        if let Some(start) = deploys.strip_suffix(MORE[0]).filter(|_| is_merging) {
            deploys = format!("{start}{}", MORE[1]);
        }
        left = (left + OF_DEPLOYS).saturating_sub(long(&deploys));
        let given: Vec<_> = self
            .given()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        let with = list("with", &given, least(given.len()) + left);
        left = (left + least(given.len())).saturating_sub(long(&with));
        let known = at.and_then(|(flows, n)| inputs(&flows.all[n].1));
        let is_known = known.is_some();
        let inputs = known.flatten().unwrap_or_default();
        let is_left_out = |one: &Input| {
            !self
                .given()
                .any(|(name, _)| name.eq_ignore_ascii_case(&one.name))
        };
        let own = inputs.into_iter().filter(is_left_out);
        let own: Vec<_> = own
            .filter_map(|one| Some((one.name, one.default?)))
            .collect();
        let own = if is_known {
            list("by default", &own, OWN + left)
        } else {
            NO_DEFAULTS.into()
        };
        left = (left + OWN).saturating_sub(long(&own));
        let of_merges = long(MERGES[1]) + left;
        let merges = match is_merging {
            false => "",
            true => MERGES[usize::from(long(MERGES[0]) > of_merges)],
        };
        left = of_merges - long(merges);
        // The name gives way to all of that: the file is what runs.
        let name = at
            .map(|(flows, n)| name_of(flows.all[n].0, &flows.all[n].1))
            .filter(|name| name != file);
        let name = name
            .map(|name| quoted(&name, 60))
            .filter(|name| long(name) + 3 <= left);
        let which = match name {
            Some(name) => format!("{name} ({file})"),
            None => file.clone(),
        };
        format!(
            "GitHub: run workflow {}{with}{own}{deploys}{merges}",
            start.replacen(file, &which, 1)
        )
    }

    fn args(&self, _: &Value) -> Vec<String> {
        let mut args = argv([
            "workflow",
            "run",
            self.workflow.as_str(),
            "-R",
            self.repo.as_str(),
        ]);
        push_opt(&mut args, "--ref", self.r#ref.as_deref());
        for (name, value) in self.given() {
            args.extend(["-f".to_string(), format!("{name}={value}")]);
        }
        args
    }
}

/// A file's name that can't pass for the rest of the line.
fn shown(file: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    if file.chars().all(is_plain) {
        file.to_string()
    } else {
        whole(file)
    }
}

/// So much room has the file of a workflow that the call names by its number.
const OF_AN_ID: usize = 40;

/// `, by default 25 inputs`: room for that is always kept.
const OWN: usize = 23;

/// The same for those of the call.
fn least(many: usize) -> usize {
    if many == 0 {
        0
    } else {
        ", with 25 inputs".len()
    }
}

/// Where it deploys to, in at most so many letters: at least the start of one name, and
/// how many more there are. `is_more`: something else of it may publish too.
fn deploys(to: &[Option<String>], is_more: bool, most: usize) -> String {
    let named: Vec<&str> = to.iter().flatten().map(String::as_str).collect();
    if to.is_empty() {
        return MAY.into();
    }
    let tails = if is_more { MORE } else { [""; 2] };
    let short = tails[1];
    let rest = |shown: usize| match named.len() - shown {
        0 if named.len() == to.len() => String::new(),
        0 => " and more".into(),
        more => format!(" and {more} more"),
    };
    let with = |shown: usize, tail: &str| {
        let names: Vec<String> = named[..shown].iter().map(|name| quoted(name, 40)).collect();
        format!("{DEPLOYS} to {}{}{tail}", names.join(", "), rest(shown))
    };
    let Some(first) = named.first() else {
        let ways = tails.map(|tail| format!("{DEPLOYS}{tail}"));
        let mut ways = ways.into_iter();
        return ways
            .find(|way| long(way) <= most)
            .unwrap_or_else(|| format!("{DEPLOYS}{short}"));
    };
    let all = tails.iter().map(|tail| with(named.len(), tail));
    let fewer = (1..named.len()).rev().map(|shown| with(shown, short));
    let mut ways = all.chain(fewer);
    ways.find(|way| long(way) <= most).unwrap_or_else(|| {
        let around = long(DEPLOYS) + long(" to ") + long(&rest(1)) + long(short);
        let name = quoted(first, most.saturating_sub(around));
        format!("{DEPLOYS} to {name}{}{short}", rest(1))
    })
}

impl Request {
    /// Nobody knows which of the two it is, unless the call says so.
    fn is_either(&self) -> bool {
        matches!(refs::names(self.on()), [Some(_), Some(_)])
    }

    fn start(&self, file: &str, kind: &str) -> String {
        format!(
            "{file} in {}, on {kind}{}, at {}",
            whole(self.repo.as_str()),
            whole(self.on()),
            short(&self.sha())
        )
    }

    /// All that is said whatever GitHub says.
    fn fixed(&self) -> usize {
        let many = self.given().count().min(MANY);
        let given = shown(self.workflow.as_str());
        let is_file = given.contains(".yml") || given.contains(".yaml");
        let more = if is_file {
            0
        } else {
            OF_AN_ID.saturating_sub(long(&given))
        };
        long("GitHub: run workflow ")
            + more
            + long(&self.start(&given, if self.is_either() { EITHER[1] } else { "" }))
            + least(many)
            + OWN
            + OF_DEPLOYS
            + long(MERGES[1])
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::merging::around::tests::commit;
    use super::super::known;
    use super::*;

    const SHA: &str = "9f2c1ab000000000000000000000000000000000";

    fn call(more: Value) -> Request {
        let mut call = json!({ "repo": "acme/shop", "workflow": "release.yml", "ref": "main", "head_sha": SHA });
        let more = more.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(more);
        serde_json::from_value(call).unwrap()
    }

    /// All that GitHub says, and nothing is wrong.
    fn seen(flows: &[(&str, &str)]) -> Value {
        let mut seen = known(commit(SHA, flows));
        seen["r0"]["default"] = seen["r0"]["at"].clone();
        seen["r0"]["branch"] = json!({ "target": { "oid": SHA } });
        seen["r0"]["pulls"] = json!({ "associatedPullRequests": { "totalCount": 0, "nodes": [] } });
        seen["file"] = json!({ "path": ".github/workflows/release.yml", "state": "active" });
        seen
    }

    const RELEASE: &str = "name: Release
on:
  workflow_dispatch:
    inputs:
      version: { required: true }
      environment: { default: production }
      dry_run: { type: boolean, default: false }
      note: {}
jobs: { a: { environment: \"${{ inputs.environment }}\" } }";

    #[test]
    fn what_runs_is_said_whole() {
        let told = |more: Value, flow: &str| call(more).line(&seen(&[("release.yml", flow)]));
        let start = "GitHub: run workflow \"Release\" (release.yml) in \"acme/shop\", on \"main\", at \"9f2c1ab000000000\"";
        let given = json!({ "inputs": { "version": "2.4.0" } });
        assert_eq!(
            told(given, RELEASE),
            format!(
                "{start}, with version=\"2.4.0\", by default environment=\"production\", dry_run=\"false\", which deploys to \"production\""
            )
        );
        // What the call says goes before what the file says.
        let given =
            json!({ "inputs": { "version": "2", "environment": "staging", "dry_run": "true" } });
        assert_eq!(
            told(given, RELEASE),
            format!(
                "{start}, with dry_run=\"true\", environment=\"staging\", version=\"2\", which deploys to \"staging\""
            )
        );
        let plain = "name: Release\non: workflow_dispatch\njobs: { a: { runs-on: x } }";
        assert_eq!(told(json!({}), plain), format!("{start}{MAY}"));
        // On a tag, and with nothing known.
        let mut on_tag = seen(&[("release.yml", plain)]);
        on_tag["r0"]["branch"] = Value::Null;
        on_tag["r0"]["tag"] = json!({ "target": { "oid": SHA } });
        assert!(
            call(json!({}))
                .line(&on_tag)
                .contains(", on tag \"main\", at")
        );
        assert_eq!(
            call(json!({})).line(&Value::Null),
            format!(
                "GitHub: run workflow release.yml in \"acme/shop\", on branch or tag \"main\", at \"9f2c1ab000000000\", defaults unknown{MAY}{}",
                MERGES[0]
            )
        );
        // The workflows of that commit alone, which were looked at before.
        let before = known(commit(SHA, &[("release.yml", RELEASE)]));
        let line = call(json!({ "inputs": { "version": "2.4.0" } })).line(&before);
        assert!(
            line.contains("by default environment=\"production\""),
            "{line}"
        );
        // By its number the file is said, and an odd name can't pass for the rest.
        let by_id = call(json!({ "workflow": "123" })).line(&seen(&[("release.yml", plain)]));
        assert!(
            by_id.contains("workflow \"Release\" (release.yml) in"),
            "{by_id}"
        );
        let odd = call(json!({ "workflow": "a\",on.yml" })).line(&Value::Null);
        assert!(odd.contains("workflow \"a\\\",on.yml\" in"), "{odd}");
    }

    /// GitHub merges once its last check is there, and this can be the one.
    #[test]
    fn what_auto_merge_waits_for_is_said() {
        let flow = "name: Release\non: workflow_dispatch\njobs: { a: { environment: live } }";
        let line = |pulls: Value, on: usize| {
            let mut seen = seen(&[("release.yml", flow)]);
            seen["r0"]["pulls"]["associatedPullRequests"] = pulls;
            call(json!({ "ref": "b".repeat(on) })).line(&seen)
        };
        let auto = json!({ "enabledAt": "x" });
        let of = |state: &str, auto: &Value| json!({ "state": state, "autoMergeRequest": auto });
        let off = of("OPEN", &Value::Null);
        for (pulls, wants) in [
            (json!({ "totalCount": 1, "nodes": [off] }), false),
            (
                json!({ "totalCount": 2, "nodes": [off, of("OPEN", &auto)] }),
                true,
            ),
            (
                json!({ "totalCount": 1, "nodes": [of("MERGED", &auto)] }),
                false,
            ),
            // GitHub does not say.
            (json!({ "totalCount": 2, "nodes": [off] }), true),
            (
                json!({ "totalCount": 1, "nodes": [{ "state": "OPEN" }] }),
                true,
            ),
            (Value::Null, true),
        ] {
            let said = line(pulls.clone(), 4);
            let end = if wants { MERGES[0] } else { "" };
            let end = format!(", which deploys to \"live\"{end}");
            assert!(said.ends_with(&end), "{pulls}: {said}");
        }
        // In fewer words, and never left out.
        for on in 1..120 {
            let said = line(Value::Null, on);
            if call(json!({ "ref": "b".repeat(on) })).fits() {
                assert!(MERGES.iter().any(|end| said.ends_with(end)), "{said}");
                assert!(long(&said) <= LINE, "{said}");
            }
        }
    }

    #[test]
    fn where_it_deploys_to_is_followed_to_the_input() {
        let of = |job: &str, more: Value| {
            let flow = format!(
                "name: Release\non: {{ workflow_dispatch: {{ inputs: {{ stage: {{ default: live }}, none: {{}} }} }} }}\njobs: {{ a: {{ {job} }}, b: {{ runs-on: x }} }}"
            );
            let called = "on: workflow_call\njobs: { a: { environment: live } }";
            let line = call(more).line(&seen(&[("release.yml", &flow), ("deploy.yml", called)]));
            line.split_once(", which ").unwrap().1.to_string()
        };
        for (job, says) in [
            ("environment: live", "deploys to \"live\""),
            ("environment: { name: live, url: x }", "deploys to \"live\""),
            (
                "environment: \"${{ inputs.stage }}\"",
                "deploys to \"live\"",
            ),
            (
                "environment: \"${{ github.event.inputs.stage }}\"",
                "deploys to \"live\"",
            ),
            // Only the run knows.
            ("environment: \"${{ inputs.stage || 'x' }}\"", "deploys"),
            ("environment: \"${{ inputs.none }}\"", "deploys"),
            ("uses: ./.github/workflows/deploy.yml", "deploys"),
            ("uses: $/.github/workflows/deploy.yml", "deploys"),
            // Beside its own, what a file that it calls has.
            (
                "environment: live }, c: { uses: ./.github/workflows/deploy.yml",
                "deploys to \"live\" and more",
            ),
            (
                "environment: live }, c: { uses: acme/ci/.github/workflows/x.yml@v1",
                "deploys to \"live\" and more",
            ),
            // There for a look, or none at all.
            ("environment: pr-preview", &MAY[8..]),
            ("runs-on: x", &MAY[8..]),
        ] {
            let more = if says.starts_with("deploys") {
                MORE[0]
            } else {
                ""
            };
            assert_eq!(of(job, json!({})), format!("{says}{more}"), "{job}");
        }
        let to = of(
            "environment: \"${{ inputs.stage }}\"",
            json!({ "inputs": { "stage": "next" } }),
        );
        assert_eq!(to, format!("deploys to \"next\"{}", MORE[0]));
        let none = of(
            "environment: \"${{ inputs.stage }}\"",
            json!({ "inputs": { "stage": "" } }),
        );
        assert_eq!(none, MAY[8..]);
    }

    /// An environment says nothing about what has none.
    #[test]
    fn what_else_of_it_may_publish_is_said() {
        let of = |jobs: &str, others: &[(&str, &str)]| {
            let flow = format!("name: Release\non: workflow_dispatch\njobs: {{ {jobs} }}");
            let seen = seen(&[&[("release.yml", flow.as_str())][..], others].concat());
            let line = call(json!({})).line(&seen);
            line.split_once(", which ").unwrap().1.to_string()
        };
        let (live, more) = ("a: { environment: live }", MORE[0]);
        assert_eq!(of(live, &[]), "deploys to \"live\"");
        for beside in [
            "b: { runs-on: x }",
            "b: { environment: preview }",
            "b: { environment: '' }",
        ] {
            assert_eq!(
                of(&format!("{live}, {beside}"), &[]),
                format!("deploys to \"live\"{more}"),
                "{beside}"
            );
        }
        // One that follows it, or that nobody can read.
        let after = "on: { workflow_run: { workflows: [Release] } }";
        for other in [after, "on: 7"] {
            assert_eq!(
                of(live, &[("z.yml", other)]),
                format!("deploys to \"live\"{more}"),
                "{other}"
            );
        }
        assert_eq!(of(live, &[("z.yml", "on: push")]), "deploys to \"live\"");
        // It has a name, and does not go by its path.
        let by_path = "on: { workflow_run: { workflows: [.github/workflows/release.yml] } }";
        assert_eq!(of(live, &[("z.yml", by_path)]), "deploys to \"live\"");
        // A file that it calls, and that nobody can read.
        let calls = format!("{live}, b: {{ uses: ./.github/workflows/z.yml }}");
        assert_eq!(
            of(&calls, &[("z.yml", "on: 7")]),
            format!("deploys to \"live\" and more{more}")
        );
        // Nobody looked at the default branch.
        let mut seen = seen(&[("release.yml", RELEASE)]);
        seen["r0"]["default"] = Value::Null;
        let line = call(json!({})).line(&seen);
        assert!(
            line.ends_with(&format!("deploys to \"production\"{more}")),
            "{line}"
        );
    }

    #[test]
    fn what_follows_one_without_a_name_is_said() {
        let flow = "on: workflow_dispatch\njobs: { a: { environment: live } }";
        for (after, more) in [
            (".github/workflows/release.yml", MORE[0]),
            ("release.yml", MORE[0]),
            (".github/workflows/other.yml", ""),
        ] {
            let other = format!("on: {{ workflow_run: {{ workflows: [{after}] }} }}");
            let seen = seen(&[("release.yml", flow), ("z.yml", other.as_str())]);
            let line = call(json!({})).line(&seen);
            let wants = format!(", which deploys to \"live\"{more}");
            assert!(line.ends_with(&wants), "{after}: {line}");
        }
    }

    /// By a pattern, and by each name that it has.
    #[test]
    fn what_follows_by_a_pattern_or_another_name_is_said() {
        let is_followed = |name: &str, there: &str, of: &str| {
            let flow = |name: &str| {
                format!(
                    "name: {name}\non: workflow_dispatch\njobs: {{ a: {{ environment: live }} }}"
                )
            };
            let after = format!("on: {{ workflow_run: {{ workflows: {of} }} }}");
            let (here, there) = (flow(name), flow(there));
            let mut seen = seen(&[("release.yml", here.as_str())]);
            let flows = [("release.yml", there.as_str()), ("z.yml", after.as_str())];
            seen["r0"]["default"] = commit("d", &flows);
            call(json!({})).line(&seen).ends_with(MORE[0])
        };
        for (name, of, wants) in [
            ("Build", "'*'", true),
            ("Build", "'Build*'", true),
            ("Docs", "'Build*'", false),
            ("Build", "['*', '!Docs']", true),
            ("Docs", "['*', '!Docs']", false),
            ("Build + Test", "'Build \\+ Test'", true),
        ] {
            assert_eq!(is_followed(name, name, of), wants, "{name} {of}");
        }
        for (of, wants) in [("[Build]", true), ("[Old]", true), ("[Docs]", false)] {
            assert_eq!(is_followed("Build", "Old", of), wants, "{of}");
        }
    }

    #[test]
    fn a_number_is_the_name_of_an_environment_too() {
        for environment in ["2024", "{ name: 2024 }"] {
            let flow = format!(
                "name: Release\non: workflow_dispatch\njobs: {{ a: {{ environment: {environment} }} }}"
            );
            let line = call(json!({})).line(&seen(&[("release.yml", flow.as_str())]));
            assert!(line.ends_with(", which deploys to \"2024\""), "{line}");
        }
    }

    #[test]
    fn the_name_of_an_environment_is_never_left_out() {
        let names = |all: &[&str]| -> Vec<Option<String>> {
            all.iter().map(|n| Some(n.to_string())).collect()
        };
        let long_one = "e".repeat(41);
        for to in [
            names(&[&long_one]),
            names(&[&long_one, "live"]),
            [names(&[&long_one]), vec![None]].concat(),
        ] {
            for is_more in [false, true] {
                for most in OF_DEPLOYS..256 {
                    let said = deploys(&to, is_more, most);
                    assert!(long(&said) <= most, "{most}: {said}");
                    assert!(said.contains(" to \"eeeeeeeee"), "{said}");
                    assert_eq!(said.contains(MORE[1]), is_more, "{said}");
                    assert_eq!(
                        said.contains(" and more")
                            || said.contains(" and 1 more")
                            || said.contains("live"),
                        to.len() > 1,
                        "{said}"
                    );
                }
            }
        }
        assert_eq!(
            [OF_DEPLOYS, 100].map(|most| deploys(&[None], true, most)),
            [MORE[1], MORE[0]].map(|more| format!("{DEPLOYS}{more}"))
        );
        assert!(OF_DEPLOYS >= long(MAY) && OWN >= long(NO_DEFAULTS));
    }

    #[test]
    fn what_github_would_not_take_is_refused_before() {
        let code = |call: &Request, seen: &Value| call.problem(seen, true).map(|(code, _)| code);
        let good = seen(&[("release.yml", RELEASE)]);
        let version = json!({ "inputs": { "version": "2.4.0" } });
        assert_eq!(code(&call(version.clone()), &good), None);
        assert_eq!(code(&call(json!({})), &good), Some("input_missing"));
        let odd = json!({ "inputs": { "version": "2", "stage": "x" } });
        assert_eq!(code(&call(odd.clone()), &good), Some("unknown_input"));
        for (at, value, wants) in [
            ("/r0/branch", Value::Null, "no_such_ref"),
            ("/r0/branch/target/oid", json!("a".repeat(40)), "head_moved"),
            ("/file", Value::Null, "no_such_workflow"),
            ("/file/state", json!("disabled_manually"), "switched_off"),
            ("/file/path", json!("dynamic/pages/x"), ""),
            ("/r0/at", Value::Null, "github_error"),
        ] {
            let mut seen = good.clone();
            *seen.pointer_mut(at).unwrap() = value;
            let wants = Some(wants).filter(|wants| !wants.is_empty());
            assert_eq!(code(&call(version.clone()), &seen), wants, "{at}");
        }
        let mut both = good.clone();
        both["r0"]["tag"] = json!({ "target": { "target": { "oid": SHA } } });
        assert_eq!(code(&call(version.clone()), &both), Some("ambiguous_ref"));
        let mut lost = good.clone();
        lost["r0"]["branch"] = json!({ "id": "B", "target": {} });
        assert_eq!(code(&call(version.clone()), &lost), Some("no_such_commit"));
        for (flow, wants) in [
            ("on: push\njobs: {}", Some("not_by_hand")),
            // Nobody knows what it takes.
            ("on: 7", None),
            (
                "on: { workflow_dispatch: { inputs: [version] } }\njobs: {}",
                None,
            ),
            (
                "on: { workflow_dispatch: { inputs: } }\njobs: {}",
                Some("unknown_input"),
            ),
        ] {
            let seen = seen(&[("release.yml", flow)]);
            assert_eq!(code(&call(version.clone()), &seen), wants, "{flow}");
        }
        assert_eq!(
            code(&call(version), &seen(&[("ci.yml", RELEASE)])),
            Some("not_there")
        );
        // By the workflows of that commit alone, before anybody is asked.
        let before = known(commit(SHA, &[("release.yml", RELEASE)]));
        let early =
            |more: Value, seen: &Value| call(more).problem(seen, false).map(|(code, _)| code);
        assert_eq!(early(odd, &before), Some("unknown_input"));
        assert_eq!(early(json!({}), &before), Some("input_missing"));
        assert_eq!(early(json!({}), &Value::Null), None);
    }

    #[test]
    fn it_needs_a_branch_and_its_commit() {
        let code = |more: Value| call(more).lacks().map(|(code, _)| code);
        assert_eq!(code(json!({})), None);
        let twice = json!({ "inputs": { "env": "staging", "ENV": "live" } });
        assert_eq!(code(twice), Some("input_twice"));
        assert_eq!(code(json!({ "ref": null })), Some("no_ref"));
        assert_eq!(code(json!({ "ref": " " })), Some("no_ref"));
        assert_eq!(code(json!({ "head_sha": null })), Some("no_commit"));
        assert_eq!(code(json!({ "head_sha": &SHA[..12] })), Some("no_commit"));
    }

    /// Whatever GitHub says, a line that fits by the call fits.
    #[test]
    fn the_line_has_room_for_all_that_decides() {
        let many: Vec<String> = (0..25)
            .map(|n| format!("      input_{n}: {{ default: \"{}\" }}", "d".repeat(n * 4)))
            .collect();
        let flow = |name: &str| {
            format!(
                "name: {name}\non:\n  workflow_dispatch:\n    inputs:\n{}\njobs: {{ a: {{ environment: {} }}, b: {{ environment: live }} }}",
                many.join("\n"),
                "e".repeat(60)
            )
        };
        for name in [
            "Release",
            "A very long name of a workflow that says all that it does",
        ] {
            let flow = flow(name);
            for (length, given) in
                (1..160).flat_map(|length| [0, 1, 24].map(|given| (length, given)))
            {
                let inputs: BTreeMap<_, _> = (0..given)
                    .map(|n| (format!("input_{n}"), "v".repeat(30)))
                    .collect();
                let one = call(
                    json!({ "repo": format!("a/{}", "r".repeat(length.min(100))), "ref": "b".repeat(length), "inputs": inputs }),
                );
                for seen in [seen(&[("release.yml", &flow)]), Value::Null] {
                    let line = one.line(&seen);
                    if !one.fits() {
                        continue;
                    }
                    assert!(line.chars().count() <= LINE, "{length} {given}: {line}");
                    assert!(
                        line.contains(&whole(one.on())) && line.contains(&short(SHA)),
                        "{line}"
                    );
                    assert!(
                        line.contains("release.yml") && line.contains(", which "),
                        "{line}"
                    );
                    assert_eq!(line.contains(", with "), given > 0, "{line}");
                }
            }
        }
        // The name gives way first, and the file stays.
        let long = call(json!({ "ref": "b".repeat(60), "inputs": { "input_1": "v".repeat(30) } }));
        let mut seen = seen(&[("release.yml", &flow("Release of all"))]);
        seen["r0"]["pulls"] = Value::Null;
        let line = long.line(&seen);
        assert!(
            long.fits()
                && line.contains("run workflow release.yml in")
                && line.contains(", by default 24 inputs, ")
                && line.ends_with(MERGES[1]),
            "{line}"
        );
    }
}
