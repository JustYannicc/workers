//! What the checks of a commit say about merging it.

use serde_json::{Value, json};

use super::super::super::line::quoted;
use super::around::{Listening, Wanted};
use crate::config::Config;
use crate::reads::gh::graphql;
use crate::repo::Repo;

/// GitHub Actions on github.com, by its number: a name can be anybody's.
const ACTIONS: u64 = 15368;

/// What is asked of each check, and of each suite of them.
const CHECKS: &str = "{ totalCount pageInfo { endCursor } nodes {
            __typename
            ... on CheckRun {
              name status conclusion startedAt isRequired(pullRequestNumber: $number)
              checkSuite { id app { databaseId } branch { name } workflowRun { runNumber event file { path } workflow { databaseId } } }
            }
            ... on StatusContext { context state isRequired(pullRequestNumber: $number) }
          } }";
const SUITES: &str = "{ totalCount pageInfo { endCursor } nodes { id status conclusion app { databaseId } branch { name } workflowRun { event file { path } } checkRuns { totalCount } } }";
/// As many of each are looked at. A person decides about a commit with more.
const MOST: usize = 500;

/// What is asked about the newest commit of a pull request.
pub(super) fn of_commit() -> String {
    format!(
        "
          oid
          statusCheckRollup {{ contexts(first: 100) {CHECKS} }}
          checkSuites(first: 100) {SUITES}
       "
    )
}

/// Its suites alone.
pub(super) fn of_suites() -> String {
    format!("checkSuites(first: 100) {SUITES}")
}

/// Where the two lists are in a commit, and what asks for more of each.
fn lists() -> [(&'static str, String); 2] {
    [
        (
            "/statusCheckRollup/contexts",
            format!("statusCheckRollup {{ contexts(first: 100, after: $after) {CHECKS} }}"),
        ),
        (
            "/checkSuites",
            format!("checkSuites(first: 100, after: $after) {SUITES}"),
        ),
    ]
}

fn next_page(list: &str) -> String {
    // GitHub refuses a variable that nothing uses.
    let number = if list.contains("$number") {
        "$number: Int!, "
    } else {
        ""
    };
    format!(
        "query($owner: String!, $name: String!, {number}$commit: GitObjectID!, $after: String!) {{
  r0: repository(owner: $owner, name: $name) {{
    object(oid: $commit) {{ ... on Commit {{ {list} }} }}
  }}
}}"
    )
}

pub(super) fn documents() -> Vec<(&'static str, String)> {
    let [(_, checks), (_, suites)] = lists();
    vec![
        ("merging, more checks", next_page(&checks)),
        ("merging, more suites", next_page(&suites)),
    ]
}

/// Adds the further pages to both lists of a commit. What does not come leaves
/// its list a part, and a person decides.
pub(super) async fn read_on(cfg: &Config, to: &Repo, number: u64, commit: &mut Value) {
    let Some(oid) = commit["oid"].as_str().map(str::to_string) else {
        return;
    };
    let (host, owner, name) = to.parts();
    for (at, list) in lists() {
        let query = next_page(&list);
        while let Some(after) = commit.pointer(at).and_then(goes_on) {
            let mut vars = json!({ "owner": owner, "name": name, "commit": oid, "after": after });
            if query.contains("$number") {
                vars["number"] = json!(number);
            }
            let Ok(found) = graphql(cfg, host, &query, vars).await else {
                break;
            };
            let next = found.data["r0"]["object"].pointer(at);
            let has_more = match (commit.pointer_mut(at), next) {
                (Some(list), Some(next)) => append(list, next),
                _ => false,
            };
            if !has_more {
                break;
            }
        }
    }
}

/// Where the next page of a list begins, when there is one to be read.
fn goes_on(list: &Value) -> Option<String> {
    let told = list["nodes"].as_array()?.len();
    let total = usize::try_from(list["totalCount"].as_u64()?).ok()?;
    let after = list["pageInfo"]["endCursor"].as_str()?;
    (told > 0 && told < total && total <= MOST).then(|| after.to_string())
}

/// Whether something came. The newest count is the one that has to be met.
fn append(list: &mut Value, next: &Value) -> bool {
    let Some(new) = next["nodes"].as_array().filter(|new| !new.is_empty()) else {
        return false;
    };
    if let Some(nodes) = list["nodes"].as_array_mut() {
        nodes.extend(new.iter().cloned());
    }
    for field in ["totalCount", "pageInfo"] {
        list[field] = next[field].clone();
    }
    true
}

