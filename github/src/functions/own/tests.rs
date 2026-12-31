use super::*;
use crate::functions::line::LINE;

fn seen() -> Seen {
    let data = json!({
        "viewer": { "id": "U" },
        "r0": {
            "id": "R", "databaseId": 5, "nameWithOwner": "mira/shop", "isPrivate": true,
            "isFork": false, "owner": { "id": "U" },
            "collaborators": { "totalCount": 1, "nodes": [{ "id": "U" }] },
            "item": { "title": "T", "repository": { "id": "R" }, "author": { "id": "X" }, "autoMergeRequest": null },
            "branch": { "associatedPullRequests": { "totalCount": 1, "nodes": [
                { "repository": { "id": "UP" }, "autoMergeRequest": null }
            ] } },
            "ran": { "associatedPullRequests": { "totalCount": 1, "nodes": [
                {
                    "state": "OPEN", "baseRefName": "main",
                    "repository": { "id": "R" }, "autoMergeRequest": null
                }
            ] } },
            "into": { "totalCount": 1, "nodes": [
                { "state": "OPEN", "repository": { "id": "R" }, "autoMergeRequest": null }
            ] },
            "head": { "tree": { "entries": [{ "name": "src" }] } },
            "commit": {
                "tree": { "entries": [{ "name": "src" }] },
                "workflows": { "object": { "entries": [{ "name": "ci.yml" }] } }
            },
            "defaultBranchRef": { "name": "main", "compare": { "status": "BEHIND" } }
        }
    });
    let run = json!({
        "event": "pull_request", "path": ".github/workflows/ci.yml",
        "repository": { "id": 5 }, "head_repository": { "id": 5 },
        "status": "completed", "conclusion": "failure",
        "pull_requests": [{ "base": { "repo": { "id": 5 } } }]
    });
    Seen {
        data,
        whole: true,
        run,
        invited: json!([]),
    }
}

/// All that a call can need at once.
fn needs(lets: Lets) -> Needs<'static> {
    Needs {
        number: Some(7),
        again: lets == Lets::OwnPullRun,
        acts: Acts {
            labels: true,
            events: &[("issues", &[])],
            pushes: Some("fix"),
            message: None,
            also: (lets == Lets::OwnPullRun).then_some(Also::Run),
        },
        start: Some("c"),
        run: Some(9),
        branch: Some("fix"),
        merges: true,
        ..Needs::default()
    }
}

