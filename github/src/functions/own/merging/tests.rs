use super::around::Around;
use super::around::tests::around;
use super::github::{Github, of_github};
use super::look::Ends;
use super::*;
use crate::config::Landing;

const HEAD: &str = "9f2c1ab000000000000000000000000000000000";
const BASE: &str = "1111111111111111111111111111111111111111";
/// Where the branch split off, and what GitHub's own try was made with.
const SINCE: &str = "5555555555555555555555555555555555555555";
const TRIED: &str = "4444444444444444444444444444444444444444";
/// What comes before every field of the pull request, and of its newest commit.
const ITEM: &str = "/r0/item";
const COMMIT: &str = "/r0/item/commits/nodes/0/commit";

fn root(github: &str) -> Value {
    json!({ "entries": [
        { "name": ".github", "type": "tree", "mode": 0o040000, "oid": github },
        { "name": "src", "type": "tree", "mode": 0o040000, "oid": "s" },
    ] })
}

/// A check of a run of `ci.yml`.
fn check(name: &str, conclusion: &str, run: u64) -> Value {
    json!({
        "__typename": "CheckRun", "name": name, "status": "COMPLETED", "conclusion": conclusion,
        "startedAt": "2026-12-18T14:00:00Z", "isRequired": false,
        "checkSuite": { "id": format!("CS_{run}"), "app": { "databaseId": 15368 }, "branch": { "name": "backoff" }, "workflowRun": {
            "runNumber": run, "event": "pull_request", "file": { "path": ".github/workflows/ci.yml" },
            "workflow": { "databaseId": 1 }
        } }
    })
}

fn suite(run: u64, status: &str, conclusion: Value, checks: usize) -> Value {
    let ran = json!({ "event": "pull_request", "file": { "path": ".github/workflows/ci.yml" } });
    json!({
        "id": format!("CS_{run}"), "status": status, "conclusion": conclusion, "app": { "databaseId": 15368 },
        "branch": { "name": "backoff" }, "workflowRun": ran, "checkRuns": { "totalCount": checks }
    })
}

fn list(nodes: Vec<Value>) -> Value {
    json!({ "totalCount": nodes.len(), "nodes": nodes })
}

/// Nothing is left open on it.
fn good() -> Value {
    let commit = json!({
        "oid": HEAD, "tree": root("g"),
        "statusCheckRollup": { "contexts": list(vec![check("Unit", "SUCCESS", 5)]) },
        "checkSuites": list(vec![suite(5, "COMPLETED", json!("SUCCESS"), 1)])
    });
    let tried = json!({ "tree": root("older"), "parents": { "nodes": [
        { "oid": TRIED, "tree": root("older") }, { "oid": HEAD }
    ] } });
    let mut item = json!({
        "__typename": "PullRequest", "title": "Retry", "state": "OPEN", "isDraft": false,
        "repository": { "id": "R", "nameWithOwner": "acme/shop" }, "author": { "id": "U_ana" },
        "headRefOid": HEAD, "headRefName": "backoff", "baseRefName": "main",
        "isCrossRepository": false, "headRepository": { "id": "R" }, "reviewDecision": null
    });
    let more = json!({
        "body": "Closes #478", "closingIssuesReferences": list(vec![json!({ "repository": { "id": "R" } })]),
        "createdAt": "2026-12-18T12:00:00Z", "timelineItems": { "filteredCount": 0 },
        "again": { "nodes": [] },
        "baseRef": { "target": { "oid": BASE, "tree": root("g") } },
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "stack": null,
        "isMergeQueueEnabled": false, "isInMergeQueue": false, "autoMergeRequest": null,
        "headRef": { "ever": { "totalCount": 1 }, "open": { "totalCount": 1 } },
        "potentialMergeCommit": tried, "commits": { "nodes": [{ "commit": commit }] }
    });
    let fields = more.as_object().unwrap().clone();
    item.as_object_mut().unwrap().extend(fields);
    json!({
        "viewer": { "id": "U_ana" },
        "r0": {
            "id": "R", "nameWithOwner": "acme/shop", "owner": { "__typename": "User", "id": "U_ana" },
            "collaborators": { "totalCount": 1, "edges": [{ "permission": "ADMIN", "node": { "id": "U_ana" } }] },
            "defaultBranchRef": { "name": "main" }, "into": { "totalCount": 0 },
            "label": { "name": "land" }, "since": { "oid": SINCE, "tree": root("g") },
            "item": item
        }
    })
}

fn call(more: Value) -> MergeRequest {
    let mut call = json!({ "repo": "acme/shop", "number": 482, "method": "squash" });
    let fields = more.as_object().unwrap().clone();
    call.as_object_mut().unwrap().extend(fields);
    serde_json::from_value(call).unwrap()
}

fn bot() -> Landing {
    Landing {
        repository: "acme/shop".into(),
        label: "land".into(),
        comment: "Queued to land at {head}.".into(),
    }
}

/// What a look gives: about these two commits, hours after it was opened.
fn seen(data: Value) -> Seen {
    Seen {
        data,
        whole: true,
        ends: Some(Ends {
            name: "backoff".into(),
            head: HEAD.into(),
            into: "main".into(),
            tip: BASE.into(),
            since: Some(SINCE.into()),
            is_line: true,
            messages: Some(vec!["Work".into()]),
            commits: Some(vec![HEAD.into()]),
        }),
        invited: json!([]),
        at: Some("2026-12-18T17:26:00Z".parse().unwrap()),
    }
}

fn judged(seen: &Seen, more: Value, about: About) -> Result<(), Stop> {
    judged_with(seen, more, about, Some(&listening("on: pull_request")))
}

fn judged_with(
    seen: &Seen,
    more: Value,
    about: About,
    around: Option<&Around>,
) -> Result<(), Stop> {
    let standing = match about {
        About::Queue => Standing::Queues("R".into(), bot()),
        _ => Standing::Merges("R".into()),
    };
    let none = Along::default();
    judge(&call(more), seen, &standing, about, around, Some(&none))
}

fn decided(data: Value, more: Value, about: About) -> Result<(), Stop> {
    judged(&seen(data), more, about)
}

fn merges(data: Value) -> Result<(), Stop> {
    decided(data, json!({}), About::Merge)
}

fn set(data: &mut Value, at: &str, value: Value) {
    *data.pointer_mut(at).unwrap_or_else(|| panic!("no {at}")) = value;
}

/// `good` with one thing changed.
fn with(at: &str, value: Value) -> Value {
    let mut data = good();
    set(&mut data, at, value);
    data
}

fn asks_since(data: Value, why: &str) {
    assert_eq!(merges(data), Err(Stop::Asks(why.into())));
}

/// Every condition once broken, once `null` and once left out.
#[test]
fn everything_has_to_hold_and_be_told() {
    assert_eq!(merges(good()), Ok(()));
    let item = |field: &str| format!("{ITEM}/{field}");
    for (at, broken) in [
        ("/viewer/id".into(), json!("U_leo")),
        ("/r0/id".into(), json!("R2")),
        ("/r0/owner/id".into(), json!("O_acme")),
        ("/r0/owner/__typename".into(), json!("Organization")),
        ("/r0/collaborators".into(), json!({})),
        ("/r0/collaborators/totalCount".into(), json!(2)),
        ("/r0/collaborators/edges".into(), json!([])),
        ("/r0/collaborators/edges/0/node/id".into(), json!("U_leo")),
        (item("__typename"), json!("Issue")),
        (item("author/id"), json!("U_leo")),
        (item("isCrossRepository"), json!(true)),
        (item("headRepository/id"), json!("R2")),
        (item("isMergeQueueEnabled"), json!(true)),
        (item("isInMergeQueue"), json!(true)),
        (item("isDraft"), json!(true)),
        (item("headRefOid"), json!(BASE)),
        (item("mergeStateStatus"), json!("UNSTABLE")),
        (item("mergeable"), json!("CONFLICTING")),
        (item("createdAt"), json!("a moment ago")),
        (item("title"), json!("Fix acme/other#1")),
        (
            item("closingIssuesReferences"),
            json!({ "totalCount": 101, "nodes": [] }),
        ),
        ("/r0/nameWithOwner".into(), json!(7)),
        (item("again"), json!({ "nodes": [{}] })),
        // The checks may be of another one.
        (item("headRef/ever/totalCount"), json!(2)),
        (item("timelineItems/filteredCount"), json!(1)),
        (format!("{COMMIT}/oid"), json!(BASE)),
        (format!("{COMMIT}/statusCheckRollup"), json!({})),
        (format!("{COMMIT}/checkSuites"), json!({})),
    ] {
        for value in [broken, Value::Null] {
            let got = merges(with(&at, value.clone()));
            assert!(
                matches!(got, Err(Stop::Asks(_) | Stop::Missing(_))),
                "{at} {value}: {got:?}"
            );
        }
        let (parent, field) = at.rsplit_once('/').unwrap();
        let mut left_out = good();
        let parent = left_out.pointer_mut(parent).unwrap();
        parent.as_object_mut().unwrap().remove(field);
        let got = merges(left_out);
        assert!(
            matches!(got, Err(Stop::Asks(_) | Stop::Missing(_))),
            "no {at}: {got:?}"
        );
    }
    for state in [
        "BLOCKED",
        "BEHIND",
        "DIRTY",
        "HAS_HOOKS",
        "UNKNOWN",
        "DRAFT",
        "NEW",
    ] {
        let got = merges(with(&item("mergeStateStatus"), json!(state)));
        assert!(got.is_err(), "{state}");
    }
    // Nobody has to review, or somebody said yes.
    for (decision, may) in [
        (json!("APPROVED"), true),
        (json!("CHANGES_REQUESTED"), false),
        (json!("REVIEW_REQUIRED"), false),
    ] {
        let got = merges(with(&item("reviewDecision"), decision.clone()));
        assert_eq!(got.is_ok(), may, "{decision}");
    }
    let mut unsaid = good();
    let fields = unsaid.pointer_mut(ITEM).unwrap().as_object_mut().unwrap();
    fields.remove("reviewDecision");
    assert!(merges(unsaid).is_err());
    // Pushed between the two looks: its checks are those of the new commit, and the
    // messages that were read are not.
    let mut pushed = with(&item("headRefOid"), json!(BASE));
    set(&mut pushed, &format!("{COMMIT}/oid"), json!(BASE));
    asks_since(pushed, "it changed while it was looked at");
    // Where it goes has to be told, and which branch that is decides nothing.
    let mut next = seen(with(&item("baseRefName"), json!("next")));
    // It was sent there while it was looked at.
    assert!(judged(&next, json!({}), About::Merge).is_err());
    next.ends.as_mut().unwrap().into = "next".into();
    assert_eq!(judged(&next, json!({}), About::Merge), Ok(()));
    assert!(judged(&next, json!({}), About::Queue).is_err());
    assert!(merges(with(&item("baseRefName"), Value::Null)).is_err());
    // So it is with what GitHub runs by itself: a bot looks at that itself.
    let changes = with(&format!("{COMMIT}/tree"), root("new"));
    assert_eq!(merges(changes.clone()), Ok(()));
    assert!(decided(changes, json!({}), About::Queue).is_err());
    let untried = with(&item("potentialMergeCommit"), Value::Null);
    assert_eq!(merges(untried.clone()), Ok(()));
    assert!(decided(untried, json!({}), About::Queue).is_err());
    // GitHub kept something back, whatever that was.
    let part = Seen {
        whole: false,
        ..seen(good())
    };
    assert!(judged(&part, json!({}), About::Merge).is_err());
    // The name leads to another repository than a moment ago.
    let mut other = with("/r0/id", json!("R2"));
    set(&mut other, &item("headRepository/id"), json!("R2"));
    let got = merges(other);
    assert!(
        matches!(&got, Err(Stop::Asks(why)) if why.contains("another repository")),
        "{got:?}"
    );
}

