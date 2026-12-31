//! What a person is always asked about: the lines as they really come out, and that
//! nothing is written when it is no longer as they read it.

use super::*;

/// The newest commit of main.
const TIP: &str = "1111111111111111111111111111111111111111";
const OLD: &str = "5555555555555555555555555555555555555555";
const RUN: &str = "github::workflow::run";
const RELEASE: &str = "github::release::create";
const REVERT: &str = "github::pr::revert";
const DISMISS: &str = "github::pr::dismiss-review";
const REF: &str = "github::ref::view";
const REFUSED: &str = "It is refused, whatever you answer.";
const STARTS: &str = "which may start a workflow with the repository's secrets";

const BY_HAND: &str = "name: Release
on:
  workflow_dispatch:
    inputs:
      version: { required: true }
      environment: { default: production }
      dry_run: { type: boolean, default: false }
jobs: { a: { environment: \"${{ inputs.environment }}\" } }";

/// Of 482: a review by mira.
fn review(state: &mut Value) -> &mut Value {
    let talk = the(state, 482)["talk"].as_array_mut().unwrap();
    talk.iter_mut().find(|t| t["state"] == "APPROVED").unwrap()
}

fn call(id: &str, more: Value) -> Value {
    let one = match id {
        RUN => {
            json!({ "workflow": "release.yml", "ref": "main", "head_sha": TIP, "inputs": { "version": "2.4.0" } })
        }
        RELEASE => {
            json!({ "tag": "v2.4.0", "commit": TIP, "title": "Release 2.4", "notes": "The shop waits for the warehouse now." })
        }
        REVERT => json!({ "number": 475 }),
        _ => {
            json!({ "number": 482, "review_id": 9003, "author": "mira", "state": "approved", "message": "It was for the version before." })
        }
    };
    let mut one = on_shop(one, json!({}));
    for (name, value) in more.as_object().unwrap() {
        one[name] = value.clone();
    }
    one
}

const ALL: [&str; 4] = [RUN, RELEASE, REVERT, DISMISS];

async fn a_day(rules: Value) -> (Day, Value) {
    let (day, mut start) = a_day_with(rules).await;
    start["workflows"] = json!({
        "ci.yml": "name: CI\non: { push: { branches: [main] }, pull_request: }",
        "docs.yml": "name: Docs\non: { push: { tags: ['v*'] } }",
        "publish.yml": "name: Publish\non: release",
        "release.yml": BY_HAND,
    });
    assert_eq!(review(&mut start)["fullDatabaseId"], "9003");
    (day, start)
}

fn free() -> Value {
    json!({ "ask": [], "refuse": [] })
}

impl Day {
    async fn line(
        &self,
        start: &Value,
        with: impl FnOnce(&mut Value),
        id: &str,
        call: &Value,
    ) -> String {
        self.change(|s| {
            *s = start.clone();
            with(s);
        });
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = self.call(&format!("{id}::describe"), held).await;
        let line = said["summary"].as_str().unwrap().to_string();
        assert!(line.chars().count() <= 256, "{line}");
        println!("LINE [{}] {line}", line.chars().count());
        line
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_person_reads_what_it_does() {
    let (day, start) = a_day(free()).await;
    let nothing = |_: &mut Value| {};
    let run = r#"GitHub: run workflow "Release" (release.yml) in "acme/shop", on "main", at "1111111111111111", with "#;
    for (more, wants) in [
        (
            json!({}),
            r#"version="2.4.0", by default environment="production", dry_run="false", which deploys to "production""#,
        ),
        (
            json!({ "inputs": { "version": "2.4.0", "environment": "staging" } }),
            r#"environment="staging", version="2.4.0", by default dry_run="false", which deploys to "staging""#,
        ),
    ] {
        let line = day.line(&start, nothing, RUN, &call(RUN, more)).await;
        assert_eq!(line, format!("{run}{wants}"));
    }
    // A pull request of that commit waits for its checks.
    let auto = |s: &mut Value| {
        s["branches"]["shop"]["main"] = json!(HEAD);
        the(s, 482)["auto"] = json!("SQUASH");
    };
    let of_it = call(RUN, json!({ "head_sha": HEAD }));
    let line = day.line(&start, auto, RUN, &of_it).await;
    assert!(
        line.ends_with(", which deploys to \"production\", and auto-merge may merge then"),
        "{line}"
    );
    let texts = r#": "Release 2.4", "The shop waits for the warehouse now.""#;
    let new = r#"GitHub: publish release "v2.4.0" in "acme/shop""#;
    let line = day
        .line(&start, nothing, RELEASE, &call(RELEASE, json!({})))
        .await;
    assert_eq!(
        line,
        format!(
            r#"{new}, as the latest, making its tag at "1111111111111111", which starts "Docs", "Publish"{texts}"#
        )
    );
    // An annotated tag, by the commit behind it.
    let tagged = |s: &mut Value| s["tags"] = json!({ "v2.4.0": [OLD] });
    let old = call(RELEASE, json!({ "commit": OLD, "latest": false }));
    assert_eq!(
        day.line(&start, tagged, RELEASE, &old).await,
        format!(
            r#"{new}, not as the latest, for its tag at "5555555555555555", which starts "Publish"{texts}"#
        )
    );
    let draft = call(RELEASE, json!({ "draft": true }));
    assert_eq!(
        day.line(&start, nothing, RELEASE, &draft).await,
        format!(
            r#"GitHub: draft release "v2.4.0" in "acme/shop", whose tag comes with publishing it, at "1111111111111111", which starts nothing{texts}"#
        )
    );
    // By the branch that has it, where the default one does not.
    let away = json!({ "commit": HEAD, "branch": "warehouse-backoff", "prerelease": true });
    let line = day
        .line(&start, nothing, RELEASE, &call(RELEASE, away))
        .await;
    assert_eq!(
        line,
        format!(
            r#"{new}, as a prerelease, making its tag at "9f2c1ab000000000" of "warehouse-backoff", which starts "Docs", "Publish"{texts}"#
        )
    );
    let title = the(&mut start.clone(), 475)["title"]
        .as_str()
        .unwrap()
        .to_string();
    let back = format!(
        r#"GitHub: open a pull request in "acme/shop" that takes #475 "{title}" back out of "main""#
    );
    let line = day
        .line(&start, nothing, REVERT, &call(REVERT, json!({})))
        .await;
    assert_eq!(line, format!("{back}, {STARTS}"));
    let quiet =
        |s: &mut Value| s["workflows"] = json!({ "ci.yml": "on: { push: { branches: [main] } }" });
    let line = day
        .line(&start, quiet, REVERT, &call(REVERT, json!({})))
        .await;
    assert_eq!(line, back);

    let of = r#"of "mira" on pull request #482 "Retry warehouse-api with backoff" in "acme/shop""#;
    let line = day
        .line(&start, nothing, DISMISS, &call(DISMISS, json!({})))
        .await;
    assert_eq!(
        line,
        format!(
            r#"GitHub: dismiss the approval {of}, which may need another one then: "It was for the version before.""#
        )
    );
    let asks = |s: &mut Value| review(s)["state"] = json!("CHANGES_REQUESTED");
    let changes = call(
        DISMISS,
        json!({ "state": "changes_requested", "message": "All of it is done." }),
    );
    let start_of = format!("GitHub: dismiss the request for changes {of}");
    let end = r#": "All of it is done.""#;
    let line = day.line(&start, asks, DISMISS, &changes).await;
    assert_eq!(
        line,
        format!("{start_of}, which may be free to merge then{end}")
    );
    let auto = |s: &mut Value| {
        asks(s);
        the(s, 482)["auto"] = json!("SQUASH");
    };
    let line = day.line(&start, auto, DISMISS, &changes).await;
    assert_eq!(
        line,
        format!("{start_of}, and auto-merge may merge it then{end}")
    );
    let listens = |s: &mut Value| {
        auto(s);
        s["workflows"]["bot.yml"] = json!("on: pull_request_review");
    };
    let line = day.line(&start, listens, DISMISS, &changes).await;
    assert_eq!(
        line,
        format!(
            "{start_of}, and auto-merge may merge it then, and may start a workflow with the repository's secrets{end}"
        )
    );
    // Something else holds it back too.
    let conflicts = |s: &mut Value| {
        asks(s);
        the(s, 482)["conflicts"] = json!(true);
    };
    let line = day.line(&start, conflicts, DISMISS, &changes).await;
    assert_eq!(line, format!("{start_of}{end}"));

    for id in ALL {
        let describer = format!("{id}::describe");
        assert_eq!(day.engine.metadata_of(id)["approval_describe"], describer);
        assert_eq!(day.engine.metadata_of(&describer)["read_only"], true);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_yes_it_does_what_the_line_said() {
    let (day, start) = a_day(free()).await;
    for id in ALL {
        day.runs_it(&start, |_| {}, id, &call(id, json!({}))).await;
        let ran = day.runs().pop().unwrap().to_string();
        let wants = match id {
            RUN => r#""--ref","main","-f","version=2.4.0""#,
            RELEASE => r#""--latest=true","--target","1111111111111111111111111111111111111111""#,
            REVERT => r#""pr","revert","475""#,
            _ => "pulls/482/reviews/9003/dismissals",
        };
        assert!(ran.contains(wants), "{ran}");
    }
    let away = json!({ "commit": HEAD, "branch": "warehouse-backoff" });
    day.runs_it(&start, |_| {}, RELEASE, &call(RELEASE, away))
        .await;
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(&format!(r#""--target","{HEAD}""#)), "{ran}");
    let tagged = |s: &mut Value| s["tags"] = json!({ "v2.4.0": TIP });
    let old = call(RELEASE, json!({ "latest": false }));
    day.runs_it(&start, tagged, RELEASE, &old).await;
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(r#""--latest=false","--verify-tag""#), "{ran}");
    assert!(!ran.contains("--target"), "{ran}");
}

/// Each is refused before anything is written, and the line says so beforehand.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_not_as_the_person_read_it_is_refused() {
    let (day, start) = a_day(free()).await;
    type With = fn(&mut Value);
    let nothing: With = |_| {};
    let rows: Vec<(&str, With, Value, &str)> = vec![
        (
            RUN,
            |s| s["branches"]["shop"]["main"] = json!(OLD),
            json!({}),
            "head_moved",
        ),
        (
            RUN,
            |s| s["tags"] = json!({ "main": TIP }),
            json!({}),
            "ambiguous_ref",
        ),
        (
            RUN,
            |s| s["switched_off"] = json!(["release.yml"]),
            json!({}),
            "switched_off",
        ),
        (RUN, nothing, json!({ "ref": "no/such" }), "no_such_ref"),
        (
            RUN,
            nothing,
            json!({ "workflow": "none.yml" }),
            "no_such_workflow",
        ),
        (RUN, nothing, json!({ "workflow": "ci.yml" }), "not_by_hand"),
        (
            RUN,
            nothing,
            json!({ "inputs": { "version": "2", "stage": "x" } }),
            "unknown_input",
        ),
        (RUN, nothing, json!({ "inputs": {} }), "input_missing"),
        (RUN, nothing, json!({ "ref": null }), "no_ref"),
        (RUN, nothing, json!({ "head_sha": null }), "no_commit"),
        (
            RELEASE,
            |s| s["tags"] = json!({ "v2.4.0": OLD }),
            json!({}),
            "tag_moved",
        ),
        (
            RELEASE,
            |s| s["releases"] = json!({ "v2.4.0": { "isDraft": false } }),
            json!({}),
            "already_released",
        ),
        (
            RUN,
            |s| s["tags"] = json!({ "odd": [null] }),
            json!({ "ref": "odd" }),
            "no_such_commit",
        ),
        (
            RUN,
            nothing,
            json!({ "inputs": { "version": "1", "Version": "2" } }),
            "input_twice",
        ),
        (
            RELEASE,
            |s| s["tags"] = json!({ "v2.4.0": [null] }),
            json!({}),
            "tag_unread",
        ),
        (RELEASE, nothing, json!({ "commit": HEAD }), "not_in_branch"),
        (
            RELEASE,
            nothing,
            json!({ "commit": HEAD, "draft": true }),
            "not_in_branch",
        ),
        (
            RELEASE,
            nothing,
            json!({ "commit": HEAD, "branch": "main" }),
            "not_in_branch",
        ),
        (
            RELEASE,
            nothing,
            json!({ "branch": "warehouse-backoff" }),
            "not_in_branch",
        ),
        (
            RELEASE,
            nothing,
            json!({ "branch": "no/such" }),
            "not_in_branch",
        ),
        (
            RELEASE,
            |s| s["tags"] = json!({ "v1": TIP }),
            json!({ "branch": "v1" }),
            "not_in_branch",
        ),
        (
            RELEASE,
            nothing,
            json!({ "branch": "refs/pull/482/head" }),
            "not_in_branch",
        ),
        (
            RELEASE,
            |s| s["tags"] = json!({ "v2.4.0": TIP }),
            json!({ "branch": "main" }),
            "has_tag",
        ),
        // GitHub answers nothing at all when it has no such commit to compare.
        (
            RELEASE,
            nothing,
            json!({ "commit": "e".repeat(40), "branch": "main" }),
            "no_such_commit",
        ),
        (RELEASE, nothing, json!({ "target": "main" }), "no_target"),
        (
            RELEASE,
            nothing,
            json!({ "commit": "e".repeat(40) }),
            "no_such_commit",
        ),
        (RELEASE, nothing, json!({ "commit": null }), "no_commit"),
        (
            RELEASE,
            nothing,
            json!({ "draft": true, "latest": true }),
            "not_latest",
        ),
        (
            RELEASE,
            nothing,
            json!({ "tag": "v".repeat(230) }),
            "too_long",
        ),
        (REVERT, nothing, json!({ "number": 482 }), "not_merged"),
        (REVERT, nothing, json!({ "number": 478 }), "is_an_issue"),
        (
            DISMISS,
            |s| review(s)["state"] = json!("DISMISSED"),
            json!({}),
            "review_changed",
        ),
        (
            DISMISS,
            nothing,
            json!({ "author": "leo" }),
            "review_changed",
        ),
        (
            DISMISS,
            nothing,
            json!({ "state": "changes_requested" }),
            "review_changed",
        ),
        (
            DISMISS,
            nothing,
            json!({ "review_id": 1 }),
            "no_such_review",
        ),
        (DISMISS, nothing, json!({ "author": null }), "no_author"),
        (DISMISS, nothing, json!({ "state": null }), "no_state"),
    ];
    for (id, with, more, wants) in rows {
        let call = call(id, more);
        let (ended, wrote) = day.tried(&start, with, id, &call).await;
        let said = ended.expect_err(wants);
        assert!(
            said.contains(wants) && !wrote,
            "{id} {call}: {said}, {wrote}"
        );
        let line = day.line(&start, with, id, &call).await;
        assert!(line.contains(REFUSED), "{wants}: {line}");
    }
    // It says what to do instead.
    let branch = call(RELEASE, json!({ "target": "main" }));
    let (ended, _) = day.tried(&start, nothing, RELEASE, &branch).await;
    assert!(ended.unwrap_err().contains("name the commit in `commit`"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_written_where_the_lists_refuse_it_or_nobody_knows_where() {
    for (ask, refuse, wants) in [
        (json!([]), json!(["acme/shop"]), Some("takes_none")),
        (json!([]), json!(["acme/gone"]), Some("rules_unreadable")),
        (json!(["acme/shop"]), json!([]), None),
    ] {
        let (day, start) = a_day(json!({ "ask": ask, "refuse": refuse })).await;
        for id in ALL {
            let call = call(id, json!({}));
            let Some(wants) = wants else {
                day.runs_it(&start, |_| {}, id, &call).await;
                continue;
            };
            let (ended, wrote) = day.tried(&start, |_| {}, id, &call).await;
            let said = ended.expect_err(id);
            assert!(said.contains(wants) && !wrote, "{id}: {said}");
            if wants == "takes_none" {
                let line = day.line(&start, |_| {}, id, &call).await;
                assert!(line.contains(REFUSED), "{line}");
            }
        }
    }
    let (day, start) = a_day(free()).await;
    for id in ALL {
        let old = call(id, json!({ "repo": "acme/old-shop" }));
        let (ended, wrote) = day.tried(&start, |_| {}, id, &old).await;
        let said = ended.expect_err(id);
        assert!(said.contains("moved") && !wrote, "{id}: {said}");
        let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
        let (ended, wrote) = day.tried(&start, down, id, &call(id, json!({}))).await;
        assert!(ended.is_err() && !wrote, "{id}");
        let hidden = |s: &mut Value| s["withheld_parts"] = json!(["r0.id"]);
        let (ended, wrote) = day.tried(&start, hidden, id, &call(id, json!({}))).await;
        let said = ended.expect_err(id);
        assert!(said.contains("github_error") && !wrote, "{id}: {said}");
    }
}

/// GitHub is down, too slow, or keeps a part back: the line says the worst, or that
/// nobody knows, and leaves nothing out in silence.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_nobody_could_look_up_is_said() {
    let (day, mut start) = a_day(free()).await;
    // All that a look could take back.
    start["workflows"] = json!({ "release.yml": BY_HAND });
    let rows: [(&str, Value, &str, &[&str]); 5] = [
        (
            RUN,
            json!({}),
            r#"GitHub: run workflow release.yml in "acme/shop", on branch or tag "main", at "1111111111111111", with version="2.4.0", defaults unknown, which may publish or deploy with the repository's secrets, and auto-merge may merge then"#,
            &["r0.at", "r0.default", "r0.branch", "r0.pulls"],
        ),
        (
            RELEASE,
            json!({}),
            r#"GitHub: publish release "v2.4.0" in "acme/shop", as the latest, maybe making its tag at "1111111111111111", which may start a workflow with the repository's secrets: "Release 2.4", "#,
            &[
                "r0.at",
                "r0.default",
                "r0.tag",
                "r0.release",
                "r0.defaultBranchRef",
            ],
        ),
        (
            REVERT,
            json!({}),
            r#"GitHub: open a pull request in "acme/shop" that takes #475 back out of an unknown branch, which may start a workflow with the repository's secrets"#,
            &["r0.item.files", "r0.item.baseRef", "r0.default"],
        ),
        (
            DISMISS,
            json!({}),
            r#"GitHub: dismiss the approval of "mira" on pull request #482 in "acme/shop", which may need another one then, and may start a workflow with the repository's secrets: "It was for the version before.""#,
            &["r0.item.reviewDecision", "r0.item.commits", "r0.default"],
        ),
        (
            DISMISS,
            json!({ "state": "changes_requested" }),
            r#"GitHub: dismiss the request for changes of "mira" on pull request #482 in "acme/shop", and auto-merge may merge it then, and may start a workflow with the repository's secrets: "It was for the "#,
            &[
                "r0.item.autoMergeRequest",
                "r0.item.mergeStateStatus",
                "r0.item.latestOpinionatedReviews",
            ],
        ),
    ];
    for (id, more, wants, parts) in rows {
        let call = call(id, more);
        let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
        let line = day.line(&start, down, id, &call).await;
        assert!(line.starts_with(wants), "down: {line}");
        for part in parts {
            let half = |s: &mut Value| s["withheld_parts"] = json!([part]);
            let line = day.line(&start, half, id, &call).await;
            assert!(line.starts_with(wants), "{part}: {line}");
            // And nothing is written then.
            let (ended, wrote) = day.tried(&start, half, id, &call).await;
            let said = ended.expect_err(id);
            assert!(said.contains("github_error") && !wrote, "{part}: {said}");
        }
        day.change(|s| *s = start.clone());
        let slow = day.folder.path().join("slow");
        std::fs::write(&slow, "2").unwrap();
        let held = json!({ "arguments": call });
        let said = day.call(&format!("{id}::describe"), held).await;
        std::fs::remove_file(&slow).unwrap();
        let line = said["summary"].as_str().unwrap();
        assert!(line.starts_with(wants), "late: {line}");
    }
}

/// Only who can write there holds a pull request back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_review_of_a_passer_by_hides_nothing() {
    let (day, start) = a_day(free()).await;
    let changes = call(DISMISS, json!({ "state": "changes_requested" }));
    for (is_reader, says) in [(false, false), (true, true)] {
        let both = |s: &mut Value| {
            let mut other = review(s).clone();
            review(s)["state"] = json!("CHANGES_REQUESTED");
            other["state"] = json!("CHANGES_REQUESTED");
            other["author"] = json!("leo");
            other["fullDatabaseId"] = json!("9999");
            the(s, 482)["talk"].as_array_mut().unwrap().push(other);
            if is_reader {
                s["readers"] = json!(["leo"]);
            }
        };
        let line = day.line(&start, both, DISMISS, &changes).await;
        assert_eq!(line.contains("may be free to merge then"), says, "{line}");
    }
}

/// The person is asked seconds after the agent looked for the commit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_has_what_the_look_for_the_commit_saw() {
    let (day, mut start) = a_day(free()).await;
    start["branches"]["shop"]["main"] = json!(HEAD);
    let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
    let run = call(RUN, json!({ "head_sha": HEAD.to_uppercase() }));
    let line = day.line(&start, down, RUN, &run).await;
    assert!(line.contains("run workflow release.yml in"), "{line}");
    assert!(
        line.contains(", defaults unknown, which may publish or deploy"),
        "{line}"
    );
    let bare = day
        .line(&start, down, DISMISS, &call(DISMISS, json!({})))
        .await;
    assert!(
        bare.contains(r#"of "mira" on pull request #482 in"#),
        "{bare}"
    );

    day.change(|s| *s = start.clone());
    day.call(REF, json!({ "repo": "ACME/Shop", "ref": "main" }))
        .await;
    let line = day.line(&start, down, RUN, &run).await;
    assert!(
        line.contains(r#"at "9f2c1ab000000000", "#)
            && line.contains(r#"by default environment="production""#)
            && line.contains(
                r#"which deploys to "production", and may publish, and auto-merge may merge then"#
            ),
        "{line}"
    );
    let odd = call(RUN, json!({ "head_sha": HEAD, "inputs": { "stage": "x" } }));
    let line = day.line(&start, down, RUN, &odd).await;
    assert!(line.contains(REFUSED), "{line}");
    // Another commit was not looked at.
    let other = call(RUN, json!({ "head_sha": OLD }));
    let line = day.line(&start, down, RUN, &other).await;
    assert!(line.contains(", defaults unknown, "), "{line}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_a_tag_or_a_commit_gives_its_commit() {
    let day = Day::new(json!({})).await;
    day.item(482).await;
    day.change(|s| {
        s["tags"] = json!({ "v1": OLD, "v2": [OLD], "both": OLD, "cart@1.2.0": OLD, "odd": [null] })
    });
    day.change(|s| s["branches"] = json!({ "shop": { "main": TIP, "both": HEAD } }));
    let view = |of: &str| json!({ "repo": "ACME/Shop", "ref": of });
    for (of, kind, commit, is_default) in [
        ("main", "branch", TIP, true),
        ("refs/heads/main", "branch", TIP, true),
        ("v1", "tag", OLD, false),
        ("v2", "tag", OLD, false),
        ("cart@1.2.0", "tag", OLD, false),
        ("refs/tags/both", "tag", OLD, false),
        ("refs/heads/both", "branch", HEAD, false),
        (OLD, "commit", OLD, false),
    ] {
        let got = day.call(REF, view(of)).await;
        let wants = json!({ "repo": "acme/shop", "kind": kind, "commit": commit, "is_default": is_default });
        assert_eq!(got, wants, "{of}");
    }
    for (of, wants) in [
        ("both", "ambiguous_ref"),
        ("no/such", "not_found"),
        ("odd", "no_commit"),
        ("HEAD", "not_found"),
        ("main:src", "invalid_ref"),
        ("main~1", "invalid_ref"),
        ("main@{1}", "invalid_ref"),
        ("", "invalid_ref"),
    ] {
        day.refused_as(wants, REF, view(of)).await;
    }
    // Without the flag the four are as they were.
    for id in ALL {
        assert!(!day.engine.has(&format!("{id}::describe")), "{id}");
        assert_eq!(day.engine.metadata_of(id)["approval_describe"], Value::Null);
    }
    day.call(
        RELEASE,
        on_shop(json!({ "tag": "v3", "target": "main" }), json!({})),
    )
    .await;
    day.call(RUN, on_shop(json!({ "workflow": "ci.yml" }), json!({})))
        .await;
}