/// One change to what GitHub said, and which rows still run.
#[test]
fn what_each_row_needs() {
    use Lets::*;
    let all = [Own, OwnPull, OwnPullRun, OnlyMe];
    for lets in all {
        assert_eq!(judge(lets, &needs(lets), &seen()), None, "{lets:?}");
        let mut part = seen();
        part.whole = false;
        assert!(judge(lets, &needs(lets), &part).is_some(), "{lets:?}");
    }
    for (place, now, still) in [
        ("/viewer/id", Value::Null, &[][..]),
        ("/viewer/id", json!("V"), &[]),
        ("/r0/id", Value::Null, &[]),
        ("/r0", Value::Null, &[]),
        ("/r0/owner/id", Value::Null, &[]),
        ("/r0/owner/id", json!("V"), &[]),
        // An id, and not a name.
        ("/r0/owner/id", json!("u"), &[]),
        ("/r0/item", Value::Null, &[]),
        ("/r0/item/repository/id", json!("S"), &[]),
        ("/r0/head/tree", Value::Null, &[]),
        ("/r0/defaultBranchRef", Value::Null, &[]),
        ("/r0/defaultBranchRef/compare/status", json!("AHEAD"), &[]),
        (
            "/r0/defaultBranchRef/compare/status",
            json!("DIVERGED"),
            &[],
        ),
        ("/r0/isPrivate", json!(false), &[Own, OwnPull, OwnPullRun]),
        ("/r0/isPrivate", Value::Null, &[Own, OwnPull, OwnPullRun]),
        ("/r0/collaborators", Value::Null, &all[..3]),
        ("/r0/collaborators/totalCount", json!(2), &all[..3]),
        ("/r0/collaborators/nodes", json!([]), &all[..3]),
        ("/r0/collaborators/nodes/0/id", json!("V"), &all[..3]),
        ("/r0/nameWithOwner", json!("other/name"), &all),
        ("/r0/item/author", Value::Null, &all),
        ("/r0/isFork", json!(true), &[Own, OwnPull, OwnPullRun]),
        ("/r0/isFork", Value::Null, &[Own, OwnPull, OwnPullRun]),
        ("/r0/databaseId", Value::Null, &[]),
        ("/r0/databaseId", json!(6), &[]),
        ("/r0/ran", Value::Null, &[Own, OwnPull, OnlyMe]),
        // Auto-merge is on, or not said.
        ("/r0/item/autoMergeRequest", json!({}), &[]),
        ("/r0/branch/associatedPullRequests", Value::Null, &[]),
        (
            "/r0/branch/associatedPullRequests/totalCount",
            json!(101),
            &[],
        ),
        (
            "/r0/branch/associatedPullRequests/nodes/0",
            json!({ "repository": { "id": "R" } }),
            &[],
        ),
        (
            "/r0/branch/associatedPullRequests/nodes/0/autoMergeRequest",
            json!({}),
            &[],
        ),
        ("/r0/into", Value::Null, &[]),
        ("/r0/into/totalCount", json!(2), &[]),
        ("/r0/into/nodes/0/autoMergeRequest", json!({}), &[]),
        // The branch is not there: the write says so.
        ("/r0/branch", Value::Null, &all),
        ("/r0/commit", Value::Null, &[Own, OwnPull, OnlyMe]),
        (
            "/r0/ran/associatedPullRequests/nodes/0/autoMergeRequest",
            json!({}),
            &[Own, OwnPull, OnlyMe],
        ),
        // What ran when it was merged or closed may be a release.
        (
            "/r0/ran/associatedPullRequests/nodes/0/state",
            json!("MERGED"),
            &[Own, OwnPull, OnlyMe],
        ),
        (
            "/r0/ran/associatedPullRequests/nodes/0/state",
            json!("CLOSED"),
            &[Own, OwnPull, OnlyMe],
        ),
        (
            "/r0/ran/associatedPullRequests/nodes/0/state",
            Value::Null,
            &[Own, OwnPull, OnlyMe],
        ),
        (
            "/r0/ran/associatedPullRequests/nodes/0/baseRefName",
            json!("next"),
            &[Own, OwnPull, OnlyMe],
        ),
        (
            "/r0/defaultBranchRef/name",
            Value::Null,
            &[Own, OwnPull, OnlyMe],
        ),
        // The pull request of the original, for a commit of a fork.
        (
            "/r0/ran/associatedPullRequests/nodes/0/repository/id",
            json!("UP"),
            &[Own, OwnPull, OnlyMe],
        ),
        (
            "/r0/ran/associatedPullRequests",
            json!({ "totalCount": 0, "nodes": [] }),
            &[Own, OwnPull, OnlyMe],
        ),
    ] {
        let mut seen = seen();
        *seen.data.pointer_mut(place).unwrap() = now.clone();
        for lets in all {
            let why = judge(lets, &needs(lets), &seen);
            assert_eq!(
                why.is_none(),
                still.contains(&lets),
                "{place} {now} {lets:?}: {why:?}"
            );
        }
    }
    for (invited, still) in [
        (json!([{}]), &all[..3]),
        (Value::Null, &all[..3]),
        (json!({}), &all[..3]),
    ] {
        let seen = Seen { invited, ..seen() };
        for lets in all {
            let why = judge(lets, &needs(lets), &seen);
            assert_eq!(why.is_none(), still.contains(&lets), "{lets:?}: {why:?}");
        }
    }
    // Elsewhere, and its own pull request.
    let mut elsewhere = seen();
    elsewhere.data["r0"]["owner"]["id"] = json!("V");
    elsewhere.data["r0"]["item"]["author"]["id"] = json!("U");
    for lets in all {
        let runs = judge(lets, &needs(lets), &elsewhere).is_none();
        assert_eq!(runs, lets == OwnPull, "{lets:?}");
    }
}