/// Whoever can write there is touched by a merge, and could have changed what it
/// brings.
#[test]
fn others_who_can_write_ask() {
    let me = json!({ "permission": "ADMIN", "node": { "id": "U_ana" } });
    let with_other = |other: Value| {
        let all = json!({ "totalCount": 2, "edges": [me, other] });
        merges(with("/r0/collaborators", all))
    };
    for (may, is_quiet) in [
        (json!("READ"), true),
        (json!("TRIAGE"), true),
        (json!("WRITE"), false),
        (json!("MAINTAIN"), false),
        (json!("ADMIN"), false),
        (json!("SOMETHING_NEW"), false),
        (Value::Null, false),
    ] {
        let got = with_other(json!({ "permission": may, "node": { "id": "U_leo" } }));
        assert_eq!(got.is_ok(), is_quiet, "{may}: {got:?}");
    }
    assert!(with_other(Value::Null).is_err());
    // A list without the account itself is not all of them.
    let reader = json!({ "permission": "READ", "node": { "id": "U_leo" } });
    let part = json!({ "totalCount": 1, "edges": [reader] });
    assert!(merges(with("/r0/collaborators", part)).is_err());
    let invited = |invited: Value| {
        let seen = Seen {
            invited,
            ..seen(good())
        };
        judged(&seen, json!({}), About::Merge)
    };
    assert_eq!(invited(json!([])), Ok(()));
    for some in [json!([{}]), json!({}), Value::Null] {
        assert!(invited(some.clone()).is_err(), "{some}");
    }
    // A bot that lands there looks itself.
    let mut listed = good();
    listed["r0"]
        .as_object_mut()
        .unwrap()
        .remove("collaborators");
    assert_eq!(decided(listed, json!({}), About::Queue), Ok(()));
}

/// What is open on it, then the place: only the first may pass by itself.
#[test]
fn the_reason_begins_with_the_pull_request() {
    let place = Standing::Asks("the repository is not listed".into());
    let why = |data: Value| {
        judge(
            &call(json!({})),
            &seen(data),
            &place,
            About::Merge,
            Some(&listening("on: pull_request")),
            None,
        )
    };
    assert_eq!(
        why(good()),
        Err(Stop::Asks("the repository is not listed".into()))
    );
    let status = format!("{COMMIT}/statusCheckRollup/contexts/nodes/0/status");
    let going = with(&status, json!("QUEUED"));
    assert!(matches!(merges(going.clone()), Err(Stop::Later(_))));
    let said = "the check \"Unit\" has not finished, and the repository is not listed";
    assert_eq!(why(going), Err(Stop::Asks(said.into())));
    // Of several, what says most.
    let mut all = with(&format!("{ITEM}/author/id"), json!("U_leo"));
    let mut first = |at: &str, value: Value, word: &str| {
        set(&mut all, at, value);
        let got = why(all.clone()).unwrap_err();
        assert!(got.why().starts_with(word), "{word}: {got:?}");
        assert!(got.why().ends_with(", and the repository is not listed"));
    };
    first(
        &format!("{ITEM}/isDraft"),
        json!(true),
        "the signed-in account did not open it",
    );
    first(
        &format!("{ITEM}/reviewDecision"),
        json!("CHANGES_REQUESTED"),
        "a review asks",
    );
    let ended = format!("{COMMIT}/statusCheckRollup/contexts/nodes/0/conclusion");
    first(&ended, json!("FAILURE"), "the check \"Unit\" ended");
}

/// By GitHub's clock: its own checks may not be there yet.
#[test]
fn one_that_was_just_opened_waits() {
    let at = |now: Option<&str>| {
        let seen = Seen {
            at: now.map(|now| now.parse().unwrap()),
            ..seen(good())
        };
        judged(&seen, json!({}), About::Merge)
    };
    assert_eq!(at(Some("2026-12-18T12:01:00Z")), Ok(()));
    // The last is from a clock that is wrong, and so is none at all.
    for now in [
        Some("2026-12-18T12:00:59Z"),
        Some("2026-12-18T11:00:00Z"),
        None,
    ] {
        let got = at(now);
        assert!(
            matches!(&got, Err(Stop::Later(why)) if why.contains("a minute")),
            "{now:?}: {got:?}"
        );
    }
    // Opened again, or made ready for review: the latest of them counts.
    for (again, may) in [
        ("2026-12-18T17:25:01Z", false),
        ("2026-12-18T17:25:00Z", true),
    ] {
        let nodes = json!([{ "createdAt": again }]);
        let got = merges(with(&format!("{ITEM}/again/nodes"), nodes));
        assert_eq!(got.is_ok(), may, "{again}: {got:?}");
    }
}

#[test]
fn what_the_call_asks_for_counts_too() {
    for method in ["rebase", "squash", "merge"] {
        for about in [About::Merge, About::Queue] {
            let got = decided(good(), json!({ "method": method }), about);
            assert_eq!(got, Ok(()), "{method}");
        }
    }
    // It goes in now then: nothing is left to wait for.
    assert_eq!(
        decided(good(), json!({ "auto": true }), About::Merge),
        Ok(())
    );
    let delete = json!({ "delete_branch": true });
    assert_eq!(decided(good(), delete.clone(), About::Merge), Ok(()));
    for (at, value) in [
        ("/r0/into/totalCount".to_string(), json!(1)),
        ("/r0/into".to_string(), Value::Null),
        (format!("{ITEM}/headRef/open/totalCount"), json!(2)),
        (format!("{ITEM}/headRef/open"), Value::Null),
    ] {
        let data = with(&at, value);
        assert_eq!(merges(data.clone()), Ok(()), "{at}");
        let got = decided(data, delete.clone(), About::Merge);
        assert!(got.is_err(), "{at}");
    }
    // Others were looked for of another branch.
    let mut other = seen(good());
    other.ends.as_mut().unwrap().name = "other".into();
    assert_eq!(judged(&other, json!({}), About::Merge), Ok(()));
    assert!(judged(&other, delete, About::Merge).is_err());
}

#[test]
fn a_bot_may_get_one_that_is_behind() {
    let queued = |data| decided(data, json!({}), About::Queue);
    assert_eq!(queued(good()), Ok(()));
    let state = format!("{ITEM}/mergeStateStatus");
    assert_eq!(queued(with(&state, json!("BEHIND"))), Ok(()));
    // The bot runs the checks itself.
    let ever = format!("{ITEM}/headRef/ever/totalCount");
    assert_eq!(queued(with(&ever, json!(2))), Ok(()));
    let sent = format!("{ITEM}/timelineItems/filteredCount");
    assert_eq!(queued(with(&sent, json!(1))), Ok(()));
    for (at, value) in [
        (state, json!("BLOCKED")),
        ("/r0/label".to_string(), Value::Null),
        (
            format!("{ITEM}/autoMergeRequest"),
            json!({ "enabledAt": "now" }),
        ),
        (format!("{ITEM}/author/id"), json!("U_leo")),
    ] {
        assert!(queued(with(&at, value)).is_err(), "{at}");
    }
    let mut unsaid = good();
    let fields = unsaid.pointer_mut(ITEM).unwrap().as_object_mut().unwrap();
    fields.remove("autoMergeRequest");
    assert!(queued(unsaid).is_err());
}

/// The root of the head, of the tip, of where they split off, and of GitHub's try
/// before and after it.
fn rooted(head: Value, tip: Value, since: Value, tried: [Value; 2]) -> Seen {
    let mut data = good();
    let merge = format!("{ITEM}/potentialMergeCommit");
    let [before, after] = tried;
    for (at, tree) in [
        (format!("{COMMIT}/tree"), head),
        (format!("{ITEM}/baseRef/target/tree"), tip),
        ("/r0/since/tree".to_string(), since),
        (format!("{merge}/parents/nodes/0/tree"), before),
        (format!("{merge}/tree"), after),
    ] {
        set(&mut data, &at, tree);
    }
    seen(data)
}

#[test]
fn github_stays_as_the_branch_has_it() {
    let same = || [root("t"), root("t")];
    let of =
        |head: &str, tip: &str, since: &str| rooted(root(head), root(tip), root(since), same());
    let tangled = |mut seen: Seen| {
        seen.ends.as_mut().unwrap().is_line = false;
        of_github(&seen)
    };
    // As it is now, or as it was when they split off.
    assert_eq!(of_github(&of("a", "a", "a")), Ok(()));
    assert_eq!(of_github(&of("a", "b", "a")), Ok(()));
    assert_eq!(of_github(&of("b", "b", "a")), Ok(()));
    assert_eq!(of_github(&of("c", "b", "a")), Err(Github::Changes));
    // It carries a change that the branch took back.
    assert_eq!(of_github(&of("b", "a", "a")), Err(Github::Changes));
    // There may be another commit where they split off, with another `.github`.
    assert_eq!(tangled(of("a", "b", "a")), Err(Github::Tangled));
    // It took the branch in, and has what that has.
    assert_eq!(tangled(of("b", "b", "a")), Ok(()));
    // The branch moved a file into it that the pull request edits: git carries
    // the edit along, and only the merge itself shows that.
    let moved = rooted(root("a"), root("b"), root("a"), [root("b"), root("edited")]);
    assert_eq!(of_github(&moved), Err(Github::Changes));
}

