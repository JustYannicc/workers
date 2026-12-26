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
    let away = call(RELEASE, json!({ "commit": HEAD, "prerelease": true }));
    let line = day.line(&start, nothing, RELEASE, &away).await;
    assert!(
        line.contains(r#", as a prerelease, making its tag at "9f2c1ab000000000", maybe a stranger's commit, which starts "Docs""#),
        "{line}"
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
    // A field that it does not take with the rules.
    let branch = call(RELEASE, json!({ "target": "main" }));
    let (ended, wrote) = day.tried(&start, nothing, RELEASE, &branch).await;
    assert!(ended.unwrap_err().contains("not taken") && !wrote);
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

/// The person is asked seconds after the agent looked for the commit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_has_what_the_look_for_the_commit_saw() {
    let (day, mut start) = a_day(free()).await;
    start["branches"]["shop"]["main"] = json!(HEAD);
    let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
    let run = call(RUN, json!({ "head_sha": HEAD.to_uppercase() }));
    let line = day.line(&start, down, RUN, &run).await;
    assert!(line.contains("run workflow release.yml in"), "{line}");
    assert!(line.contains("which may publish or deploy"), "{line}");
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
            && line.contains(r#"which deploys to "production""#),
        "{line}"
    );
    let odd = call(RUN, json!({ "head_sha": HEAD, "inputs": { "stage": "x" } }));
    let line = day.line(&start, down, RUN, &odd).await;
    assert!(line.contains(REFUSED), "{line}");
    // Another commit was not looked at.
    let other = call(RUN, json!({ "head_sha": OLD }));
    let line = day.line(&start, down, RUN, &other).await;
    assert!(!line.contains("by default"), "{line}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_a_tag_or_a_commit_gives_its_commit() {
    let day = Day::new(json!({})).await;
    day.item(482).await;
    day.change(|s| s["tags"] = json!({ "v1": OLD, "v2": [OLD], "both": OLD, "cart@1.2.0": OLD }));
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