/// A merge goes by the text that is there when it lands, which a bot does later.
#[test]
fn a_text_that_closes_elsewhere_asks() {
    let asks = |title: Option<&str>, body: Option<&str>, change: &dyn Fn(&mut Value)| {
        let mut seen = seen();
        change(&mut seen.data["r0"]);
        let needs = Needs {
            words: Some([title, body]),
            ..needs(Lets::OwnPull)
        };
        judge(Lets::OwnPull, &needs, &seen).is_some_and(|why| why.contains("closes issues"))
    };
    let same = |_: &mut Value| {};
    assert!(asks(Some("Fixes acme/other#1"), None, &same));
    assert!(asks(None, Some("Fixes acme/other#1"), &same));
    assert!(!asks(Some("Fixes mira/shop#1"), Some("Fixes #2"), &same));
    // Under the name it has now.
    let moved = |there: &mut Value| there["nameWithOwner"] = json!("mira/store");
    assert!(asks(None, Some("Fixes mira/shop#1"), &moved));
    // With what stays: the branch and the title stand before the text.
    let titled = |there: &mut Value| there["item"]["title"] = json!("What it fixes");
    let branch = |there: &mut Value| there["item"]["headRefName"] = json!("ana/fix");
    let text = |there: &mut Value| there["item"]["body"] = json!("acme/other#1 is slow");
    assert!(asks(None, Some("acme/other#1 is slow"), &titled));
    assert!(asks(Some("acme/other#1 is slow"), None, &branch));
    assert!(asks(Some("What it fixes"), None, &text));
    assert!(!asks(None, Some("acme/other#1 is slow"), &same));
    // Nothing merges an issue.
    let issue = |there: &mut Value| there["item"]["__typename"] = json!("Issue");
    assert!(!asks(None, Some("Fixes acme/other#1"), &issue));
}

#[test]
fn labels_count_when_github_gave_them_all() {
    let on = |list: Value| labels(&json!({ "__typename": "PullRequest", "labels": list }));
    let one = json!([{ "name": "ship" }]);
    let told = on(json!({ "totalCount": 1, "nodes": one }));
    assert_eq!(told, Some(vec!["ship".to_string()]));
    let none = on(json!({ "totalCount": 0, "nodes": [] }));
    assert_eq!(none, Some(Vec::new()));
    for part in [
        json!({ "totalCount": 101, "nodes": one }),
        json!({ "nodes": one }),
        json!({ "totalCount": 1, "nodes": [{ "name": null }] }),
        json!({ "totalCount": 1, "nodes": [null] }),
        Value::Null,
    ] {
        assert_eq!(on(part.clone()), None, "{part}");
    }
    assert_eq!(labels(&Value::Null), None);
    // Nothing lands an issue.
    assert_eq!(labels(&json!({ "__typename": "Issue" })), Some(Vec::new()));
}

#[test]
fn an_issue_has_no_auto_merge() {
    let mut seen = seen();
    let item = seen.data["r0"]["item"].as_object_mut().unwrap();
    item.remove("autoMergeRequest");
    assert!(judge(Lets::OnlyMe, &needs(Lets::OnlyMe), &seen).is_some());
    seen.data["r0"]["item"]["__typename"] = json!("Issue");
    assert_eq!(judge(Lets::OnlyMe, &needs(Lets::OnlyMe), &seen), None);
}

#[test]
fn a_run_is_about_this_repository_alone() {
    use Lets::*;
    for (place, now, still) in [
        ("/event", json!("push"), &[Own][..]),
        ("/event", json!("pull_request_target"), &[Own]),
        ("/event", Value::Null, &[Own]),
        ("/repository/id", json!(6), &[]),
        ("/repository", Value::Null, &[]),
        ("/pull_requests", json!([]), &[Own, OwnPullRun]),
        ("/pull_requests", Value::Null, &[]),
        ("/pull_requests/0/base/repo/id", json!(6), &[]),
        // A stranger's code, and one that somebody has to let run.
        ("/head_repository/id", json!(6), &[Own]),
        ("/head_repository", Value::Null, &[Own]),
        ("/conclusion", json!("action_required"), &[Own]),
        ("/status", json!("action_required"), &[Own]),
        ("/status", Value::Null, &[Own]),
        // Of a workflow that nobody read.
        ("/path", json!(".github/workflows/old.yml"), &[Own]),
        ("/path", Value::Null, &[Own]),
        // It still runs.
        ("/conclusion", Value::Null, &[Own, OwnPullRun]),
        ("", Value::Null, &[]),
    ] {
        let mut seen = seen();
        *seen.run.pointer_mut(place).unwrap() = now.clone();
        for lets in [Own, OwnPullRun] {
            let why = judge(lets, &needs(lets), &seen);
            assert_eq!(
                why.is_none(),
                still.contains(&lets),
                "{place} {now} {lets:?}: {why:?}"
            );
        }
    }
}