#[test]
fn what_is_in_github_counts_whole() {
    let entry = |name: &str, kind: &str, mode: u64, oid: &str| json!({ "name": name, "type": kind, "mode": mode, "oid": oid });
    let folder = |name: &str, oid: &str| entry(name, "tree", 0o040000, oid);
    let with_head = |entries: Vec<Value>| {
        let head = json!({ "entries": entries });
        of_github(&rooted(head, root("g"), root("g"), [root("t"), root("t")]))
    };
    // Another folder of that name, deeper, is the business of `x`.
    let others = with_head(vec![
        folder(".github", "g"),
        folder("x", "new"),
        folder("github", "n"),
    ]);
    assert_eq!(others, Ok(()));
    for entries in [
        vec![folder(".github", "changed")],
        vec![],
        vec![folder(".GitHub", "g")],
        vec![folder(".github", "g"), folder(".GITHUB", "n")],
        vec![entry(".github", "blob", 0o100644, "g")],
        vec![entry(".github", "tree", 0o120000, "g")],
        vec![entry(".github", "commit", 0o160000, "g")],
        vec![entry(".github", "commit", 0o040000, "g")],
    ] {
        assert_eq!(
            with_head(entries.clone()),
            Err(Github::Changes),
            "{entries:?}"
        );
    }
    for part in ["name", "type", "mode", "oid"] {
        let mut told = folder(".github", "g");
        told[part] = Value::Null;
        assert_eq!(with_head(vec![told]), Err(Github::NotTold), "{part}");
    }
    // There was none before either.
    let none = || json!({ "entries": [] });
    let none = rooted(none(), none(), none(), [none(), none()]);
    assert_eq!(of_github(&none), Ok(()));
}

/// What is said of `.github` before a merge, and in its answer.
#[test]
fn a_change_of_github_is_said_as_far_as_it_is_known() {
    let same = || [root("t"), root("t")];
    let quiet = || rooted(root("a"), root("a"), root("a"), same());
    let edited = || rooted(root("c"), root("b"), root("a"), same());
    let mut untold = quiet();
    untold.data["r0"]["item"]["potentialMergeCommit"] = Value::Null;
    let around = |files: &[&str], are_all: bool| Around {
        are_all,
        ..around([&[], &[], &[]], files)
    };
    let squash = call(json!({}));
    for (seen, files, wants) in [
        (quiet(), Some(around(&["a"], true)), Some(false)),
        (quiet(), None, Some(false)),
        (quiet(), Some(around(&["a"], false)), Some(false)),
        (edited(), None, Some(true)),
        (edited(), Some(around(&["a"], true)), Some(true)),
        (
            quiet(),
            Some(around(&["a", ".GitHub/x"], false)),
            Some(true),
        ),
        (
            quiet(),
            Some(around(&["docs/.github/x"], true)),
            Some(false),
        ),
        (untold, None, None),
    ] {
        let got = changes_github(&squash, &seen, files.as_ref());
        assert_eq!(got, wants);
        // A commit of its own may change it, and a later one take that back.
        let rebase = call(json!({ "method": "rebase" }));
        let got = changes_github(&rebase, &seen, files.as_ref());
        assert_eq!(got, wants.filter(|is| *is));
    }
}

/// It is about these two commits, or says nothing.
#[test]
fn a_look_counts_for_the_two_that_were_compared() {
    // The branch has another one now, so that where they split off matters.
    let start = || rooted(root("a"), root("b"), root("a"), [root("t"), root("t")]);
    let asks = |seen: &Seen, what: &str| {
        assert_eq!(of_github(seen), Err(Github::NotTold), "{what}");
        // It is asked for once more, when something rests on it.
        assert!(is_working(seen, true) && !is_working(seen, false), "{what}");
    };
    let good = start();
    assert_eq!(of_github(&good), Ok(()));
    assert!(!is_working(&good, true));
    let merge = format!("{ITEM}/potentialMergeCommit");
    for (at, value) in [
        (format!("{ITEM}/headRefOid"), json!(BASE)),
        (format!("{COMMIT}/oid"), json!(BASE)),
        (format!("{ITEM}/baseRef/target/oid"), json!(HEAD)),
        ("/r0/since/oid".to_string(), json!(BASE)),
        (format!("{merge}/parents/nodes/1/oid"), json!(BASE)),
        (format!("{merge}/parents/nodes"), json!([{ "oid": BASE }])),
        (format!("{COMMIT}/tree"), json!({})),
        (format!("{ITEM}/baseRef/target/tree"), json!({})),
        ("/r0/since/tree".to_string(), json!({})),
        (format!("{merge}/tree"), json!({})),
        (format!("{merge}/parents/nodes/0/tree"), json!({})),
        (merge.clone(), json!({})),
    ] {
        for value in [value, Value::Null] {
            let mut seen = start();
            set(&mut seen.data, &at, value.clone());
            asks(&seen, &format!("{at} {value}"));
        }
    }
    let mut seen = start();
    seen.ends.as_mut().unwrap().since = None;
    asks(&seen, "since");
    seen.ends = None;
    asks(&seen, "ends");
    // While GitHub works it out, for both functions.
    let mut unknown = start();
    set(
        &mut unknown.data,
        &format!("{ITEM}/mergeStateStatus"),
        json!("UNKNOWN"),
    );
    assert!(is_working(&unknown, true) && is_working(&unknown, false));
}

/// As REST gives it: one page has 250 commits at most.
#[test]
fn one_line_of_commits_is_told_whole() {
    let of = |more: Value| {
        let mut found = json!({
            "since": SINCE, "total": 2, "parents": [1, 1], "messages": ["One", "Two"], "shas": [SINCE, HEAD]
        });
        let fields = more.as_object().unwrap().clone();
        found.as_object_mut().unwrap().extend(fields);
        super::look::compared(&found)
    };
    let told = of(json!({})).unwrap();
    assert_eq!((told.since.as_str(), told.is_line), (SINCE, true));
    assert_eq!(told.messages, Some(vec!["One".into(), "Two".into()]));
    assert_eq!(told.commits, Some(vec![SINCE.into(), HEAD.into()]));
    for part in [
        json!({ "total": 3 }),
        json!({ "shas": [HEAD] }),
        json!({ "shas": [HEAD, null] }),
        json!({ "shas": null }),
    ] {
        assert_eq!(of(part.clone()).unwrap().commits, None, "{part}");
    }
    let none = of(json!({ "total": 0, "parents": [], "messages": [] })).unwrap();
    assert_eq!((none.is_line, none.messages), (true, Some(Vec::new())));
    for (odd, has_messages) in [
        (json!({ "total": 3 }), false),
        (json!({ "total": null }), false),
        (json!({ "parents": [1, 2] }), true),
        (json!({ "parents": [1, 0] }), true),
        (json!({ "parents": [1, null] }), true),
    ] {
        let told = of(odd.clone()).unwrap();
        assert!(!told.is_line, "{odd}");
        assert_eq!(told.messages.is_some(), has_messages, "{odd}");
    }
    for messages in [json!(["One"]), json!(["One", null])] {
        let told = of(json!({ "messages": messages })).unwrap();
        assert_eq!((told.is_line, told.messages), (true, None));
    }
    for part in ["since", "parents", "messages"] {
        assert_eq!(of(json!({ part: null })), None, "{part}");
    }
}

/// With its commits the others are in as well, and with new ones they are not.
#[test]
fn what_goes_along_is_known_or_asked_about() {
    let quiet = Along {
        numbers: vec![481],
        asks: None,
    };
    let strange = Along {
        asks: Some("it also merges #481, which is somebody else's".into()),
        ..quiet.clone()
    };
    let queued = with(&format!("{ITEM}/isMergeQueueEnabled"), json!(true));
    for (method, about, data, matters) in [
        ("merge", About::Merge, good(), true),
        ("squash", About::Merge, good(), false),
        ("rebase", About::Merge, good(), false),
        // Somebody else decides how.
        ("squash", About::Queue, good(), true),
        ("squash", About::Merge, queued, true),
    ] {
        let call = call(json!({ "method": method }));
        let seen = seen(data);
        let standing = match about {
            About::Queue => Standing::Queues("R".into(), bot()),
            _ => Standing::Merges("R".into()),
        };
        let heard = listening("on: pull_request");
        let got =
            |along: Option<&Along>| judge(&call, &seen, &standing, about, Some(&heard), along);
        let why = |got: Result<(), Stop>| match got {
            Err(Stop::Asks(why)) => why,
            other => format!("{other:?}"),
        };
        assert_eq!(
            why(got(Some(&strange))).contains("#481"),
            matters,
            "{method} {about:?}"
        );
        assert_eq!(
            why(got(None)) == along::NOT_TOLD,
            matters,
            "{method} {about:?}"
        );
        let is_queue = seen.item()["isMergeQueueEnabled"] == true;
        assert_eq!(got(Some(&quiet)).is_ok(), !is_queue, "{method} {about:?}");
    }
}

