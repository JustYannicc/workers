//! What the checks of a commit say about merging it.

use serde_json::Value;

use super::super::super::line::quoted;

/// GitHub Actions on github.com, by its number: a name can be anybody's.
const ACTIONS: u64 = 15368;

/// What is asked about the newest commit of a pull request.
pub(super) const OF_COMMIT: &str = "
          oid
          statusCheckRollup { contexts(first: 100) { totalCount nodes {
            __typename
            ... on CheckRun {
              name status conclusion startedAt isRequired(pullRequestNumber: $number)
              checkSuite { id app { databaseId } branch { name } workflowRun { runNumber event file { path } workflow { databaseId } } }
            }
            ... on StatusContext { context state }
          } } }
          checkSuites(first: 100) { totalCount nodes { id status conclusion app { databaseId } checkRuns { totalCount } } }
       ";

/// Why nothing is merged without a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Stop {
    /// It may pass by itself: something has not finished.
    Later(String),
    /// A person decides.
    Asks(String),
}

impl Stop {
    pub(super) fn why(&self) -> &str {
        match self {
            Self::Later(why) | Self::Asks(why) => why,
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

/// Every check finished and green, and at least one of them by GitHub Actions.
pub(super) fn judge(commit: &Value, whose: Whose) -> Result<(), Stop> {
    if commit["statusCheckRollup"].is_null() {
        return asks("no check ran on its newest commit");
    }
    let checks = all(&commit["statusCheckRollup"]["contexts"]);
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
    later?;
    let is_one = |check: &Value| {
        check["conclusion"] == "SUCCESS"
            && check["checkSuite"]["app"]["databaseId"] == ACTIONS
            && whose.has(check)
    };
    if !checks.iter().any(is_one) {
        return asks("no check of GitHub Actions passed for its branch");
    }
    Ok(())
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