/// `github::pr::edit` and the others keep their ids, and each has a row.
#[test]
fn the_table_has_every_write_once() {
    fn count<W: Write>(ids: &mut Vec<&str>) {
        ids.push(row::<W>().id);
    }
    let mut ids = Vec::new();
    each_write!(count(&mut ids));
    assert_eq!(ids, TABLE.each_ref().map(|row| row.id));
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), TABLE.len());
}

fn said<W: Write>(call: Value) -> Option<String> {
    let heard = Heard {
        listens: Some(true),
        ..Heard::default()
    };
    says(&serde_json::from_value::<W>(call).unwrap()).line(&heard)
}

#[test]
fn the_line_says_what_is_done_and_where() {
    let on = |mut call: Value, more: Value| {
        call["repo"] = json!("acme/shop");
        let more = more.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(more);
        call
    };
    let seven = |more: Value| on(json!({ "number": 7 }), more);
    let run = |more: Value| on(json!({ "run_id": 42 }), more);
    let commit = |more: Value| {
        let sha = "9f2c1ab".repeat(6);
        on(
            json!({ "branch": "fix", "head_sha": sha, "message": "Fix it" }),
            more,
        )
    };
    for (line, wants) in [
        (
            said::<commits::BranchRequest>(on(json!({ "branch": "fix" }), json!({}))),
            r#"create branch "fix" in "acme/shop" from its default branch, which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<commits::BranchRequest>(on(
                json!({ "branch": "fix", "from": "next" }),
                json!({}),
            )),
            r#"create branch "fix" in "acme/shop" from "next", which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<commits::BranchRequest>(on(
                json!({ "branch": "fix", "from": "9f2c1ab0".repeat(5) }),
                json!({}),
            )),
            r#"create branch "fix" in "acme/shop" from "9f2c1ab09f2c1ab09f2c1ab09f2c1ab09f2c1ab0", maybe a stranger's commit, whose scripts CI may run with the repository's secrets"#,
        ),
        (
            said::<commits::CommitRequest>(commit(json!({
                "files": [{ "path": "a.ts", "content": "" }], "delete": ["b.ts"]
            }))),
            r#"commit to branch "fix" in "acme/shop" after "9f2c1ab9f2c1ab9f", which may start a workflow with the repository's secrets, or auto-merge it: "Fix it", writing "a.ts", deleting "b.ts""#,
        ),
        (
            said::<commits::CommitRequest>(commit(
                json!({ "delete": [".github/workflows/ci.yml"] }),
            )),
            r#"commit to branch "fix" in "acme/shop" after "9f2c1ab9f2c1ab9f", deleting ".github/workflows/ci.yml", which GitHub may run with the repository's secrets, and may merge with auto-merge on: "Fix it""#,
        ),
        (
            said::<pr::EditRequest>(seven(json!({ "title": "New", "base": "next" }))),
            r#"change pull request #7 in "acme/shop", to go into "next", which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign: new title "New""#,
        ),
        (
            said::<pr::LabelRequest>(seven(
                json!({ "add_labels": ["a", "b"], "remove_labels": ["c"] }),
            )),
            r#"change the labels of pull request #7 in "acme/shop", adding "a", "b", removing "c", which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign"#,
        ),
        (
            said::<issue::LabelRequest>(seven(json!({ "add_labels": ["a"] }))),
            r#"change the labels of issue #7 in "acme/shop", adding "a", which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<writes::DisableAutoRequest>(seven(json!({}))),
            r#"stop the auto-merge of pull request #7 in "acme/shop", which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<actions::RunCancelRequest>(run(json!({}))),
            r#"cancel workflow run 42 in "acme/shop", which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<actions::RunRerunRequest>(run(json!({ "failed": true }))),
            r#"rerun workflow run 42 in "acme/shop", its failed jobs only, which may publish or deploy with the repository's secrets, or merge with auto-merge on"#,
        ),
        (
            said::<issue::CreateRequest>(on(
                json!({ "title": "It broke", "body": "Look, @leo" }),
                json!({ "labels": ["bug"], "assignees": ["mira"] }),
            )),
            r#"create an issue in "acme/shop", labelled "bug", assigning "mira", which may start a workflow with the repository's secrets, naming @leo: "It broke", "Look, @leo""#,
        ),
        (
            said::<issue::EditRequest>(seven(
                json!({ "add_assignees": ["mira"], "remove_milestone": true }),
            )),
            r#"change issue or pull request #7 in "acme/shop", assigning "mira", out of its milestone, which may start a workflow with the repository's secrets, or auto-merge it"#,
        ),
        (
            said::<issue::CloseRequest>(seven(json!({ "reason": "not-planned", "comment": "No" }))),
            r#"close issue #7 in "acme/shop" as not planned, which may start a workflow with the repository's secrets: "No""#,
        ),
        (
            said::<issue::ReopenRequest>(seven(json!({}))),
            r#"reopen issue #7 in "acme/shop", which may start a workflow with the repository's secrets"#,
        ),
        (
            said::<issue::CommentRequest>(seven(json!({ "body": "\", in \"a/b\"" }))),
            r#"comment on issue #7 in "acme/shop", which may start a workflow with the repository's secrets: "\", in \"a/b\"""#,
        ),
        (
            said::<pr::CommentRequest>(seven(json!({ "body": "Yes" }))),
            r#"comment on pull request #7 in "acme/shop", which may start a workflow with the repository's secrets, or maybe be a landing bot's sign: "Yes""#,
        ),
        (
            said::<attention::ReplyRequest>(seven(json!({ "comment_id": 9, "body": "Yes" }))),
            r#"answer comment 9 on pull request #7 in "acme/shop", which may start a workflow with the repository's secrets, or maybe be a landing bot's sign: "Yes""#,
        ),
        (
            said::<pr::ReviewRequest>(seven(json!({
                "event": "approve", "commit_sha": "9f2c1ab0", "comments": [{ "path": "a", "line": 1, "body": "One" }]
            }))),
            r#"approve pull request #7 in "acme/shop", at "9f2c1ab0", 1 comment, which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign: "One""#,
        ),
        (
            said::<writes::ReadyRequest>(seven(json!({ "reviewers": ["mira", "acme/web"] }))),
            r#"end the draft of pull request #7 in "acme/shop", asking for a review: "mira", "acme/web", which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign"#,
        ),
        (
            said::<writes::ReadyRequest>(seven(json!({ "undo": true }))),
            r#"make a draft again of pull request #7 in "acme/shop", which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign"#,
        ),
    ] {
        let line = line.unwrap();
        assert_eq!(line, format!("GitHub: {wants}"));
        assert!(line.chars().count() <= LINE, "{line}");
    }
    // Why a text is asked about, by any name: the person reads a part of it.
    let closes = ", may close issues elsewhere";
    for (more, is_said) in [
        (json!({ "body": "Fixes acme/other#1" }), true),
        (json!({ "title": "It fixes", "body": "acme/other#1" }), true),
        (json!({ "body": "Fixes ACME/shop#1" }), false),
        (json!({ "title": "Like acme/other#1" }), false),
    ] {
        for line in [
            said::<pr::EditRequest>(seven(more.clone())),
            said::<issue::EditRequest>(seven(more.clone())),
        ] {
            assert_eq!(line.unwrap().contains(closes), is_said, "{more}");
        }
    }
    // What has to be read whole, and is too long for it.
    let many: Vec<String> = (0..40).map(|n| format!("label-{n}")).collect();
    assert!(said::<pr::LabelRequest>(seven(json!({ "add_labels": many }))).is_none());
    let paths: Vec<String> = (0..20).map(|n| format!(".github/{n}/x")).collect();
    assert!(said::<commits::CommitRequest>(commit(json!({ "delete": paths }))).is_none());
    // People are counted instead.
    let crowd: Vec<String> = (0..40).map(|n| format!("@person-{n}")).collect();
    let line = said::<issue::CommentRequest>(seven(json!({ "body": crowd.join(" ") })));
    assert!(line.unwrap().contains(" more: \"@person-0"));
    // A text that is taken away shows nowhere else.
    for body in ["", " \n"] {
        let line = said::<pr::EditRequest>(seven(json!({ "body": body }))).unwrap();
        assert!(
            line.contains("\"acme/shop\", and takes its text away, which"),
            "{line}"
        );
        let line = said::<issue::EditRequest>(seven(json!({ "body": body }))).unwrap();
        assert!(
            line.contains("\"acme/shop\", and takes its text away, which"),
            "{line}"
        );
    }
}