/// Why nothing is merged without a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Stop {
    /// It may pass by itself: something has not finished.
    Later(String),
    /// A person decides.
    Asks(String),
    /// The same, for a run that is not there: just after a push it may come.
    Missing(String),
}

impl Stop {
    pub(super) fn why(&self) -> &str {
        match self {
            Self::Later(why) | Self::Asks(why) | Self::Missing(why) => why,
        }
    }
}

fn asks<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Asks(why.into()))
}

/// All of a list, or nothing when GitHub gave a part of it.
fn all(list: &Value) -> Option<&[Value]> {
    let nodes = list["nodes"].as_array()?;
    (list["totalCount"] == nodes.len()).then_some(nodes)
}

/// Whose checks count for it: those of a run for its own branch. Another pull
/// request can have the same commit, and what passed for that one says nothing
/// here. What failed there does.
#[derive(Debug, Clone, Copy)]
pub(super) struct Whose<'a> {
    pub branch: &'a Value,
    /// The branch never had another pull request, and this one always went where
    /// it goes now.
    pub is_only: bool,
}

impl Whose<'_> {
    fn has(&self, check: &Value) -> bool {
        self.branch.is_string() && check["checkSuite"]["branch"]["name"] == *self.branch
    }
}

/// By hand anybody starts one, on whatever branch.
const BY_HAND: &str = "workflow_dispatch";

/// The file and the event of a run.
fn of_run(run: &Value) -> Option<(&str, &str)> {
    let file = run["file"]["path"]
        .as_str()?
        .strip_prefix(".github/workflows/")?;
    Some((file, run["event"].as_str()?))
}

/// Whether it is one of GitHub Actions for the branch of the pull request.
fn is_ours(suite: &Value, whose: Whose) -> bool {
    suite["app"]["databaseId"] == ACTIONS
        && whose.branch.is_string()
        && suite["branch"]["name"] == *whose.branch
}

/// The workflows of which each run was skipped as a whole, by an `if:` of their own.
pub(super) fn skipped(commit: &Value, whose: Whose, listening: &Listening) -> Vec<String> {
    let suites = all(&commit["checkSuites"]).unwrap_or_default();
    let is_skipped = |file: &&String| {
        let is_it = |suite: &&Value| {
            let of = of_run(&suite["workflowRun"]);
            is_ours(suite, whose)
                && of
                    .is_some_and(|(of, event)| of == file.as_str() && listening.is_run(file, event))
        };
        let mut its = suites.iter().filter(is_it).peekable();
        its.peek().is_some() && its.all(|suite| suite["conclusion"] == "SKIPPED")
    };
    listening.files.keys().filter(is_skipped).cloned().collect()
}

/// Which check that has to be there is not, nor is it still going.
fn missing(commit: &Value, whose: Whose, wanted: Wanted) -> Option<String> {
    let is_bare = commit.get("statusCheckRollup") == Some(&Value::Null);
    let listening = match wanted {
        Wanted::These(listening) => listening,
        Wanted::Nothing => return None,
        // Said below, once nothing is going any more.
        Wanted::One => return None,
        Wanted::Unknown if is_bare => {
            return Some("no check ran on its newest commit, and GitHub does not say which workflows listen to it".into());
        }
        Wanted::Unknown => {
            return Some("GitHub does not say which workflows listen to its newest commit".into());
        }
    };
    let suites = all(&commit["checkSuites"]).unwrap_or_default();
    let ran = |file: &&String| {
        suites.iter().any(|suite| {
            let of = of_run(&suite["workflowRun"]);
            is_ours(suite, whose)
                && of
                    .is_some_and(|(of, event)| of == file.as_str() && listening.is_run(file, event))
        })
    };
    let file = quoted(listening.each.keys().find(|file| !ran(file))?, 60);
    Some(match is_bare {
        true => format!(
            "no check ran on its newest commit, and {file} listens to it, or nobody can tell"
        ),
        false => format!(
            "{file} has no run of its newest commit for its branch, though it listens to it, or nobody can tell"
        ),
    })
}

