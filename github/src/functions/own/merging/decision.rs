//! Whether a pull request is merged without a question, by what GitHub said.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;

use super::super::super::line::whole;
use super::super::super::pr::{MergeMethod, MergeRequest};
use super::super::super::rules::Standing;
use super::super::super::writes::{BASE_MOVED, HEAD_MOVED};
use super::along::{self, Along};
use super::around::{Around, Wanted};
use super::checks::{self, Stop, Whose};
use super::deploys::is_check;
use super::github::{Github, of_github};
use super::look::{About, Seen};
use super::owner;
use super::{closing, edits};

/// What a person's yes would not change either: the code, and the words.
pub(super) fn cannot(
    call: &MergeRequest,
    item: &Value,
    about: About,
) -> Option<(&'static str, String)> {
    let not = |why: &str| Some(("not_mergeable", why.to_string()));
    let (Some(newest), Some(into)) = (item["headRefOid"].as_str(), item["baseRefName"].as_str())
    else {
        let why = "GitHub does not say which commit is its newest, or where it goes.";
        return Some(("github_error", why.into()));
    };
    if let Some(read) = call.head_sha.as_deref().filter(|read| *read != newest) {
        let why = format!("Its newest commit is {newest}, not {read}.");
        return Some((HEAD_MOVED, why));
    }
    if let Some(read) = call.base.as_deref().filter(|read| *read != into) {
        let why = format!(
            "It goes into {} now, not into {}.",
            whole(into),
            whole(read)
        );
        return Some((BASE_MOVED, why));
    }
    if item["state"] != "OPEN" {
        return not("It is closed, or GitHub does not say.");
    }
    if item["stack"]["id"].is_string() {
        let why = "It is one of a stack, which GitHub merges only on its page or with `gh stack`.";
        return Some(("stacked", why.into()));
    }
    // It waits for what is missing, or the queue of the branch does.
    if call.auto == Some(true) {
        return None;
    }
    if item["isMergeQueueEnabled"] != false {
        // The open one asks, and says the same.
        let why = "The branch has a merge queue, or GitHub does not say: gh merges later there, by itself, with whatever is pushed until then. Send `auto: true`, so that the person reads that.";
        return (about == About::Asked).then(|| ("merge_queue", why.into()));
    }
    if item["isDraft"] == true {
        return not("It is a draft.");
    }
    const AUTO: &str = "With `auto: true` it goes in by itself once what the branch requires is there, where the repository allows that.";
    match item["mergeStateStatus"].as_str() {
        Some("CLEAN" | "UNSTABLE" | "HAS_HOOKS") => None,
        Some("BEHIND") if about == About::Queue => None,
        Some("DIRTY") => not("It conflicts with the branch it goes into."),
        Some("DRAFT") => not("It is a draft."),
        Some("BLOCKED") => {
            // Mostly a check, which the look for a merge without a question has.
            let missing = match about {
                About::Asked => Ok(()),
                _ => of_checks(item, Wanted::One),
            };
            let or = match &missing {
                Err(Stop::Later(_)) => " Or try again later.",
                _ => "",
            };
            let what = match missing {
                Ok(()) if item["reviewDecision"] == "CHANGES_REQUESTED" => {
                    "a review asks for changes".into()
                }
                Ok(()) if item["reviewDecision"] == "REVIEW_REQUIRED" => {
                    "a review is missing".into()
                }
                Ok(()) => "something that asks for is missing".into(),
                Err(stop) => stop.why().to_string(),
            };
            not(&format!(
                "The branch it goes into is protected, and {what}. {AUTO}{or}"
            ))
        }
        Some("BEHIND") => not(&format!(
            "The branch it goes into wants its newest commits in it first. {AUTO}"
        )),
        _ => Some((
            "not_ready",
            "GitHub still works out whether it can be merged. Try again in a moment.".into(),
        )),
    }
}

fn id(value: &Value) -> Option<&str> {
    value["id"].as_str()
}

fn whose(item: &Value) -> Whose<'_> {
    Whose {
        branch: &item["headRefName"],
        is_only: is_only(item),
    }
}

/// The checks of its newest commit.
fn of_checks(item: &Value, wanted: Wanted) -> Result<(), Stop> {
    checks::judge(newest(item), whose(item), wanted)
}

fn newest(item: &Value) -> &Value {
    &item["commits"]["nodes"][0]["commit"]
}

/// Whether `auto` would wait for all that is still going. GitHub does that for what
/// the branch requires. Where it requires nothing, gh merges at once.
fn can_wait(seen: &Seen, wanted: Wanted) -> bool {
    let item = seen.item();
    seen.there()["autoMergeAllowed"] == true
        && item["mergeStateStatus"] == "BLOCKED"
        && checks::waits_for_required(newest(item), whose(item), wanted)
}