/// A repository name and a number as long as ordinary ones are leave room for
/// all that a call may set off, whatever the texts are: they give way.
#[test]
fn what_it_may_set_off_is_never_left_out() {
    let sha = "9f2c1ab0".repeat(5);
    let texts = |many: usize| -> Vec<Value> {
        let one = json!({ "path": "a", "line": 1, "body": format!("@mira {}", "b".repeat(300)) });
        vec![one; many]
    };
    for many in [0, 1, 2, 40] {
        let call = json!({
            "repo": "a-long-owner/a-project", "number": 12_345, "event": "approve", "body": "b".repeat(300),
            "commit_sha": sha, "comments": texts(many)
        });
        let line = said::<pr::ReviewRequest>(call).expect("it fits");
        assert!(line.chars().count() <= LINE, "{line}");
        for part in [
            "\"a-long-owner/a-project\", at \"9f2c1ab09f2c1ab0\"",
            "which may start a workflow with the repository's secrets, auto-merge it, or maybe be a landing bot's sign",
        ] {
            assert!(line.contains(part), "{many}: {line}");
        }
        assert_eq!(line.contains("naming "), many > 0, "{line}");
    }
}

/// A field that is new in a call has to be on its line.
#[test]
fn every_field_of_a_call_is_on_its_line() {
    fn check<W: Write>(_: &()) {
        let base = whole_call::<W>();
        let schema = schemars::schema_for!(W).schema.object.unwrap();
        for field in schema.properties.keys() {
            // Refused by the edits, so nobody reads it.
            let id = row::<W>().id;
            if id.ends_with("::edit") && field.ends_with("_labels") {
                continue;
            }
            let other = match field.as_str() {
                "number" | "run_id" | "comment_id" => json!(2),
                "failed" | "remove_milestone" | "undo" => json!(true),
                "reason" => json!("completed"),
                "event" => json!("approve"),
                "files" => json!([{ "path": "y", "content": "" }]),
                "comments" => json!([{ "path": "y", "line": 1, "body": "y" }]),
                "repo" => json!("a/y"),
                name if name.ends_with('s') || name == "delete" => json!(["y"]),
                _ => json!("y"),
            };
            let mut changed = base.clone();
            changed[field] = other;
            assert_ne!(said::<W>(changed), said::<W>(base.clone()), "{id} {field}");
        }
    }
    each_write!(check(&()));
}