/// Everything that is not known takes its room, and names give way.
#[test]
fn the_line_says_what_a_merge_does_beside() {
    let read = |repo: &str, more: Value| {
        let mut all = json!({ "repo": repo, "number": 12345, "head_sha": HEAD, "base": "main" });
        let more = more.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        call(all)
    };
    let shop = read("acme/shop", json!({}));
    let start = r#"GitHub: merge pull request #12345 in "acme/shop", at "9f2c1ab000000000", into "main", squashed"#;
    let says = |heard: &Heard, bot: Option<bool>, which: Which| {
        let said = line(&shop, heard, bot, which).unwrap();
        said.strip_prefix(start).expect("the start").to_string()
    };
    let nothing = Heard::default();
    assert_eq!(
        says(&nothing, None, Which::Any),
        ", may deploy, change .github, close issues elsewhere or pass a landing bot"
    );
    assert_eq!(
        says(&nothing, Some(false), Which::Open),
        ", may deploy, change .github or close issues elsewhere"
    );
    assert!(says(&nothing, None, Which::Open).ends_with(" or go to a landing bot"));
    let all = Heard {
        github: Some(true),
        elsewhere: Some(false),
        unchecked: true,
        along: Some(Vec::new()),
        deploys: Some(Deploys {
            sure: vec!["Shop".into()],
            maybe: vec!["Release".into()],
            is_unknown: false,
        }),
        ..Heard::default()
    };
    assert_eq!(
        says(&all, Some(true), Which::Open),
        r#", no check ran, deploys "Shop", may deploy "Release", changes .github, by its landing bot"#
    );
    assert!(says(&all, Some(true), Which::Any).ends_with(", past its landing bot"));
    let known = Heard {
        deploys: Some(Deploys::default()),
        github: Some(false),
        ..all.clone()
    };
    assert_eq!(says(&known, Some(false), Which::Any), ", no check ran");
    // The answer has all of it, and nothing where that is known.
    let words = r#"deploys "Shop", may deploy "Release", changes .github, no check ran"#;
    assert_eq!(sets_off(&all).unwrap(), words);
    let quiet = Heard {
        unchecked: false,
        ..known.clone()
    };
    assert_eq!(sets_off(&quiet), None);
    let unknown = "may deploy, change .github or close issues elsewhere";
    assert_eq!(
        sets_off(&nothing).unwrap(),
        format!("{unknown}, may merge others along")
    );
    // The others that go along, as many as there is room for: a squash has none.
    let merge = |repo: &str, along: Option<Vec<u64>>, more: Value| {
        let heard = Heard {
            along,
            ..known.clone()
        };
        let mut all = json!({ "method": "merge" });
        let more = more.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        let said = line(&read(repo, all), &heard, Some(false), Which::Open).unwrap();
        said.split_once(", merge commit")
            .expect("how")
            .1
            .to_string()
    };
    let some = |many: u64| Some((1..=many).collect::<Vec<u64>>());
    let shop_of = |along| merge("acme/shop", along, json!({}));
    assert_eq!(shop_of(some(0)), ", no check ran");
    assert_eq!(shop_of(some(2)), ", no check ran, also merges #1, #2");
    assert_eq!(shop_of(None), ", no check ran, may merge others along");
    let many = shop_of(some(99));
    assert!(
        many.contains(", also merges #1, #2, ") && many.ends_with(" more"),
        "{many}"
    );
    let tight = json!({ "auto": true, "delete_branch": true });
    let tight = read(&format!("a/{}", "r".repeat(22)), {
        let mut all = tight;
        all["method"] = json!("merge");
        all
    });
    for along in [some(99), None] {
        let heard = Heard {
            along,
            ..Heard::default()
        };
        let said = line(&tight, &heard, None, Which::Open).unwrap();
        assert!(said.ends_with(" landing bot and more"), "{said}");
    }
    // With the longest name that is taken too, whatever else there is to say.
    let named = |length: usize| {
        read(
            &format!("a/{}", "r".repeat(length)),
            json!({ "method": "merge" }),
        )
    };
    let deploys = |sure: &[&str]| Deploys {
        sure: sure.iter().map(|name| name.to_string()).collect(),
        maybe: vec!["Release".into()],
        is_unknown: false,
    };
    for which in [Which::Open, Which::Any] {
        let fits = |length: &usize| line(&named(*length), &nothing, None, which).is_some();
        let longest = named((1..120).rev().find(fits).expect("a name"));
        for told in [None, Some(deploys(&[])), Some(deploys(&["Shop"]))] {
            for (github, elsewhere, bot) in [
                (None, None, None),
                (None, Some(true), None),
                (Some(true), None, Some(true)),
                (Some(true), Some(true), Some(true)),
            ] {
                for along in [some(99), None] {
                    let heard = Heard {
                        deploys: told.clone(),
                        github,
                        elsewhere,
                        along,
                        ..Heard::default()
                    };
                    let said = line(&longest, &heard, bot, which).unwrap();
                    let is_told = [" and more", ", also merges #", ", may merge others along"];
                    assert!(is_told.iter().any(|words| said.contains(words)), "{said}");
                    assert!(
                        said.chars().count() <= super::super::super::line::LINE,
                        "{said}"
                    );
                }
            }
        }
    }
    let along = Heard {
        along: some(2),
        ..all.clone()
    };
    assert_eq!(
        says(&along, Some(true), Which::Open),
        says(&all, Some(true), Which::Open)
    );
    let queued = Heard {
        queue: Some(true),
        ..along.clone()
    };
    let said = line(&shop, &queued, None, Which::Any).unwrap();
    assert!(
        said.contains(", by merge queue") && said.contains(", also merges #1, #2"),
        "{said}"
    );
    assert!(
        sets_off(&along)
            .unwrap()
            .contains(", also merges #1, #2, no check ran")
    );
    // A call without the branch: it is told where there is room, and said if not.
    let mut open = read("acme/shop", json!({}));
    open.base = None;
    let into = |base: Option<&str>| {
        let heard = Heard {
            base: base.map(str::to_string),
            ..Heard::default()
        };
        line(&open, &heard, None, Which::Open).unwrap()
    };
    assert!(into(None).contains(", into its branch, squashed"));
    assert!(into(Some("next")).contains(r#", into "next", squashed"#));
    assert!(into(Some(&"b".repeat(240))).contains(", into its branch, squashed"));
    // Whatever is heard, the line fits or not by the call alone.
    let many = Heard {
        title: Some("T".repeat(80)),
        why: Some("w".repeat(300)),
        queue: Some(true),
        deploys: Some(Deploys {
            sure: (0..9).map(|n| format!("The workflow number {n}")).collect(),
            maybe: vec!["Release".into()],
            is_unknown: true,
        }),
        ..all.clone()
    };
    for which in [Which::Open, Which::Any] {
        for more in [
            json!({}),
            json!({ "auto": true, "delete_branch": true, "method": "merge" }),
        ] {
            for length in 1..120 {
                let call = read(&format!("a/{}", "r".repeat(length)), more.clone());
                let fits = line(&call, &nothing, None, which).is_some();
                assert!(fits || length > 22, "{length} {more}");
                for heard in [&all, &known, &many, &quiet] {
                    for bot in [None, Some(true), Some(false)] {
                        let said = line(&call, heard, bot, which);
                        assert_eq!(said.is_some(), fits, "{length}");
                        let Some(said) = said else { continue };
                        assert!(
                            said.chars().count() <= super::super::super::line::LINE,
                            "{said}"
                        );
                        assert!(said.contains(&whole(call.repo.as_str())), "{said}");
                        let is_told = heard.deploys == Some(Deploys::default());
                        assert_eq!(said.contains("deploy"), !is_told, "{said}");
                    }
                }
            }
        }
    }
    let said = line(&shop, &many, None, Which::Any).unwrap();
    assert!(
        said.contains(r#"deploys "The workflow number 0""#),
        "{said}"
    );
    assert!(said.contains(" more") && said.contains(" \"TTTT"), "{said}");
}

/// It gives way to all that a person decides by.
#[test]
fn a_hint_is_said_where_there_is_room() {
    let shop = call(json!({ "number": 12345, "head_sha": HEAD, "base": "main" }));
    let some = |paths: &[&str]| Heard {
        used: paths.iter().map(|path| path.to_string()).collect(),
        deploys: Some(Deploys::default()),
        github: Some(false),
        elsewhere: Some(false),
        along: Some(Vec::new()),
        ..Heard::default()
    };
    let says = |heard: &Heard| line(&shop, heard, Some(false), Which::Any).unwrap();
    let one = some(&["scripts/test.sh"]);
    let named = ", changes \"scripts/test.sh\", which its checks run";
    assert!(
        says(&one).ends_with(&format!("squashed{named}")),
        "{}",
        says(&one)
    );
    assert_eq!(sets_off(&one).unwrap(), named[2..]);
    assert_eq!(sets_off(&some(&[])), None);
    let many = some(&["a", "b", "c", "d", "e", "f", "g"]);
    let words = "changes \"a\", \"b\", \"c\", \"d\", \"e\" and 2 more, which its checks run";
    assert_eq!(sets_off(&many).unwrap(), words);
    // Without the names, and then not at all: whatever else is said stays as it is.
    let short = ", changes what its checks run";
    let (mut had_names, mut had_words, mut had_none) = (false, false, false);
    for length in 0..200 {
        for why in [None, Some("w".repeat(length))] {
            let with = Heard {
                title: Some("T".repeat(40)),
                why,
                ..one.clone()
            };
            let without = Heard {
                used: Vec::new(),
                ..with.clone()
            };
            let (said, bare) = (says(&with), says(&without));
            assert!(said.chars().count() <= super::super::super::line::LINE);
            assert_eq!(said.replacen(named, "", 1).replacen(short, "", 1), bare);
            had_names |= said.contains(named);
            had_words |= said.contains(short);
            had_none |= said == bare;
        }
    }
    assert!(had_names && had_words && had_none);
}

/// GitHub closes them with the merge, wherever the account may.
#[test]
fn issues_of_other_repositories_are_not_closed_by_the_way() {
    let item = |field: &str| format!("{ITEM}/{field}");
    let closes = |got: Result<(), Stop>, word: &str| match got {
        Err(Stop::Asks(why)) => assert!(why.contains(word), "{why}"),
        got => panic!("{word}: {got:?}"),
    };
    let other = "closes issues in other repositories";
    for about in [About::Merge, About::Queue] {
        for (at, value) in [
            (item("title"), json!("Retry, fixes acme/other#1")),
            (
                item("body"),
                json!("Fixes https://github.com/acme/other/issues/1"),
            ),
            (
                item("closingIssuesReferences"),
                list(vec![
                    json!({ "repository": { "id": "R" } }),
                    json!({ "repository": { "id": "R2" } }),
                ]),
            ),
            (
                item("closingIssuesReferences"),
                list(vec![json!({ "repository": null })]),
            ),
        ] {
            closes(decided(with(&at, value), json!({}), about), other);
        }
        // A pull request has no text at all.
        let bare = with(&item("body"), Value::Null);
        assert_eq!(decided(bare, json!({}), about), Ok(()));
        let mut said = seen(good());
        let ends = said.ends.as_mut().unwrap();
        ends.messages = Some(vec![
            "Work".into(),
            "Retry\n\nResolves: acme/other#1".into(),
        ]);
        closes(judged(&said, json!({}), about), other);
        said.ends.as_mut().unwrap().messages = None;
        closes(judged(&said, json!({}), about), "messages of its commits");
        // As GitHub joins them: a word at the end of one stands before the next.
        let first = "acme/other#1 is slow";
        for (head, title, body, messages) in [
            ("ana/fix", first, "", vec!["Work"]),
            ("backoff", "What it fixes", first, vec!["Work"]),
            ("backoff", "What it fixes", "", vec![first]),
            ("backoff", "Retry", "", vec!["What it fixes", first]),
        ] {
            let mut said = seen(good());
            set(&mut said.data, &item("headRefName"), json!(head));
            set(&mut said.data, &item("title"), json!(title));
            set(&mut said.data, &item("body"), json!(body));
            let messages = messages.into_iter().map(String::from).collect();
            said.ends.as_mut().unwrap().messages = Some(messages);
            assert_eq!(closing::elsewhere(&said), Ok(true), "{head} {title}");
        }
        for unsaid in [
            json!({ "totalCount": 2, "nodes": [] }),
            json!({}),
            Value::Null,
        ] {
            let got = decided(
                with(&item("closingIssuesReferences"), unsaid),
                json!({}),
                about,
            );
            closes(got, "which issues it closes");
        }
    }
    // Without the messages of its commits a yes is known, and never a no.
    let mut quick = seen(good());
    quick.ends = None;
    assert!(closing::elsewhere(&quick).is_err());
    set(&mut quick.data, &item("body"), json!("Fixes acme/other#1"));
    assert_eq!(closing::elsewhere(&quick), Ok(true));
    // It is on the line, whole, also with everything else there is.
    let heard = |elsewhere| Heard {
        elsewhere,
        title: Some("T".repeat(300)),
        why: Some("w".repeat(300)),
        ..Heard::default()
    };
    for bot in [Some(true), Some(false), None] {
        let call = call(
            json!({ "repo": "a-long-owner/a-project", "number": 1234, "head_sha": HEAD, "base": "main", "auto": true, "delete_branch": true }),
        );
        for (elsewhere, words) in [
            (Some(true), ", closes issues elsewhere"),
            (None, "close issues elsewhere"),
            (Some(false), ""),
        ] {
            let said = line(&call, &heard(elsewhere), bot, Which::Any).unwrap();
            assert!(said.contains(words), "{said}");
            assert_eq!(said.contains("elsewhere"), !words.is_empty(), "{said}");
            assert!(
                said.chars().count() <= super::super::super::line::LINE,
                "{said}"
            );
        }
    }
}

/// What the checks say, for these and one more that passed.
/// The same commits as `good`, and one workflow.
fn listening(flow: &str) -> Around {
    let flows = [("ci.yml", flow)];
    let mut around = around([&flows, &flows, &flows], &["docs/a.md"]);
    around.data["r0"]["item"]["baseRef"]["target"]["oid"] = json!(BASE);
    around
}

/// A check has to be there only when a workflow makes one of what is pushed.
#[test]
fn no_check_is_needed_where_no_workflow_listens() {
    let quiet = "on: { pull_request: { paths: ['server/**'] } }";
    let checks = |rollup: Value, suites: Vec<Value>| {
        let mut data = with(&format!("{COMMIT}/statusCheckRollup"), rollup);
        set(&mut data, &format!("{COMMIT}/checkSuites"), list(suites));
        seen(data)
    };
    let got = |seen: &Seen, flow: &str| {
        judged_with(seen, json!({}), About::Merge, Some(&listening(flow)))
    };
    let none = checks(Value::Null, Vec::new());
    assert_eq!(got(&none, quiet), Ok(()));
    asked_about(got(&none, "on: pull_request"), "no check ran");
    // Nobody can tell.
    asked_about(got(&none, "on: 7"), "no check ran");
    let unknown = judged_with(&none, json!({}), About::Merge, None);
    asked_about(unknown, "no check ran");
    // What is known is about another commit.
    let mut moved = listening(quiet);
    moved.data["r0"]["item"]["headRefOid"] = json!(BASE);
    let old = judged_with(&none, json!({}), About::Merge, Some(&moved));
    assert!(
        matches!(&old, Err(Stop::Later(why)) if why.contains("was pushed")),
        "{old:?}"
    );
    // What is there counts all the same: a status of an app, and a run.
    let state = |state: &str| {
        let status = json!({ "__typename": "StatusContext", "context": "Preview", "state": state });
        checks(json!({ "contexts": list(vec![status]) }), Vec::new())
    };
    assert_eq!(got(&state("SUCCESS"), quiet), Ok(()));
    asked_about(got(&state("SUCCESS"), "on: push"), "\"ci.yml\" has no run");
    asked_about(got(&state("FAILURE"), quiet), "Preview");
    let going = checks(Value::Null, vec![suite(5, "QUEUED", Value::Null, 0)]);
    assert!(matches!(got(&going, quiet), Err(Stop::Later(_))));
    // Then it does not matter which branch they were for, and else it does.
    for (field, value) in [
        ("headRef/ever/totalCount", json!(2)),
        ("timelineItems/filteredCount", json!(1)),
    ] {
        let mut data = none.data.clone();
        set(&mut data, &format!("{ITEM}/{field}"), value.clone());
        assert_eq!(got(&seen(data), quiet), Ok(()), "{field}");
        let data = with(&format!("{ITEM}/{field}"), value);
        asked_about(got(&seen(data), "on: pull_request"), "for another branch");
    }
    // A bot has its own rules.
    let queued = judged_with(&none, json!({}), About::Queue, Some(&listening(quiet)));
    asked_about(queued, "no check ran");
}

/// A run of another workflow, of another event or one by hand says nothing about the
/// one that has to be there.
#[test]
fn each_workflow_that_listens_has_to_have_run() {
    // What ran: the file, the event, how the run ended, and how its check did.
    let ran = |runs: &[(&str, &str, &str, Option<&str>)]| {
        let (mut suites, mut checks) = (Vec::new(), Vec::new());
        for (run, (file, event, ended, checked)) in (5..).zip(runs) {
            let is_done = !ended.is_empty();
            let status = if is_done { "COMPLETED" } else { "IN_PROGRESS" };
            let of =
                json!({ "event": event, "file": { "path": format!(".github/workflows/{file}") } });
            let ended = if is_done { json!(ended) } else { Value::Null };
            let mut suite = suite(run, status, ended, usize::from(checked.is_some()));
            suite["workflowRun"] = of.clone();
            suites.push(suite);
            if let Some(checked) = checked {
                let mut check = check("Unit", checked, run);
                let fields = of.as_object().unwrap().clone();
                let run = check["checkSuite"]["workflowRun"].as_object_mut().unwrap();
                run.extend(fields);
                checks.push(check);
            }
        }
        let mut data = with(
            &format!("{COMMIT}/statusCheckRollup/contexts"),
            list(checks),
        );
        set(&mut data, &format!("{COMMIT}/checkSuites"), list(suites));
        data
    };
    let around = |triage: &str| {
        let flows = [("ci.yml", "on: pull_request"), ("triage.yml", triage)];
        let mut around = around([&flows, &flows, &flows], &["docs/a.md"]);
        around.data["r0"]["item"]["baseRef"]["target"]["oid"] = json!(BASE);
        around
    };
    let target = "on: pull_request_target";
    let got = |runs: &[(&str, &str, &str, Option<&str>)], triage: &str| {
        judged_with(
            &seen(ran(runs)),
            json!({}),
            About::Merge,
            Some(&around(triage)),
        )
    };
    let green = Some("SUCCESS");
    let ci = ("ci.yml", "pull_request", "SUCCESS", green);
    let triage = ("triage.yml", "pull_request_target", "SUCCESS", green);
    assert_eq!(got(&[ci, triage], target), Ok(()));
    // `[skip ci]` in the message, or anything else that kept it from starting.
    asked_about(got(&[triage], target), "\"ci.yml\" has no run");
    asked_about(got(&[ci], target), "\"triage.yml\" has no run");
    for event in ["workflow_dispatch", "push", "schedule"] {
        let other = ("ci.yml", event, "SUCCESS", green);
        asked_about(got(&[other, triage], target), "\"ci.yml\" has no run");
    }
    // Skipped by its own `if:` it leaves a check or none, and one has to pass.
    let skipped = ("triage.yml", "pull_request_target", "SKIPPED", None);
    assert_eq!(got(&[ci, skipped], target), Ok(()));
    let quiet = ("ci.yml", "pull_request", "SKIPPED", Some("SKIPPED"));
    asked_about(got(&[quiet, skipped], target), "no check of GitHub Actions");
    // One by hand is not the one that has to pass either.
    let by_hand = ("triage.yml", "workflow_dispatch", "SUCCESS", green);
    asked_about(
        got(&[quiet, skipped, by_hand], target),
        "no check of GitHub Actions",
    );
    // It may be on its way.
    let going = ("ci.yml", "pull_request", "", None);
    assert!(matches!(got(&[going, triage], target), Err(Stop::Later(_))));
    let Err(Stop::Later(why)) = got(&[going], target) else {
        panic!("one is going");
    };
    assert!(why.contains("\"triage.yml\" has no run"), "{why}");
    // What starts with the opening alone says nothing about a later commit.
    let opened = "on: { pull_request_target: { types: [opened] } }";
    assert_eq!(got(&[ci], opened), Ok(()));
    asked_about(got(&[triage], opened), "\"ci.yml\" has no run");
    // One that can't be read may listen.
    asked_about(got(&[ci], "on: 7"), "\"triage.yml\" has no run");
    // Nobody knows which do.
    let nobody = judged_with(&seen(ran(&[ci])), json!({}), About::Merge, None);
    asked_about(nobody, "which workflows listen");
    // A run for another branch.
    let mut theirs = ran(&[ci, triage]);
    let at = format!("{COMMIT}/checkSuites/nodes/0/branch/name");
    set(&mut theirs, &at, json!("other"));
    let theirs = judged_with(
        &seen(theirs),
        json!({}),
        About::Merge,
        Some(&around(target)),
    );
    asked_about(theirs, "\"ci.yml\" has no run");
    // Auto-merge would not wait for one that never started.
    let auto = |runs: &[(&str, &str, &str, Option<&str>)]| {
        let mut data = ran(runs);
        set(
            &mut data,
            &format!("{ITEM}/mergeStateStatus"),
            json!("BLOCKED"),
        );
        data["r0"]["autoMergeAllowed"] = json!(true);
        let mut check = check("Unit", "SUCCESS", 5);
        check["status"] = json!("IN_PROGRESS");
        check["isRequired"] = json!(true);
        let one = list(vec![check]);
        set(
            &mut data,
            &format!("{COMMIT}/statusCheckRollup/contexts"),
            one,
        );
        judged_with(
            &seen(data),
            json!({ "auto": true }),
            About::Merge,
            Some(&around(target)),
        )
    };
    let going = ("ci.yml", "pull_request", "", green);
    assert_eq!(auto(&[going, triage]), Ok(()));
    assert!(matches!(auto(&[going]), Err(Stop::Later(_))));
}

/// Whatever the pull request makes of it: what the branch it goes into has is wanted.
#[test]
fn what_the_base_has_is_wanted() {
    let none = {
        let mut data = with(&format!("{COMMIT}/statusCheckRollup"), Value::Null);
        set(
            &mut data,
            &format!("{COMMIT}/checkSuites"),
            list(Vec::new()),
        );
        seen(data)
    };
    for event in ["pull_request", "push"] {
        let base = format!("on: {event}");
        let base = [("ci.yml", base.as_str())];
        for now in [
            None,
            Some(format!("on: {{ {event}: {{ branches: [next] }} }}")),
            Some(format!(
                "on: {{ {event}: {{ paths-ignore: ['docs/**'] }} }}"
            )),
        ] {
            let newest: Vec<_> = now.iter().map(|now| ("ci.yml", now.as_str())).collect();
            // The list of its files does not have it: the branch it goes into is newer.
            let mut around = around([&newest, &base, &base], &["docs/a.md"]);
            around.data["r0"]["item"]["baseRef"]["target"]["oid"] = json!(BASE);
            let judged = || judged_with(&none, json!({}), About::Merge, Some(&around));
            asked_about(judged(), "no check ran");
            around.files.push(".github/workflows/ci.yml".into());
            let green = judged_with(&seen(good()), json!({}), About::Merge, Some(&around));
            asked_about(green, "it changes \"ci.yml\", which checks it");
        }
    }
}

/// The two events that take the code of the pull request stand in for each other, and
/// the third one for neither.
#[test]
fn a_run_of_another_event_is_no_stand_in() {
    let pull = "pull_request";
    let target = "pull_request_target";
    let got = |on: &str, event: &str| {
        let mut data = good();
        for at in [
            format!("{COMMIT}/checkSuites/nodes/0/workflowRun/event"),
            format!("{COMMIT}/statusCheckRollup/contexts/nodes/0/checkSuite/workflowRun/event"),
        ] {
            set(&mut data, &at, json!(event));
        }
        judged_with(&seen(data), json!({}), About::Merge, Some(&listening(on)))
    };
    for (on, event, runs) in [
        ("on: [pull_request, pull_request_target]", pull, true),
        ("on: [pull_request, pull_request_target]", target, false),
        ("on: [push, pull_request_target]", "push", true),
        ("on: [push, pull_request_target]", target, false),
        ("on: [push, pull_request]", "push", true),
        ("on: [push, pull_request]", pull, true),
        ("on: pull_request_target", target, true),
    ] {
        let judged = got(on, event);
        assert_eq!(judged.is_ok(), runs, "{on} {event}: {judged:?}");
    }
    // Nor does it when another workflow is the one that passed.
    let beside = |event: &str| {
        let triage = json!({ "event": target, "file": { "path": ".github/workflows/triage.yml" } });
        let mut first = suite(5, "COMPLETED", json!("SKIPPED"), 0);
        first["workflowRun"]["event"] = json!(event);
        let mut second = suite(6, "COMPLETED", json!("SUCCESS"), 1);
        second["workflowRun"] = triage.clone();
        let mut green = check("Triage", "SUCCESS", 6);
        green["checkSuite"]["workflowRun"] = triage;
        let mut data = good();
        let contexts = format!("{COMMIT}/statusCheckRollup/contexts");
        set(&mut data, &contexts, list(vec![green]));
        let suites = format!("{COMMIT}/checkSuites");
        set(&mut data, &suites, list(vec![first, second]));
        let flows = [
            ("ci.yml", "on: [pull_request, pull_request_target]"),
            ("triage.yml", "on: pull_request_target"),
        ];
        let mut around = around([&flows, &flows, &flows], &["docs/a.md"]);
        around.data["r0"]["item"]["baseRef"]["target"]["oid"] = json!(BASE);
        judged_with(&seen(data), json!({}), About::Merge, Some(&around))
    };
    assert_eq!(beside(pull), Ok(()));
    asked_about(beside(target), "\"ci.yml\" has no run");
    // One that comes with the opening alone is not missed, and nothing stands in for it.
    let opened = "on: { pull_request: { types: [opened] }, pull_request_target: }";
    asked_about(got(opened, target), "no check of GitHub Actions passed");
    assert_eq!(got(opened, pull), Ok(()));
}

/// It decides nothing, and is told.
#[test]
fn a_workflow_that_was_skipped_as_a_whole_is_said() {
    let of = |flow: &str, ended: &[&str]| {
        let suites = (5..).zip(ended);
        let suites = suites.map(|(run, ended)| suite(run, "COMPLETED", json!(ended), 0));
        let data = with(&format!("{COMMIT}/checkSuites"), list(suites.collect()));
        skipped(&seen(data), Some(&listening(flow)))
    };
    let ci = "name: CI\non: pull_request";
    assert_eq!(of(ci, &["SKIPPED"]), ["ci.yml"]);
    assert_eq!(of(ci, &["SKIPPED", "SKIPPED"]), ["ci.yml"]);
    for ended in [&["SUCCESS"][..], &["SKIPPED", "SUCCESS"], &[]] {
        assert_eq!(of(ci, ended), [""; 0], "{ended:?}");
    }
    // Not of what is no check: a deploy, a clean-up, and a copy of somebody else's.
    for other in [
        "name: Web preview\non: pull_request",
        "name: Release\non: pull_request",
        "name: Tear down\non: pull_request",
        "name: CI\non: pull_request\njobs: { a: { if: \"github.repository == 'mira/shop'\" } }",
        "name: CI\non: workflow_dispatch",
    ] {
        assert_eq!(of(other, &["SKIPPED"]), [""; 0], "{other}");
    }
    assert_eq!(skipped(&seen(good()), None), [""; 0]);
    let shop = call(json!({ "number": 12345, "head_sha": HEAD, "base": "main" }));
    let heard = |files: &[&str]| Heard {
        skipped: files.iter().map(|file| file.to_string()).collect(),
        deploys: Some(Deploys::default()),
        github: Some(false),
        elsewhere: Some(false),
        along: Some(Vec::new()),
        ..Heard::default()
    };
    let one = heard(&["ci.yml"]);
    let said = line(&shop, &one, Some(false), Which::Any).unwrap();
    assert!(
        said.ends_with(", squashed, \"ci.yml\" was skipped"),
        "{said}"
    );
    assert_eq!(sets_off(&one).unwrap(), "\"ci.yml\" was skipped");
    // Without a name where there is no room for it.
    let repo = format!("a/{}", "r".repeat(82));
    let tight = call(json!({ "repo": repo, "number": 12345, "head_sha": HEAD, "base": "main" }));
    for (files, short) in [
        (
            &["a-very-long-name-of-a-workflow-that-checks-each-one-of-them-all.yml"][..],
            ", a check was skipped",
        ),
        (
            &["a-very-long-name-of-a-workflow.yml", "and-another-one.yml"],
            ", checks were skipped",
        ),
    ] {
        let said = line(&tight, &heard(files), Some(false), Which::Any).unwrap();
        assert!(said.contains(short), "{said}");
    }
    let two = sets_off(&heard(&["a.yml", "b.yml"])).unwrap();
    assert_eq!(two, "\"a.yml\", \"b.yml\" were skipped");
}

/// GitHub does not say which of the two names it goes by.
#[test]
fn a_renamed_file_counts_by_both_names() {
    let of = |flow: &str, old: &str| {
        let mut around = listening(flow);
        around.files = vec!["docs/new.md".into()];
        around.olds = vec![old.into()];
        around.is_checked()
    };
    let web = "on: { pull_request: { paths: ['web/**'] } }";
    let docs = "on: { pull_request: { paths: ['docs/**'] } }";
    assert_eq!(of(web, "docs/old.md"), Some(false));
    assert_eq!(of(web, "web/old.md"), None);
    assert_eq!(of(docs, "docs/old.md"), Some(true));
    let quiet = "on: { pull_request: { paths-ignore: ['docs/**'] } }";
    assert_eq!(of(quiet, "docs/old.md"), Some(false));
    assert_eq!(of(quiet, "web/old.md"), None);
    // It was one of those that check it.
    let mut around = listening("on: pull_request");
    around.olds = vec![".github/workflows/ci.yml".into()];
    assert_eq!(around.changes_github(), Some(true));
    let got = judged_with(&seen(good()), json!({}), About::Merge, Some(&around));
    asked_about(got, "it changes \"ci.yml\"");
}

/// Code scanning by GitHub's own setup has no file.
#[test]
fn a_scan_of_githubs_own_may_have_to_be_there() {
    let quiet = "on: { pull_request: { paths: ['server/**'] } }";
    let none = {
        let mut data = with(&format!("{COMMIT}/statusCheckRollup"), Value::Null);
        set(
            &mut data,
            &format!("{COMMIT}/checkSuites"),
            list(Vec::new()),
        );
        seen(data)
    };
    for (scans, runs) in [(Some(false), true), (Some(true), false), (None, false)] {
        let mut around = listening(quiet);
        around.scans = scans;
        let got = judged_with(&none, json!({}), About::Merge, Some(&around));
        assert_eq!(got.is_ok(), runs, "{scans:?}: {got:?}");
        assert_eq!(is_unchecked(&none, Some(&around)), runs);
        // Its own run is one that passed.
        assert_eq!(
            judged_with(&seen(good()), json!({}), About::Merge, Some(&around)),
            Ok(())
        );
    }
}

/// GitHub waits for what the branch requires, and gh merges at once where that is
/// nothing.
#[test]
fn auto_waits_for_what_is_required_alone() {
    let auto = |change: &dyn Fn(&mut Value)| {
        let mut data = with(&format!("{ITEM}/mergeStateStatus"), json!("BLOCKED"));
        data["r0"]["autoMergeAllowed"] = json!(true);
        let status = format!("{COMMIT}/statusCheckRollup/contexts/nodes/0");
        set(&mut data, &format!("{status}/status"), json!("IN_PROGRESS"));
        set(&mut data, &format!("{status}/isRequired"), json!(true));
        change(&mut data);
        decided(data, json!({ "auto": true }), About::Merge)
    };
    let first = format!("{COMMIT}/statusCheckRollup/contexts/nodes/0");
    assert_eq!(auto(&|_| {}), Ok(()));
    let is_later = |got: Result<(), Stop>| matches!(got, Err(Stop::Later(_)));
    for (at, value) in [
        ("/r0/autoMergeAllowed".to_string(), json!(false)),
        ("/r0/autoMergeAllowed".to_string(), Value::Null),
        // Nothing holds it back: it would go in at once.
        (format!("{ITEM}/mergeStateStatus"), json!("UNSTABLE")),
        (format!("{ITEM}/mergeStateStatus"), json!("CLEAN")),
        (format!("{first}/isRequired"), json!(false)),
        (format!("{first}/isRequired"), Value::Null),
    ] {
        assert!(
            is_later(auto(&|data| set(data, &at, value.clone()))),
            "{at}"
        );
    }
    // Beside it, one that is not required, and a run without a check to show.
    let beside = |data: &mut Value| {
        let mut other = check("Lint", "SUCCESS", 5);
        other["status"] = json!("QUEUED");
        let all = vec![data.pointer(&first).unwrap().clone(), other];
        set(
            data,
            &format!("{COMMIT}/statusCheckRollup/contexts"),
            list(all),
        );
    };
    assert!(is_later(auto(&beside)));
    let silent = |data: &mut Value| {
        let all = vec![suite(6, "QUEUED", Value::Null, 0)];
        set(data, &format!("{COMMIT}/checkSuites"), list(all));
    };
    assert!(is_later(auto(&silent)));
    // Something else is missing: a review, or nobody knows what.
    let done = |data: &mut Value| set(data, &format!("{first}/status"), json!("COMPLETED"));
    asked_about(auto(&done), "something is still open");
    let red = |data: &mut Value| {
        done(data);
        set(data, &format!("{first}/conclusion"), json!("FAILURE"));
    };
    asked_about(auto(&red), "ended as");
    let review = |data: &mut Value| {
        set(
            data,
            &format!("{ITEM}/reviewDecision"),
            json!("REVIEW_REQUIRED"),
        );
    };
    asked_about(auto(&review), "a review");
    // Opened just now: what it requires may not be there yet.
    let mut new = with(&format!("{ITEM}/createdAt"), json!("2026-12-18T17:25:30Z"));
    new["r0"]["autoMergeAllowed"] = json!(true);
    assert!(is_later(decided(
        new,
        json!({ "auto": true }),
        About::Merge
    )));
}

fn checked(more: Vec<Value>, mut suites: Vec<Value>) -> Result<(), Stop> {
    suites.push(suite(5, "COMPLETED", json!("SUCCESS"), 1));
    let mut data = good();
    let mut all = vec![check("Unit", "SUCCESS", 5)];
    all.extend(more);
    let contexts = json!({ "contexts": list(all) });
    set(&mut data, &format!("{COMMIT}/statusCheckRollup"), contexts);
    set(&mut data, &format!("{COMMIT}/checkSuites"), list(suites));
    merges(data)
}

fn asked_about(got: Result<(), Stop>, name: &str) {
    match got {
        Err(Stop::Asks(why) | Stop::Missing(why)) => {
            assert!(why.contains(name), "{name}: {why}");
        }
        got => panic!("{name}: {got:?}"),
    }
}

#[test]
fn every_check_is_finished_and_green() {
    let one = |over: Value| {
        let mut one = check("e2e", "SUCCESS", 6);
        one.as_object_mut()
            .unwrap()
            .extend(over.as_object().unwrap().clone());
        checked(vec![one], vec![])
    };
    assert_eq!(one(json!({})), Ok(()));
    for state in ["SKIPPED", "NEUTRAL"] {
        assert_eq!(one(json!({ "conclusion": state })), Ok(()));
        for required in [json!(true), Value::Null] {
            let got = one(json!({ "conclusion": state, "isRequired": required }));
            asked_about(got, "\"e2e\"");
        }
    }
    for state in [
        "FAILURE",
        "CANCELLED",
        "TIMED_OUT",
        "ACTION_REQUIRED",
        "STALE",
        "STARTUP_FAILURE",
        "NEW",
    ] {
        asked_about(one(json!({ "conclusion": state })), "\"e2e\"");
    }
    asked_about(one(json!({ "conclusion": null })), "\"e2e\"");
    asked_about(one(json!({ "status": null })), "\"e2e\"");
    asked_about(
        one(json!({ "__typename": null })),
        "what one of its checks is",
    );
    for status in ["QUEUED", "IN_PROGRESS", "PENDING", "REQUESTED", "WAITING"] {
        let got = one(json!({ "status": status, "conclusion": null }));
        let Err(Stop::Later(why)) = got else {
            panic!("{status}: {got:?}")
        };
        assert!(why.contains("\"e2e\""), "{why}");
    }
    // What failed is said, also while another one is still going.
    let mut going = check("slow", "SUCCESS", 7);
    going["status"] = json!("QUEUED");
    asked_about(
        checked(vec![going, check("e2e", "FAILURE", 6)], vec![]),
        "\"e2e\"",
    );
    // The older kind.
    let status = |state: &str| {
        checked(
            vec![json!({ "__typename": "StatusContext", "context": "deploy", "state": state })],
            vec![],
        )
    };
    assert_eq!(status("SUCCESS"), Ok(()));
    for state in ["PENDING", "EXPECTED"] {
        assert!(matches!(status(state), Err(Stop::Later(_))), "{state}");
    }
    for state in ["FAILURE", "ERROR", "NEW"] {
        asked_about(status(state), "\"deploy\"");
    }
}

/// Of GitHub Actions, by the number of its app.
#[test]
fn one_check_of_actions_has_to_pass() {
    let only = |checks: Vec<Value>| {
        let at = format!("{COMMIT}/statusCheckRollup");
        merges(with(&at, json!({ "contexts": list(checks) })))
    };
    let mut other = check("Unit", "SUCCESS", 5);
    other["checkSuite"]["app"] = json!({ "databaseId": 7, "slug": "github-actions" });
    let status = json!({ "__typename": "StatusContext", "context": "deploy", "state": "SUCCESS" });
    for checks in [
        vec![],
        vec![status],
        vec![other.clone()],
        vec![check("Unit", "SKIPPED", 5)],
        vec![check("Unit", "NEUTRAL", 5), other],
    ] {
        asked_about(only(checks), "GitHub Actions");
    }
    assert_eq!(only(vec![check("Unit", "SUCCESS", 5)]), Ok(()));
    // Of a run for another branch with the same commit.
    for branch in [json!({ "name": "other" }), json!({}), Value::Null] {
        let mut green = check("Unit", "SUCCESS", 5);
        green["checkSuite"]["branch"] = branch;
        asked_about(only(vec![green]), "for its branch");
    }
    // What failed there counts all the same.
    let mut red = check("e2e", "FAILURE", 6);
    red["checkSuite"]["branch"]["name"] = json!("other");
    asked_about(only(vec![check("Unit", "SUCCESS", 5), red]), "\"e2e\"");
    let none = merges(with(&format!("{COMMIT}/statusCheckRollup"), Value::Null));
    asked_about(none, "no check ran");
    // More than one answer has.
    for at in ["statusCheckRollup/contexts", "checkSuites"] {
        let got = merges(with(&format!("{COMMIT}/{at}/totalCount"), json!(101)));
        asked_about(got, "more checks");
    }
}

/// Two events of the same second start two runs, and the older one is
/// cancelled.
#[test]
fn a_cancelled_check_counts_until_a_later_run_passed_it() {
    let replaced = |change: &dyn Fn(&mut Value, &mut Value)| {
        let mut old = check("text", "CANCELLED", 6);
        let mut new = check("text", "SUCCESS", 7);
        change(&mut old, &mut new);
        checked(vec![new, old], vec![])
    };
    assert_eq!(replaced(&|_, _| {}), Ok(()));
    let later = json!("2026-12-18T14:00:01Z");
    assert_eq!(replaced(&|_, new| new["startedAt"] = later.clone()), Ok(()));
    let ran = "/checkSuite/workflowRun";
    // Another name, app, event or file, and a green one from before it.
    for (at, value) in [
        ("/name".to_string(), json!("words")),
        ("/checkSuite/app/databaseId".to_string(), json!(7)),
        ("/checkSuite/branch/name".to_string(), json!("other")),
        (format!("{ran}/event"), json!("push")),
        (
            format!("{ran}/file/path"),
            json!(".github/workflows/other.yml"),
        ),
        (format!("{ran}/workflow/databaseId"), json!(2)),
        (format!("{ran}/runNumber"), json!(5)),
        (format!("{ran}/runNumber"), json!(6)),
        ("/conclusion".to_string(), json!("SKIPPED")),
        ("/startedAt".to_string(), json!("2026-12-18T13:59:59Z")),
        ("/startedAt".to_string(), json!("a moment ago")),
    ] {
        let got = replaced(&|_, new| set(new, &at, value.clone()));
        asked_about(got, "\"text\"");
    }
    // Both of another branch, or of one that more went through: also for a bot.
    let other = replaced(&|old, new| {
        old["checkSuite"]["branch"]["name"] = json!("other");
        new["checkSuite"]["branch"]["name"] = json!("other");
    });
    asked_about(other, "\"text\"");
    let theirs = replaced(&|old, _| old["checkSuite"]["branch"]["name"] = json!("other"));
    asked_about(theirs, "\"text\"");
    for at in ["headRef/ever/totalCount", "timelineItems/filteredCount"] {
        let mut data = good();
        let all = vec![check("text", "CANCELLED", 6), check("text", "SUCCESS", 7)];
        let contexts = json!({ "contexts": list(all) });
        set(&mut data, &format!("{COMMIT}/statusCheckRollup"), contexts);
        assert_eq!(decided(data.clone(), json!({}), About::Queue), Ok(()));
        set(&mut data, &format!("{ITEM}/{at}"), json!(2));
        asked_about(decided(data, json!({}), About::Queue), "\"text\"");
    }
    // Still going: it may pass, but it did not.
    let going = replaced(&|_, new| {
        new["status"] = json!("QUEUED");
        new["conclusion"] = Value::Null;
    });
    asked_about(going, "\"text\"");
    // Not told, of either or of both.
    for at in [
        "/checkSuite/app/databaseId".to_string(),
        "/checkSuite/branch".to_string(),
        format!("{ran}/event"),
        format!("{ran}/file/path"),
        format!("{ran}/file"),
        format!("{ran}/workflow/databaseId"),
        format!("{ran}/runNumber"),
        ran.to_string(),
        "/startedAt".to_string(),
    ] {
        for (old, new) in [(true, false), (false, true), (true, true)] {
            let got = replaced(&|a, b| {
                if old {
                    set(a, &at, Value::Null);
                }
                if new {
                    set(b, &at, Value::Null);
                }
            });
            assert!(matches!(got, Err(Stop::Asks(_))), "{at}: {got:?}");
        }
    }
    // The older run was started again later, and cancelled once more.
    let again = replaced(&|old, _| old["startedAt"] = later.clone());
    asked_about(again, "\"text\"");
    // Only for a cancelled one.
    for ended in ["FAILURE", "TIMED_OUT", "ACTION_REQUIRED", "STALE"] {
        asked_about(
            replaced(&|old, _| old["conclusion"] = json!(ended)),
            "\"text\"",
        );
    }
}

/// A run that shows no check yet, or never will.
#[test]
fn a_run_without_checks_counts_too() {
    let with = |suite: Value| checked(vec![], vec![suite]);
    assert_eq!(with(suite(6, "COMPLETED", json!("SKIPPED"), 0)), Ok(()));
    for status in ["QUEUED", "IN_PROGRESS", "WAITING"] {
        let got = with(suite(6, status, Value::Null, 0));
        assert!(matches!(got, Err(Stop::Later(_))), "{status}: {got:?}");
    }
    for ended in ["FAILURE", "STARTUP_FAILURE", "CANCELLED", "ACTION_REQUIRED"] {
        asked_about(with(suite(6, "COMPLETED", json!(ended), 0)), ended);
    }
    assert!(with(suite(6, "COMPLETED", Value::Null, 0)).is_err());
    // An app that opens one for each commit and never says anything.
    let mut other = suite(6, "QUEUED", Value::Null, 0);
    other["app"]["databaseId"] = json!(7);
    assert_eq!(with(other.clone()), Ok(()));
    other["app"] = Value::Null;
    assert!(with(other).is_err());
    // The run of a cancelled check goes with it, and no other one does.
    let of = |run: u64, ended: &str| {
        let checks = vec![check("text", "CANCELLED", 6), check("text", "SUCCESS", 7)];
        checked(checks, vec![suite(run, "COMPLETED", json!(ended), 1)])
    };
    assert_eq!(of(6, "CANCELLED"), Ok(()));
    asked_about(of(8, "CANCELLED"), "CANCELLED");
    asked_about(of(6, "FAILURE"), "FAILURE");
}

/// A yes changes nothing about these, so nobody is asked for one.
#[test]
fn what_nobody_can_merge_is_said() {
    let stopped = |data: &Value, more: Value, about: About| {
        cannot(&call(more), &data["r0"]["item"], about).map(|(code, why)| format!("{code}: {why}"))
    };
    let state = format!("{ITEM}/mergeStateStatus");
    let both = [About::Asked, About::Merge];
    for about in both {
        for go in ["CLEAN", "UNSTABLE", "HAS_HOOKS"] {
            assert_eq!(stopped(&with(&state, json!(go)), json!({}), about), None);
        }
        for (stops, code) in [
            (json!("BLOCKED"), "not_mergeable"),
            (json!("BEHIND"), "not_mergeable"),
            (json!("DIRTY"), "not_mergeable"),
            (json!("DRAFT"), "not_mergeable"),
            (json!("UNKNOWN"), "not_ready"),
            (json!("NEW"), "not_ready"),
            (Value::Null, "not_ready"),
        ] {
            let data = with(&state, stops.clone());
            let said = stopped(&data, json!({}), about).unwrap();
            assert!(said.starts_with(code), "{stops}: {said}");
            // It waits for that.
            assert_eq!(stopped(&data, json!({ "auto": true }), about), None);
            // The queue of the branch does so by itself, and later: the person has
            // to read that.
            for value in [json!(true), Value::Null] {
                let mut queue = data.clone();
                set(&mut queue, &format!("{ITEM}/isMergeQueueEnabled"), value);
                let auto = json!({ "auto": true });
                assert_eq!(stopped(&queue, auto, about), None);
                let said = stopped(&queue, json!({}), about);
                match about {
                    About::Asked => assert!(said.unwrap().starts_with("merge_queue: ")),
                    _ => assert_eq!(said, None),
                }
            }
        }
        for (field, value, code) in [
            ("state", json!("CLOSED"), "not_mergeable"),
            ("state", Value::Null, "not_mergeable"),
            ("isDraft", json!(true), "not_mergeable"),
            ("stack", json!({ "id": "S" }), "stacked"),
            ("headRefOid", Value::Null, "github_error"),
            ("baseRefName", Value::Null, "github_error"),
            ("headRefOid", json!(BASE), "head_moved"),
            ("baseRefName", json!("next"), "base_moved"),
        ] {
            let data = with(&format!("{ITEM}/{field}"), value);
            let read = json!({ "head_sha": HEAD, "base": "main" });
            let said = stopped(&data, read, about).unwrap();
            assert!(said.starts_with(code), "{field}: {said}");
        }
    }
    assert_eq!(
        stopped(&with(&state, json!("BEHIND")), json!({}), About::Queue),
        None
    );
    // Which check it is, or the review, when the branch asks for one.
    let mut data = with(&state, json!("BLOCKED"));
    for (decision, says) in [
        (json!("CHANGES_REQUESTED"), "a review asks for changes"),
        (json!("REVIEW_REQUIRED"), "a review is missing"),
        (Value::Null, "something that asks for is missing"),
    ] {
        set(&mut data, &format!("{ITEM}/reviewDecision"), decision);
        let said = stopped(&data, json!({}), About::Merge).unwrap();
        assert!(said.contains(says), "{said}");
    }
    let at = format!("{COMMIT}/statusCheckRollup/contexts/nodes/0/conclusion");
    set(&mut data, &at, json!("FAILURE"));
    let said = stopped(&data, json!({}), About::Merge).unwrap();
    assert!(said.contains("the check \"Unit\" ended as"), "{said}");
    set(
        &mut data,
        &at.replace("conclusion", "status"),
        json!("IN_PROGRESS"),
    );
    let said = stopped(&data, json!({}), About::Merge).unwrap();
    let auto = said.find("With `auto: true`").expect("the way that waits");
    assert!(auto < said.find("Or try again later.").unwrap(), "{said}");
    assert!(
        said.contains("the check \"Unit\" has not finished. "),
        "{said}"
    );
}

#[test]
fn the_line_has_the_commit_and_the_branch_whole() {
    let read = |more: Value| {
        let mut all = json!({ "head_sha": HEAD, "base": "main" });
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        call(all)
    };
    let none = Heard {
        elsewhere: Some(false),
        github: Some(false),
        deploys: Some(Deploys::default()),
        ..Heard::default()
    };
    let plain = r#"GitHub: merge pull request #482 in "acme/shop", at "9f2c1ab000000000", into "main", squashed"#;
    assert_eq!(
        line(&read(json!({})), &none, Some(false), Which::Any).unwrap(),
        plain
    );
    let heard = Heard {
        title: Some("Retry".into()),
        why: Some("the check \"e2e\" ended as \"FAILURE\"".into()),
        ..none.clone()
    };
    let all = json!({ "method": "rebase", "delete_branch": true, "auto": true });
    assert_eq!(
        line(&read(json!({})), &heard, Some(true), Which::Any).unwrap(),
        r#"GitHub: merge pull request #482 "Retry" in "acme/shop", at "9f2c1ab000000000", into "main", squashed, past its landing bot. It asks since the check "e2e" ended as "FAILURE""#
    );
    let said = line(&read(all), &none, Some(false), Which::Any).unwrap();
    assert!(
        said.ends_with(", rebased, deleting its branch, now or later, with new pushes"),
        "{said}"
    );
    // Every field changes it.
    for more in [
        json!({ "repo": "acme/docs" }),
        json!({ "number": 7 }),
        json!({ "method": "merge" }),
        json!({ "head_sha": BASE }),
        json!({ "base": "next" }),
        json!({ "delete_branch": true }),
        json!({ "auto": true }),
    ] {
        assert_ne!(
            line(&read(more.clone()), &none, Some(false), Which::Any).unwrap(),
            plain,
            "{more}"
        );
    }
    let known = schemars::schema_for!(MergeRequest).schema.object.unwrap();
    assert_eq!(known.properties.len(), 7, "a field is new");
    // A letter of another alphabet is no letter of ours.
    let said = line(
        &read(json!({ "base": "m\u{430}in" })),
        &none,
        Some(false),
        Which::Any,
    )
    .unwrap();
    assert!(said.contains(r#"into "m\u{430}in""#), "{said}");
    // The rest gives way, and what does not fit whole is refused: also when only
    // the words about the bot would not fit.
    let long = Heard {
        title: Some("T".repeat(300)),
        why: Some("w".repeat(300)),
        ..Heard::default()
    };
    let queued = Heard {
        queue: Some(true),
        ..long.clone()
    };
    let mut refused = 0;
    for auto in [false, true] {
        for length in 1..=250 {
            let call = read(json!({ "base": "b".repeat(length), "auto": auto }));
            // The most there is to say: what nobody knows, and what is known to be.
            let unknown = Heard::default();
            let full = Heard {
                elsewhere: Some(true),
                ..queued.clone()
            };
            let all = [&none, &long, &queued, &unknown, &full].into_iter();
            let all = all.flat_map(|heard| [Some(false), Some(true), None].map(|bot| (heard, bot)));
            let fits = line(&call, &none, Some(false), Which::Any).is_some();
            refused += usize::from(!fits && !auto);
            for (heard, bot) in all {
                let said = line(&call, heard, bot, Which::Any);
                assert_eq!(said.is_some(), fits, "{length}");
                let Some(said) = said else { continue };
                assert!(
                    said.chars().count() <= super::super::super::line::LINE,
                    "{said}"
                );
                assert!(said.contains(&format!("into \"{}\", ", "b".repeat(length))));
                assert_eq!(
                    said.contains(", past its landing bot"),
                    bot == Some(true),
                    "{said}"
                );
                assert_eq!(said.contains("pass a landing bot"), bot.is_none(), "{said}");
                assert_eq!(said.contains("later, with new pushes"), auto, "{said}");
                // How it is merged there is not up to the call.
                let is_queue = heard.queue == Some(true);
                assert_eq!(said.contains(", by merge queue"), is_queue, "{said}");
                assert_eq!(said.contains("squashed"), !is_queue, "{said}");
            }
        }
    }
    assert!((100..200).contains(&refused), "{refused}");
}

#[test]
fn a_text_for_the_bot_has_the_commit_and_names_nobody() {
    assert_eq!(landing::mistake(&bot()), None);
    for comment in [
        "Queued to land.",
        "",
        "Queued at {head}.\nNow",
        " {head}",
        "@mira {head}",
        "&commat;mira {head}",
        "&#64;mira {head}",
    ] {
        let bot = Landing {
            comment: comment.into(),
            ..bot()
        };
        assert!(landing::mistake(&bot).is_some(), "{comment}");
    }
    for label in ["", " land", "land,bug", "\"land\"", "la\nnd"] {
        let bot = Landing {
            label: label.into(),
            ..bot()
        };
        assert!(landing::mistake(&bot).is_some(), "{label}");
    }
}