/// Every check finished and green, and each there that has to be.
pub(super) fn judge(commit: &Value, whose: Whose, wanted: Wanted) -> Result<(), Stop> {
    let checks = match commit.get("statusCheckRollup") {
        Some(Value::Null) => Some(&[][..]),
        Some(rollup) => all(&rollup["contexts"]),
        None => None,
    };
    let suites = all(&commit["checkSuites"]);
    let (Some(checks), Some(suites)) = (checks, suites) else {
        return asks("it has more checks than can be looked at, or GitHub does not say");
    };
    // What failed is said before what is still going.
    let mut later = Ok(());
    for stop in checks.iter().map(|check| one(check, checks, whose)) {
        match stop {
            Err(Stop::Later(_)) if later.is_ok() => later = stop,
            Err(Stop::Asks(_)) => return stop,
            _ => {}
        }
    }
    for suite in suites {
        match of_actions(suite, checks) {
            stop @ Err(Stop::Later(_)) if later.is_ok() => later = stop,
            stop @ Err(Stop::Asks(_)) => return stop,
            _ => {}
        }
    }
    match (later, missing(commit, whose, wanted)) {
        (Err(Stop::Later(why)), Some(missing)) => {
            return Err(Stop::Later(format!("{why}, and {missing}")));
        }
        (Ok(()), Some(missing)) => return Err(Stop::Missing(missing)),
        (later, None) => later?,
        (Err(stop), Some(_)) => return Err(stop),
    }
    let is_one = |check: &Value| {
        let suite = &check["checkSuite"];
        let run = &suite["workflowRun"];
        let is_wanted = match wanted {
            Wanted::These(listening) => {
                of_run(run).is_some_and(|(file, event)| listening.counts(file, event))
            }
            _ => run["event"] != BY_HAND,
        };
        check["conclusion"] == "SUCCESS"
            && suite["app"]["databaseId"] == ACTIONS
            && whose.has(check)
            && is_wanted
    };
    if matches!(wanted, Wanted::Nothing) || checks.iter().any(is_one) {
        return Ok(());
    }
    match commit["statusCheckRollup"] {
        Value::Null => asks("no check ran on its newest commit, and something may listen to it"),
        _ => asks("no check of GitHub Actions passed for its branch, by what is pushed there"),
    }
}

/// Whether all that is still going is something that the branch requires, and nothing
/// is missing. GitHub's auto-merge waits for that alone, and merges past everything
/// else.
pub(super) fn waits_for_required(commit: &Value, whose: Whose, wanted: Wanted) -> bool {
    if missing(commit, whose, wanted).is_some() {
        return false;
    }
    let checks = all(&commit["statusCheckRollup"]["contexts"]);
    let (Some(checks), Some(suites)) = (checks, all(&commit["checkSuites"])) else {
        return false;
    };
    let nobody = Whose {
        branch: &Value::Null,
        is_only: false,
    };
    let is_going = |check: &&Value| matches!(one(check, checks, nobody), Err(Stop::Later(_)));
    let mut going = checks.iter().filter(is_going).peekable();
    let is_seen = |suite: &Value| {
        let is_open = matches!(of_actions(suite, checks), Err(Stop::Later(_)));
        !is_open
            || suite["checkRuns"]["totalCount"]
                .as_u64()
                .is_some_and(|all| all > 0)
    };
    going.peek().is_some()
        && going.all(|check| check["isRequired"] == true)
        && suites.iter().all(is_seen)
}

/// The rule for one check, and for nothing else.
fn one(check: &Value, all: &[Value], whose: Whose) -> Result<(), Stop> {
    let (name, state) = match check["__typename"].as_str() {
        Some("CheckRun") if check["status"] == "COMPLETED" => ("name", "conclusion"),
        Some("CheckRun") => ("name", "status"),
        Some("StatusContext") => ("context", "state"),
        _ => return asks("GitHub does not say what one of its checks is"),
    };
    let name = quoted(check[name].as_str().unwrap_or("?"), 50);
    let state = check[state].as_str().unwrap_or("?");
    match state {
        "SUCCESS" => Ok(()),
        "SKIPPED" | "NEUTRAL" if check["isRequired"] == false => Ok(()),
        "SKIPPED" | "NEUTRAL" => asks(format!(
            "the check {name} is required and ended as {state}, or GitHub does not say"
        )),
        "CANCELLED" if is_replaced(check, all, whose) => Ok(()),
        "QUEUED" | "IN_PROGRESS" | "PENDING" | "REQUESTED" | "WAITING" | "EXPECTED" => {
            Err(Stop::Later(format!("the check {name} has not finished")))
        }
        _ => asks(format!("the check {name} ended as {}", quoted(state, 30))),
    }
}