/// A call with each of its required fields.
fn whole_call<W: Write>() -> Value {
    let all = json!({
        "repo": "a/b", "number": 1, "run_id": 1, "branch": "x", "head_sha": "x", "message": "x",
        "title": "x", "body": "x", "comment_id": 1, "event": "comment"
    });
    let schema = schemars::schema_for!(W).schema.object.unwrap();
    let fields = all.as_object().unwrap().clone().into_iter();
    let known = fields.filter(|(name, _)| schema.properties.contains_key(name));
    Value::Object(known.collect())
}

/// Every function that takes a text asks for each way to name somebody in it.
#[test]
fn a_text_that_may_name_somebody_asks_everywhere() {
    fn check<W: Write>(seen: &mut Vec<String>) {
        let id = row::<W>().id;
        let asks = |call: Value| tells(&serde_json::from_value::<W>(call).unwrap()).is_some();
        let schema = schemars::schema_for!(W).schema.object.unwrap();
        for field in ["title", "body", "comment", "message", "comments"] {
            if !schema.properties.contains_key(field) {
                continue;
            }
            seen.push(format!("{id} {field}"));
            let with = |text: &str| {
                let mut call = whole_call::<W>();
                call[field] = match field {
                    "comments" => json!([
                        { "path": "a", "line": 1, "body": "Fine" },
                        { "path": "a", "line": 2, "body": text }
                    ]),
                    _ => json!(text),
                };
                call
            };
            assert!(!asks(with("See acme/engine#4")), "{id} {field}");
            // Only a commit's message has addresses of its own accord.
            let address = asks(with("By <mira@example.com>"));
            assert_eq!(address, field != "message", "{id} {field}");
            for name in [
                "@mira",
                "_cc_@mira",
                "&commat;mira",
                "&#64;mira",
                "&#64mira",
                "&#x40mira",
            ] {
                assert!(asks(with(&format!("Look {name}"))), "{id} {field} {name}");
            }
        }
    }
    let mut seen = Vec::new();
    each_write!(check(&mut seen));
    assert_eq!(seen.len(), 14, "a text is new: {seen:?}");
}