/// Its branch never had another pull request, in any state, and this one was
/// never sent to another branch than now.
fn is_only(item: &Value) -> bool {
    item["headRef"]["ever"]["totalCount"] == 1 && item["timelineItems"]["filteredCount"] == 0
}

/// Whether it is merged, or queued, without a question, or why not: first what is
/// open on it, then the place. `around`: what is known of the workflows there, and
/// `along`: of the other pull requests that it merges.
pub(super) fn judge(
    call: &MergeRequest,
    seen: &Seen,
    standing: &Standing,
    about: About,
    around: Option<&Around>,
    along: Option<&Along>,
) -> Result<(), Stop> {
    if !seen.whole {
        return Err(Stop::Asks("GitHub kept a part of its answer back".into()));
    }
    match (
        itself(call, seen, about, around, along),
        place(seen, standing),
    ) {
        (is, Ok(())) => is,
        (Ok(()), Err(there)) => Err(Stop::Asks(there)),
        // What is open may pass by itself, and the place does not.
        (Err(open), Err(there)) => Err(Stop::Asks(format!("{}, and {there}", open.why()))),
    }
}

/// The repository: the account's own and nobody else's, or one where a bot lands.
fn place(seen: &Seen, standing: &Standing) -> Result<(), String> {
    let there = seen.there();
    let (Some(me), Some(here)) = (id(&seen.data["viewer"]), id(there)) else {
        return Err("GitHub does not say whose repository that is".into());
    };
    if id(&there["owner"]) != Some(me) {
        return Err("the repository is not the signed-in account's own".into());
    }
    match standing {
        Standing::Asks(why) => Err(why.clone()),
        Standing::Merges(listed) | Standing::Queues(listed, _) if listed != here => {
            Err("the name led to another repository a moment ago".into())
        }
        Standing::Merges(_) => owner::judge(seen),
        Standing::Queues(..) => Ok(()),
    }
}

/// The pull request. What says most to a person comes first.
fn itself(
    call: &MergeRequest,
    seen: &Seen,
    about: About,
    around: Option<&Around>,
    along: Option<&Along>,
) -> Result<(), Stop> {
    let asks = |why: &str| Err(Stop::Asks(why.into()));
    let (there, item) = (seen.there(), seen.item());
    // Elsewhere that is said, and the person who reads it decides by the chat.
    match of_github(seen) {
        _ if about != About::Queue => {}
        Ok(()) => {}
        Err(Github::Changes) => {
            return asks("it changes .github, which GitHub may run with the repository's secrets");
        }
        Err(Github::Tangled) => {
            return asks("it took other branches in, or is too long, so it may change .github");
        }
        Err(Github::NotTold) => return asks("GitHub does not say whether it changes .github"),
    }
    // The checks are those of the newest commit.
    let is_newest = newest(item)["oid"] == item["headRefOid"];
    if !is_newest || seen.ends.as_ref().is_some_and(|ends| !seen.is_about(ends)) {
        return asks("it changed while it was looked at");
    }
    match closing::elsewhere(seen) {
        Ok(false) => {}
        Ok(true) => return asks(closing::CLOSES),
        Err(why) => return asks(why),
    }
    if along::may(call, about, item["isMergeQueueEnabled"].as_bool()) {
        match along {
            Some(Along { asks: None, .. }) => {}
            Some(Along {
                asks: Some(why), ..
            }) => return asks(why),
            None => return asks(along::NOT_TOLD),
        }
    }
    // A bot that lands there runs the checks itself. Elsewhere none is needed when no
    // workflow listens to what this one changes.
    let of_these = around.filter(|it| seen.ends.as_ref().is_some_and(|ends| it.is_about(ends)));
    if seen.ends.is_some() && around.is_some() && of_these.is_none() {
        let why = "something was pushed while it was looked at";
        return Err(Stop::Later(why.into()));
    }
    if let Some(why) = of_these.and_then(edits::changed) {
        return asks(&why);
    }
    let listening = of_these.and_then(Around::listening);
    let wanted = match &listening {
        _ if about == About::Queue => Wanted::One,
        Some(listening) => listening.wanted(),
        None => Wanted::Unknown,
    };
    let is_one_needed = !matches!(wanted, Wanted::Nothing);
    let mut later = Ok(());
    match of_checks(item, wanted) {
        Err(Stop::Later(why)) => later = Err(Stop::Later(why)),
        checked => checked?,
    }
    // `null` where nobody has to review and nobody did.
    let reviewed = item.get("reviewDecision");
    if !reviewed.is_some_and(|is| is.is_null() || *is == "APPROVED") {
        return asks("a review asks for changes or is missing, or GitHub does not say");
    }
    // Who opened it, and whose code it is.
    let (me, here) = (id(&seen.data["viewer"]), id(there));
    if item["__typename"] != "PullRequest" || me.is_none() || id(&item["author"]) != me {
        return asks("the signed-in account did not open it");
    }
    if item["isCrossRepository"] != false || id(&item["headRepository"]) != here {
        return asks("it comes from another repository, or GitHub does not say");
    }
    let default = &there["defaultBranchRef"]["name"];
    if about == About::Queue && (!default.is_string() || item["baseRefName"] != *default) {
        return asks("it does not go into the default branch");
    }
    if !item["baseRefName"].is_string() {
        return asks("GitHub does not say which branch it goes into");
    }
    // The bot runs the checks itself, on what it lands.
    if about != About::Queue && is_one_needed && !is_only(item) {
        return asks(
            "its checks may be for another branch: its own had another pull request, or this one went elsewhere before, or GitHub does not say",
        );
    }
    if item["isMergeQueueEnabled"] != false || item["isInMergeQueue"] != false {
        return asks("the branch has a merge queue, which takes only `auto: true`");
    }
    if about == About::Queue && !item.get("autoMergeRequest").is_some_and(Value::is_null) {
        return asks("auto-merge is on, or GitHub does not say");
    }
    if item["isDraft"] != false {
        return asks("it is a draft, or GitHub does not say");
    }
    if call.delete_branch == Some(true) {
        let name = seen.ends.as_ref().map(|ends| ends.name.as_str());
        let is_alone = name.is_some()
            && item["headRefName"].as_str() == name
            && item["headRef"]["open"]["totalCount"] == 1
            && there["into"]["totalCount"] == 0;
        if !is_alone {
            return asks("another open pull request needs the branch, or GitHub does not say");
        }
    }
    if about == About::Queue && !there["label"]["name"].is_string() {
        return asks("the label of repository_rules.queue is not there");
    }
    let waits = call.auto == Some(true) && later.is_err() && can_wait(seen, wanted);
    if !waits {
        later?;
    }
    if is_new(item, seen.at)? {
        let why = "it was opened or made ready less than a minute ago, and its checks may not be there yet";
        return Err(Stop::Later(why.into()));
    }
    let is_free = match item["mergeStateStatus"].as_str() {
        Some("CLEAN") => true,
        Some("BLOCKED") => waits,
        Some("BEHIND") => about == About::Queue,
        _ => false,
    };
    if !is_free || item["mergeable"] != "MERGEABLE" {
        return asks("something is still open on it, or GitHub does not say");
    }
    Ok(())
}