/// What a check has to share with one that replaced it, and when it was: the
/// number of its run, which GitHub counts up for each one of the workflow.
/// Runs of the same second are not told apart by their time.
fn run_of(check: &Value) -> Option<([&Value; 5], u64, chrono::DateTime<chrono::FixedOffset>)> {
    let suite = &check["checkSuite"];
    let run = &suite["workflowRun"];
    let same = [
        &check["name"],
        &suite["app"]["databaseId"],
        &run["event"],
        &run["file"]["path"],
        &run["workflow"]["databaseId"],
    ];
    if same.iter().any(|told| told.is_null()) {
        return None;
    }
    let began = chrono::DateTime::parse_from_rfc3339(check["startedAt"].as_str()?).ok()?;
    Some((same, run["runNumber"].as_u64()?, began))
}

/// Cancelled for a newer run of the same workflow, by the same kind of event,
/// where the same check passed, both for the branch of this pull request alone. An
/// older run that was started again and
/// cancelled once more is the newer one by the time of its check.
fn is_replaced(check: &Value, all: &[Value], whose: Whose) -> bool {
    let Some((same, number, began)) = run_of(check) else {
        return false;
    };
    let green = all
        .iter()
        .filter(|other| other["status"] == "COMPLETED" && other["conclusion"] == "SUCCESS");
    let mut others = green.filter(|other| whose.has(other)).filter_map(run_of);
    whose.is_only
        && whose.has(check)
        && others.any(|(is, later, at)| is == same && later > number && at >= began)
}

/// A run without a check to show is seen here alone: one that has not begun, and
/// one whose workflow can't be read. What other apps leave open for ever says
/// nothing.
fn of_actions(suite: &Value, checks: &[Value]) -> Result<(), Stop> {
    match suite["app"]["databaseId"].as_u64() {
        Some(ACTIONS) => {}
        Some(_) => return Ok(()),
        None => return asks("GitHub does not say whose checks some of them are"),
    }
    if suite["status"] != "COMPLETED" {
        return Err(Stop::Later("a workflow has not finished".into()));
    }
    match suite["conclusion"].as_str() {
        Some("SUCCESS" | "SKIPPED" | "NEUTRAL") => Ok(()),
        // Its cancelled check counts by itself.
        Some("CANCELLED") if checks.iter().any(|check| is_cancelled_in(check, suite)) => Ok(()),
        ended => asks(format!(
            "a workflow ended as {}",
            quoted(ended.unwrap_or("?"), 30)
        )),
    }
}

fn is_cancelled_in(check: &Value, suite: &Value) -> bool {
    check["conclusion"] == "CANCELLED"
        && suite["id"].is_string()
        && check["checkSuite"]["id"] == suite["id"]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_goes_on_until_it_is_whole() {
        let list = |told: usize, total: u64, after: Value| json!({ "totalCount": total, "pageInfo": { "endCursor": after }, "nodes": vec![json!({}); told] });
        let next = |told, total| goes_on(&list(told, total, json!("c")));
        assert_eq!(next(100, 167), Some("c".to_string()));
        assert_eq!(next(400, 500), Some("c".to_string()));
        assert_eq!(next(167, 167), None);
        assert_eq!(next(100, 501), None);
        assert_eq!(next(0, 5), None);
        assert_eq!(goes_on(&list(1, 2, Value::Null)), None);
        assert_eq!(goes_on(&Value::Null), None);
        let mut whole = list(100, 160, json!("c"));
        assert!(append(&mut whole, &list(61, 161, json!("d"))));
        assert_eq!(
            (goes_on(&whole), all(&whole).map(<[Value]>::len)),
            (None, Some(161))
        );
        assert!(
            !append(&mut whole, &list(0, 200, json!("e"))) && !append(&mut whole, &Value::Null)
        );
        assert_eq!(whole["totalCount"], 161);
    }
}