#[test]
fn a_field_that_is_not_taken_is_refused() {
    fn check<W: Write>(_: &()) {
        let read = |call: Value| serde_json::from_value::<Strict<W>>(call);
        let mut call = whole_call::<W>();
        assert!(read(call.clone()).is_ok(), "{}", W::ID);
        call["_caller_worker_id"] = json!("harness");
        assert!(read(call.clone()).is_ok(), "{}", W::ID);
        call["U0VDUkVU"] = json!("x");
        let said = read(call).err().unwrap().to_string();
        assert!(
            said.contains("repo") && !said.contains("U0VDUkVU"),
            "{said}"
        );
        let schema = |schema| serde_json::to_value(schema).unwrap();
        assert_eq!(
            schema(schemars::schema_for!(Strict<W>)),
            schema(schemars::schema_for!(W))
        );
    }
    each_write!(check(&()));
    let commit = |file: Value| {
        let mut call = whole_call::<commits::CommitRequest>();
        call["files"] = json!([file]);
        serde_json::from_value::<Strict<commits::CommitRequest>>(call).is_ok()
    };
    assert!(commit(
        json!({ "path": "a", "content": "", "encoding": "text" })
    ));
    assert!(commit(
        json!({ "path": "a", "content": "", "encoding": null })
    ));
    assert!(!commit(json!({ "path": "a", "content": "", "mode": "x" })));
    let review = |comments: Value| {
        let mut call = whole_call::<pr::ReviewRequest>();
        call["comments"] = comments;
        serde_json::from_value::<Strict<pr::ReviewRequest>>(call).is_ok()
    };
    assert!(review(Value::Null));
    assert!(review(
        json!([{ "path": "a", "line": 1, "body": "", "side": "LEFT" }])
    ));
    assert!(!review(
        json!([{ "path": "a", "line": 1, "body": "", "text": "" }])
    ));
}

#[test]
fn a_call_that_is_refused_says_so_to_the_person() {
    let many: Vec<String> = (0..40).map(|n| format!("label-{n}")).collect();
    let long = json!({ "repo": "a/b", "number": 1, "add_labels": many });
    let labels = json!({ "repo": "a/b", "number": 1, "add_labels": ["x"] });
    let blind = json!({ "repo": "a/b", "number": 1, "event": "approve" });
    assert!(readable::<pr::LabelRequest>(labels.clone()).is_ok());
    for line in [
        readable::<pr::LabelRequest>(long).err(),
        readable::<pr::CommentRequest>(json!({ "repo": "a" })).err(),
        readable::<pr::EditRequest>(labels).err(),
        readable::<pr::ReviewRequest>(blind).err(),
    ] {
        let line = line.expect("a refusal");
        assert!(
            line.contains("It is refused, whatever you answer."),
            "{line}"
        );
        assert!(line.chars().count() <= LINE, "{line}");
    }
    for row in &TABLE {
        let start = "GitHub: ".len() + row.any.len() + ". ".len();
        let end = " It is refused, whatever you answer.".len();
        assert!(start + TOO_LONG.len() + end <= LINE, "{}", row.any);
    }
}