/// Whether a merge changes what GitHub runs by itself: none when nobody can tell.
/// GitHub's own try shows more than the files that it changes, and only a merge
/// without a question looks at that. A rebase brings in each commit by itself, also
/// one that a later one takes back.
pub(super) fn changes_github(
    call: &MergeRequest,
    seen: &Seen,
    around: Option<&Around>,
) -> Option<bool> {
    let of_files = around.and_then(Around::changes_github);
    let of_trees = match of_github(seen) {
        Ok(()) => Some(false),
        Err(Github::Changes) => Some(true),
        Err(Github::Tangled | Github::NotTold) => None,
    };
    if [of_files, of_trees].contains(&Some(true)) {
        return Some(true);
    }
    let is_alone = !matches!(call.method, MergeMethod::Rebase);
    of_files.or(of_trees).filter(|_| is_alone)
}

/// The workflows that check it and were skipped as a whole.
pub(super) fn skipped(seen: &Seen, around: Option<&Around>) -> Vec<String> {
    let listening = around.and_then(|around| Some((around, around.listening()?)));
    let Some((around, listening)) = listening else {
        return Vec::new();
    };
    let item = seen.item();
    let mut all = checks::skipped(newest(item), whose(item), &listening);
    all.retain(|file| is_check(around, file));
    all
}

/// Whether no check ran on it, where none had to.
pub(super) fn is_unchecked(seen: &Seen, around: Option<&Around>) -> bool {
    let rollup = newest(seen.item()).get("statusCheckRollup");
    let of_these = around.and_then(Around::is_checked);
    rollup == Some(&Value::Null) && of_these == Some(false)
}

/// Opened, opened again or made ready for review less than a minute ago, by
/// GitHub's clock alone: without it, and when that would be in the future, it was
/// just now.
fn is_new(item: &Value, at: Option<DateTime<Utc>>) -> Result<bool, Stop> {
    let told = item["again"]["nodes"].as_array().map(Vec::as_slice);
    let all = told.map(|again| [std::slice::from_ref(item), again].concat());
    let when = |one: &Value| DateTime::parse_from_rfc3339(one["createdAt"].as_str()?).ok();
    let all = all.and_then(|all| all.iter().map(when).collect::<Option<Vec<_>>>());
    let Some(last) = all.and_then(|all| all.into_iter().max()) else {
        return Err(Stop::Asks("GitHub does not say when it was opened".into()));
    };
    Ok(at.is_none_or(|at| at.signed_duration_since(last) < TimeDelta::minutes(1)))
}
