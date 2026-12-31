//! `github::pr::merge` with `--repository-rules`, over the real binary.

use super::*;

const OPEN: &str = "github::pr::merge";
const ANY: &str = "github::pr::merge-any";
const NEXT: &str = "eeeeeee000000000000000000000000000000000";
/// The branch it goes into, now, and where the two split off.
const TIP: &str = "1111111111111111111111111111111111111111";
const SINCE: &str = "5555555555555555555555555555555555555555";

fn call(more: Value) -> Value {
    let call = json!({ "number": 482, "method": "squash", "head_sha": HEAD });
    on_shop(call, more)
}

/// Nobody says which commit it is about.
fn blind(more: Value) -> Value {
    on_shop(json!({ "number": 482, "method": "squash" }), more)
}

/// As a person read it.
fn read_as(more: Value) -> Value {
    also(&call(json!({ "base": "main" })), more)
}

/// A day with these lists, and nothing left open on #482, which is ana's.
async fn a_day(rules: Value) -> (Day, Value) {
    let config = json!({ "repository_rules": rules, "allowed_hosts": ["ghe.example.com"] });
    let day = Day::with(config, &RULES).await;
    day.item(482).await;
    day.change(|s| {
        is_mine(s);
        s["moved"] = json!({ "old-shop": "shop" });
        s["workflows"] = json!({ "ci.yml": "on: [push, pull_request]" });
        let item = the(s, 482);
        item["author"] = json!("ana");
        for check in item["checks"].as_array_mut().unwrap() {
            check["conclusion"] = json!("SUCCESS");
        }
    });
    let start = read(&day.state());
    (day, start)
}

fn listed() -> Value {
    json!({ "ask": [], "refuse": ["acme/docs"] })
}

fn with_a_bot() -> Value {
    json!({ "ask": [], "refuse": ["acme/docs"], "queue": [
        { "repository": "Acme/Shop", "label": "inventory-land", "comment": "Queued to land at {head}." }
    ] })
}

/// One thing of #482 is another.
fn but(field: &str, value: Value) -> impl FnOnce(&mut Value) {
    let field = field.to_string();
    move |s| the(s, 482)[field] = value
}

impl Day {
    /// The last merge that gh was asked for.
    fn merged_with(&self) -> Vec<String> {
        let runs = self.runs();
        let last = runs.iter().rfind(|run| run[0] == "pr" && run[1] == "merge");
        serde_json::from_value(last.expect("a merge").clone()).unwrap()
    }

    async fn stays_open(
        &self,
        start: &Value,
        with: impl FnOnce(&mut Value),
        id: &str,
        call: &Value,
    ) -> String {
        let (ended, _) = self.tried(start, with, id, call).await;
        let state = the(&mut read(&self.state()), 482)["state"].clone();
        assert_eq!(state, "OPEN", "{id} {call} merged it: {ended:?}");
        ended.expect_err(id)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_merges_what_it_looked_at_where_nobody_else_can_write() {
    let (day, start) = a_day(listed()).await;
    for call in [
        call(json!({})),
        read_as(json!({})),
        call(json!({ "repo": "ACME/old-shop", "auto": false })),
        call(json!({ "delete_branch": true })),
    ] {
        day.runs_it(&start, |_| {}, OPEN, &call).await;
        let ran = day.merged_with();
        // Exactly that commit.
        let at = ran.iter().position(|flag| flag == "--match-head-commit");
        assert_eq!(ran[at.expect("a commit") + 1], HEAD, "{ran:?}");
        assert!(ran.contains(&"acme/shop".to_string()), "{ran:?}");
        assert!(!ran.iter().any(|flag| flag.contains("admin")), "{ran:?}");
        assert_eq!(the(&mut read(&day.state()), 482)["state"], "MERGED");
    }
    // The commit has to be named, in both functions, and whole.
    for (id, code) in [(OPEN, "head_needed"), (ANY, "no_commit")] {
        let base = blind(json!({ "base": "main" }));
        let said = day.stays_open(&start, |_| {}, id, &base).await;
        assert!(
            said.contains(code) && said.contains("card.pr.head_sha"),
            "{said}"
        );
        let short = blind(json!({ "base": "main", "head_sha": &HEAD[..12] }));
        day.stays_open(&start, |_| {}, id, &short).await;
        let old = blind(json!({ "base": "main", "head_sha": NEXT }));
        let said = day.stays_open(&start, |_| {}, id, &old).await;
        assert!(said.contains("head_moved"), "{said}");
    }
    day.runs_it(&start, |_| {}, OPEN, &call(json!({}))).await;
    // It is in already: gh says so, as it did without the rules.
    let again = day.call(OPEN, call(json!({}))).await;
    assert_eq!(again["unchanged"], true, "{again}");
}

/// Proven at the moment of the merge, and not by a list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn where_others_can_write_a_person_is_asked() {
    let (day, start) = a_day(listed()).await;
    let both = json!(["ana", "leo"]);
    for (change, word) in [
        (
            json!({ "owner": "O_acme" }),
            "not the signed-in account's own",
        ),
        (
            json!({ "owner": "U_leo", "access": both }),
            "not the signed-in account's own",
        ),
        (json!({ "access": both }), "others can write"),
        (json!({ "access": ["leo"] }), "does not say who can write"),
        (json!({ "invited": [{ "id": 1 }] }), "somebody is invited"),
        (json!({ "invited": "hidden" }), "somebody is invited"),
        // Who is invited says yes in between.
        (
            json!({ "invited": [{ "id": 1 }], "joins": true }),
            "can write",
        ),
        (
            json!({ "withheld_parts": ["r0.collaborators"] }),
            "kept a part",
        ),
    ] {
        let with = |s: &mut Value| {
            let more = change.as_object().unwrap().clone();
            s.as_object_mut().unwrap().extend(more);
        };
        let said = day.stays_open(&start, with, OPEN, &call(json!({}))).await;
        assert!(
            said.contains("ask_first") && said.contains(word),
            "{word}: {said}"
        );
        day.runs_it(&start, with, ANY, &read_as(json!({}))).await;
    }
    // Who only reads changes nothing.
    let reads = |s: &mut Value| {
        s["access"] = both.clone();
        s["readers"] = json!(["leo"]);
    };
    day.runs_it(&start, reads, OPEN, &call(json!({}))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whatever_is_open_is_left_to_a_person() {
    let (day, start) = a_day(listed()).await;
    let asks = async |with: &dyn Fn(&mut Value), more: Value, word: &str| {
        let said = day.stays_open(&start, |s| with(s), OPEN, &call(more)).await;
        assert!(said.contains("ask_first") && said.contains(ANY), "{said}");
        assert!(said.contains(word), "{word}: {said}");
        // Both values that the other one needs.
        assert!(
            said.contains("base \\\"main\\\"") || said.contains("base \"main\""),
            "{said}"
        );
        assert!(said.contains(HEAD), "{said}");
    };
    let set =
        |field: &'static str, value: Value| move |s: &mut Value| the(s, 482)[field] = value.clone();
    asks(&|s| s["owner"] = json!("O_acme"), json!({}), "own").await;
    asks(&set("author", json!("leo")), json!({}), "did not open it").await;
    // Where nobody has to review, it holds nothing back at GitHub.
    let changes = |s: &mut Value| {
        the(s, 482)["decision"] = json!("CHANGES_REQUESTED");
        the(s, 482)["merge_state"] = json!("CLEAN");
    };
    asks(&changes, json!({}), "review").await;
    // The checks are of a run for another branch, or may be of another base.
    let theirs = |s: &mut Value| {
        for check in the(s, 482)["checks"].as_array_mut().unwrap() {
            check["branch"] = json!("other");
        }
    };
    asks(&theirs, json!({}), "for its branch").await;
    let sent = |s: &mut Value| {
        let talk = the(s, 482)["talk"].as_array_mut().unwrap();
        talk.push(
            json!({ "__typename": "BaseRefChangedEvent", "createdAt": "2026-12-18T14:00:00Z" }),
        );
    };
    asks(&sent, json!({}), "another branch").await;
    let earlier = |s: &mut Value| {
        the(s, 481)["head"] = json!("warehouse-backoff");
        the(s, 481)["state"] = json!("CLOSED");
    };
    asks(&earlier, json!({}), "another pull request").await;
    // Opened just now, by GitHub's clock.
    for opened in ["2026-12-18T17:25:30Z", "2026-12-18T18:00:00Z"] {
        let new = set("createdAt", json!(opened));
        asks(&new, json!({}), "less than a minute").await;
    }
    asks(
        &|s| s["clockless"] = json!(true),
        json!({}),
        "less than a minute",
    )
    .await;
    asks(&set("merge_queue", json!(true)), json!({}), "queue").await;
    asks(&set("checks", json!([])), json!({}), "no check ran").await;
    let failed = |s: &mut Value| {
        the(s, 482)["checks"][4]["conclusion"] = json!("FAILURE");
        the(s, 482)["merge_state"] = json!("UNSTABLE");
    };
    asks(&failed, json!({}), "e2e phone").await;
    let going = |s: &mut Value| {
        the(s, 482)["checks"][4]["seconds"] = json!(400_000_000);
        the(s, 482)["merge_state"] = json!("UNSTABLE");
    };
    asks(&going, json!({}), "try again later").await;
    for again in ["ReopenedEvent", "ReadyForReviewEvent"] {
        let now = |s: &mut Value| {
            let talk = the(s, 482)["talk"].as_array_mut().unwrap();
            talk.push(json!({ "__typename": again, "createdAt": "2026-12-18T17:25:30Z" }));
        };
        asks(&now, json!({}), "less than a minute").await;
    }
    let closes = |s: &mut Value| the(s, 482)["body"] = json!("Fixes acme/engine#12");
    asks(&closes, json!({}), "closes issues in other repositories").await;
    let tied = |s: &mut Value| the(s, 482)["closes"] = json!(["billing#212"]);
    asks(&tied, json!({}), "closes issues in other repositories").await;
    let message = |s: &mut Value| {
        s["compared"] = json!({ "messages": ["One", "Fixes acme/engine#12", "Two"] })
    };
    asks(&message, json!({}), "closes issues in other repositories").await;
    // Another one goes into its branch.
    let into = |s: &mut Value| the(s, 481)["base"] = json!("warehouse-backoff");
    let delete = json!({ "delete_branch": true });
    asks(&into, delete, "needs the branch").await;
    let host = call(json!({ "repo": "ghe.example.com/acme/shop" }));
    let said = day.stays_open(&start, |_| {}, OPEN, &host).await;
    assert!(said.contains("ask_first"), "{said}");
    // What GitHub leaves out.
    for part in [
        "viewer",
        "r0",
        "r0.owner",
        "r0.item",
        "r0.item.author",
        "r0.item.commits",
        "r0.item.headRefOid",
        "r0.item.baseRefName",
        "r0.item.mergeStateStatus",
        "r0.item.mergeable",
        "r0.item.reviewDecision",
        "r0.item.isMergeQueueEnabled",
        "r0.item.headRepository",
    ] {
        let without = |s: &mut Value| s["withheld_parts"] = json!([part]);
        day.stays_open(&start, without, OPEN, &call(json!({})))
            .await;
    }
    for id in [OPEN, ANY] {
        let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
        let said = day.stays_open(&start, down, id, &read_as(json!({}))).await;
        assert!(said.contains("offline"), "{said}");
    }
}

/// A pull request that no workflow looks at has no check, and waits for none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn where_no_workflow_listens_no_check_is_needed() {
    let (day, start) = a_day(listed()).await;
    let none = |flow: &str| {
        let flow = flow.to_string();
        move |s: &mut Value| {
            the(s, 482)["checks"] = json!([]);
            s["workflows"] = json!({ "ci.yml": flow, "nightly.yml": "on: workflow_dispatch" });
        }
    };
    let elsewhere = "on: { pull_request: { paths: ['server/**'] } }";
    let here = "on: { pull_request: { paths: ['inventory/**'] } }";
    for quiet in [
        elsewhere,
        "on: { pull_request: { branches: [next] } }",
        "on: { push: { branches: [main] } }",
    ] {
        day.runs_it(&start, none(quiet), OPEN, &call(json!({})))
            .await;
    }
    let off = |s: &mut Value| {
        none(here)(s);
        s["switched_off"] = json!(["ci.yml"]);
    };
    day.runs_it(&start, off, OPEN, &call(json!({}))).await;
    let without = |s: &mut Value| {
        none(here)(s);
        s["workflows"] = Value::Null;
    };
    day.runs_it(&start, without, OPEN, &call(json!({}))).await;
    // It was sent here from another branch, for which nothing was checked either.
    let sent = |s: &mut Value| {
        none(elsewhere)(s);
        let talk = the(s, 482)["talk"].as_array_mut().unwrap();
        talk.push(
            json!({ "__typename": "BaseRefChangedEvent", "createdAt": "2026-12-18T14:00:00Z" }),
        );
    };
    day.runs_it(&start, sent, OPEN, &call(json!({}))).await;
    for listens in [here, "on: push", "on: pull_request_target", "on: 7"] {
        let said = day
            .stays_open(&start, none(listens), OPEN, &call(json!({})))
            .await;
        assert!(
            said.contains("ask_first") && said.contains("no check ran"),
            "{said}"
        );
    }
    // The workflows of what it brings count, and those of where it goes.
    for at in [HEAD, TIP] {
        let there = |s: &mut Value| {
            none(elsewhere)(s);
            s["workflows_at"] = json!({ at: { "new.yml": "on: pull_request" } });
            // That the folder is another one asks by itself.
            s["roots"] = json!({ HEAD: { ".github": "g" }, TIP: { ".github": "g" } });
        };
        let said = day.stays_open(&start, there, OPEN, &call(json!({}))).await;
        assert!(said.contains("no check ran"), "{at}: {said}");
    }
}

/// With `[skip ci]` in the message the tests don't start, and a labeler still does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_workflow_is_no_stand_in_for_the_one_that_never_ran() {
    let (day, start) = a_day(listed()).await;
    let with = |event: &'static str, never: Value| {
        move |s: &mut Value| {
            s["workflows"] = json!({
                "ci.yml": "on: pull_request",
                "triage.yml": "on: [pull_request_target, workflow_dispatch]"
            });
            s["never_ran"] = never.clone();
            for check in the(s, 482)["checks"].as_array_mut().unwrap() {
                check["file"] = json!("triage.yml");
                check["event"] = json!(event);
            }
        }
    };
    let call = call(json!({}));
    let target = "pull_request_target";
    let done = day
        .tried(&start, with(target, json!([])), OPEN, &call)
        .await;
    // It ran, and did nothing: that is said, also after a yes.
    assert_eq!(done.0.unwrap()["sets_off"], "\"ci.yml\" was skipped");
    let asked = read_as(json!({}));
    let done = day
        .tried(&start, with(target, json!([])), ANY, &asked)
        .await;
    assert_eq!(done.0.unwrap()["sets_off"], "\"ci.yml\" was skipped");
    for (event, never, words) in [
        (target, json!(["ci.yml"]), "has no run of its newest commit"),
        (
            "workflow_dispatch",
            json!([]),
            "no check of GitHub Actions passed",
        ),
    ] {
        let said = day
            .stays_open(&start, with(event, never), OPEN, &call)
            .await;
        assert!(said.contains("ask_first") && said.contains(words), "{said}");
        // A push of a moment ago may have none yet.
        let is_missing = words.starts_with("has no run");
        assert_eq!(said.contains("try again in a minute"), is_missing, "{said}");
    }
}

/// A merge gives a new commit to each pull request that comes from the branch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_merge_asks_where_its_branch_goes_by_the_lists() {
    let fork = |s: &mut Value| {
        // The stand-in has that pull request come from every branch, also from its own.
        s["workflows"] = Value::Null;
        the(s, 482)["checks"] = json!([]);
        s["upstream"] = json!([null]);
    };
    let call = call(json!({}));
    for (ask, refuse, list) in [
        (json!(["mira/shop"]), json!([]), Some("ask")),
        (json!([]), json!(["mira/*"]), Some("refuse")),
        (json!([]), json!([]), None),
    ] {
        let rules = json!({ "ask": ask, "refuse": refuse });
        let (day, start) = a_day(rules).await;
        let Some(list) = list else {
            day.runs_it(&start, fork, OPEN, &call).await;
            let silent = |s: &mut Value| s["withheld_parts"] = json!(["r0.item.baseRef.from"]);
            let said = day.stays_open(&start, silent, OPEN, &call).await;
            assert!(said.contains("ask_first"), "{said}");
            continue;
        };
        let said = day.stays_open(&start, fork, OPEN, &call).await;
        let words = format!("goes into mira/shop, which is on repository_rules.{list}");
        assert!(
            said.contains("ask_first") && said.contains(&words),
            "{said}"
        );
        let held = json!({ "arguments": read_as(json!({})), "within_ms": 4_000 });
        day.change(|s| {
            *s = start.clone();
            fork(s);
        });
        let said = day.call("github::pr::merge-any::describe", held).await;
        assert!(
            said["summary"].as_str().unwrap().contains("It asks since"),
            "{said}"
        );
        day.runs_it(&start, fork, ANY, &read_as(json!({}))).await;
    }
    // A bot that lands there does the same.
    let mut rules = with_a_bot();
    rules["ask"] = json!(["mira/shop"]);
    let (day, start) = a_day(rules).await;
    let up = |s: &mut Value| s["upstream"] = json!([null]);
    let said = day.stays_open(&start, up, OPEN, &call).await;
    assert!(said.contains("which is on repository_rules.ask"), "{said}");
}

/// A repository where a merge deploys, and everything before it is harmless.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_for_merging_alone_asks_about_a_merge() {
    for (listed, says) in [
        (json!(["acme/shop"]), "it is on repository_rules.ask_merge"),
        (json!(["ACME/*"]), "it is on repository_rules.ask_merge"),
        (
            json!(["acme/docs", "acme/old-shop"]),
            "acme/shop at GitHub now",
        ),
        (json!(["acme/gone"]), "no acme/gone"),
        (json!(["shop"]), "is neither owner/name nor owner/*"),
        (
            json!("acme/shop"),
            "repository_rules.ask_merge is no list, but \\\"acme/shop\\\"",
        ),
        (
            json!({ "acme/shop": true }),
            "repository_rules.ask_merge is no list, but",
        ),
    ] {
        let mut rules = with_a_bot();
        rules["ask_merge"] = listed.clone();
        let (day, start) = a_day(rules).await;
        let said = day.stays_open(&start, |_| {}, OPEN, &call(json!({}))).await;
        assert!(
            said.contains("ask_first") && said.contains(says),
            "{listed}: {said}"
        );
        // The bot was told nothing.
        let now = read(&day.state());
        assert_eq!(kept(&now), kept(&start), "{listed}");
        let held = json!({ "arguments": read_as(json!({})), "within_ms": 4_000 });
        let line = day.call("github::pr::merge-any::describe", held).await;
        let line = line["summary"].as_str().unwrap();
        assert!(line.contains("It asks since"), "{listed}: {line}");
        day.runs_it(&start, |_| {}, ANY, &read_as(json!({}))).await;
    }
    // Others only, none, and left out.
    for listed in [json!(["acme/docs", "mira/*"]), json!([]), Value::Null] {
        let rules = json!({ "ask": [], "refuse": [], "ask_merge": listed });
        let (day, start) = a_day(rules).await;
        day.runs_it(&start, |_| {}, OPEN, &call(json!({}))).await;
        // Nor does it count where a branch goes.
        let fork = |s: &mut Value| {
            s["workflows"] = Value::Null;
            the(s, 482)["checks"] = json!([]);
            s["upstream"] = json!([null]);
        };
        day.runs_it(&start, fork, OPEN, &call(json!({}))).await;
    }
}

/// Each other write runs as without it, also while nobody can read it.
async fn others_run(part: usize) {
    let listed = [
        json!(["acme/shop"]),
        json!("acme/shop"),
        json!(["acme/gone", "mira/shop"]),
    ];
    let ask_merge = listed.into_iter().nth(part).unwrap();
    let rules = json!({ "ask": [], "refuse": [], "ask_merge": ask_merge });
    let (day, start) = a_day_with(rules).await;
    for row in &TABLE {
        let mut start = start.clone();
        if row.id == "github::pr::disable-auto-merge" {
            the(&mut start, 482)["auto"] = json!("SQUASH");
        }
        let call = call_of(row, &mut start.clone());
        day.runs_it(&start, is_mine, row.id, &call).await;
        if row.id == "github::commit::create" {
            let fork = |s: &mut Value| {
                is_mine(s);
                s["upstream"] = json!([null]);
            };
            day.runs_it(&start, fork, row.id, &call).await;
        }
    }
    let before = opened(&read(&day.state()));
    day.call("github::pr::create", pull("acme/shop")).await;
    assert_eq!(opened(&read(&day.state())), before + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_for_merging_alone_asks_about_nothing_else_0() {
    others_run(0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_for_merging_alone_asks_about_nothing_else_1() {
    others_run(1).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_for_merging_alone_asks_about_nothing_else_2() {
    others_run(2).await;
}

/// One request tells what a renamed file was called.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_renamed_file_makes_nobody_ask() {
    let (day, start) = a_day(listed()).await;
    let with = |old: &str| {
        let old = old.to_string();
        move |s: &mut Value| {
            s["workflows"]["web.yml"] = json!("on: { pull_request: { paths: ['web/**'] } }");
            s["never_ran"] = json!(["web.yml"]);
            let item = the(s, 482);
            item["files"]
                .as_array_mut()
                .unwrap()
                .push(json!(["docs/new.md", "renamed", ""]));
            item["moved_from"] = json!({ "docs/new.md": old });
        }
    };
    let call = call(json!({}));
    day.runs_it(&start, with("docs/old.md"), OPEN, &call).await;
    let said = day
        .stays_open(&start, with("web/old.md"), OPEN, &call)
        .await;
    assert!(said.contains("has no run"), "{said}");
}

/// It is said, and nobody is asked for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_what_its_checks_run_is_said() {
    let (day, start) = a_day(listed()).await;
    let with = |s: &mut Value| {
        s["workflows"] = json!({
            "ci.yml": "on: pull_request\njobs: { a: { steps: [{ run: ./scripts/test.sh }] } }"
        });
        let files = the(s, 482)["files"].as_array_mut().unwrap();
        files.push(json!(["scripts/test.sh", "modified", ""]));
    };
    let words = "changes \"scripts/test.sh\", which its checks run";
    for (id, describer) in [
        (OPEN, "github::pr::merge::describe"),
        (ANY, "github::pr::merge-any::describe"),
    ] {
        day.change(|s| {
            *s = start.clone();
            with(s);
        });
        let held = json!({ "arguments": read_as(json!({})), "within_ms": 4_000 });
        let said = day.call(describer, held).await;
        let line = said["summary"].as_str().unwrap();
        assert!(line.contains(words), "{line}");
        let done = day.call(id, read_as(json!({}))).await;
        assert_eq!(done["sets_off"], words, "{done}");
        assert_eq!(the(&mut read(&day.state()), 482)["state"], "MERGED");
    }
}

/// The pull request brings another `ci.yml`, or none, and all that ran is green.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_the_workflow_that_checks_it_asks() {
    let (day, start) = a_day(listed()).await;
    let brings = |on: &str, now: Option<String>, path: &str| {
        let (flow, path) = (
            format!("on: {on}\njobs: {{ a: {{ steps: [{{ uses: ./.github/actions/setup }}] }} }}"),
            path.to_string(),
        );
        move |s: &mut Value| {
            s["workflows"] = json!({ "ci.yml": flow });
            let mut newest = json!({ "triage.yml": "on: pull_request_target" });
            if let Some(now) = &now {
                newest["ci.yml"] = json!(now);
            }
            s["workflows_at"] = json!({ HEAD: newest });
            let files = the(s, 482)["files"].as_array_mut().unwrap();
            files.push(json!([path, "modified", ""]));
        }
    };
    let call = call(json!({}));
    let ci = ".github/workflows/ci.yml";
    let words = "which checks it";
    for on in ["pull_request", "push"] {
        for now in [
            // Deleted, for other branches, for other files, and with nothing in it.
            None,
            Some(format!("on: {{ {on}: {{ branches: [next] }} }}")),
            Some(format!("on: {{ {on}: {{ paths-ignore: ['**'] }} }}")),
            Some(format!("on: {on}\njobs: {{ a: {{ if: false }} }}")),
        ] {
            let with = brings(on, now, ci);
            let said = day.stays_open(&start, &with, OPEN, &call).await;
            assert!(said.contains("ask_first") && said.contains(words), "{said}");
            let read = read_as(json!({}));
            day.runs_it(&start, with, ANY, &read).await;
        }
    }
    let only_opened = Some("on: { pull_request: { types: [opened] } }".to_string());
    let with = brings("pull_request", only_opened, ci);
    let said = day.stays_open(&start, with, OPEN, &call).await;
    assert!(said.contains(words), "{said}");
    // An action that it runs, and any other change under `.github`.
    let same = Some(
        "on: pull_request\njobs: { a: { steps: [{ uses: ./.github/actions/setup }] } }".to_string(),
    );
    let with = brings("pull_request", same.clone(), ".github/actions/setup/run.sh");
    let said = day.stays_open(&start, with, OPEN, &call).await;
    assert!(said.contains("runs to check it"), "{said}");
    let with = brings("pull_request", same, ".github/dependabot.yml");
    day.runs_it(&start, with, OPEN, &call).await;
}

/// Every page of them is looked at.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_check_on_a_later_page_counts() {
    let (day, start) = a_day(listed()).await;
    let many = |count: usize, last: &'static str| {
        move |s: &mut Value| {
            let checks = the(s, 482)["checks"].as_array_mut().unwrap();
            let one = checks[0].clone();
            let more = (checks.len()..count).map(|n| {
                let mut check = one.clone();
                check["name"] = json!(format!("Part {n}"));
                check
            });
            checks.extend(more);
            checks[count - 1]["conclusion"] = json!(last);
        }
    };
    for count in [100, 101, 250] {
        day.runs_it(&start, many(count, "SUCCESS"), OPEN, &call(json!({})))
            .await;
        let said = day
            .stays_open(&start, many(count, "FAILURE"), OPEN, &call(json!({})))
            .await;
        assert!(said.contains(&format!("Part {}", count - 1)), "{said}");
    }
    let said = day
        .stays_open(&start, many(501, "SUCCESS"), OPEN, &call(json!({})))
        .await;
    assert!(said.contains("more checks than"), "{said}");
}

/// Whoever merged it hears what that set off, and it decides nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_merge_tells_what_it_deploys() {
    let mut rules = listed();
    rules["deploys"] = json!([
        { "repository": "Acme/Shop", "what": "the shop window" },
        { "repository": "acme/billing", "what": "the bills" }
    ]);
    let flows = json!({
        "ci.yml": "name: CI\non: [push, pull_request]",
        "live.yml": "name: Live\non: { push: { branches: [main] } }\njobs: { a: { environment: live } }",
        "docs.yml": "name: Deploy the docs\non: { push: { paths: ['docs/**'] } }",
        "copy.yml": "name: Deploy the original\non: push",
        "theirs.yml": "name: Deploy theirs\non: push\njobs: { a: { if: \"github.repository == 'mira/shop'\" } }",
        "release.yml": "name: Release\non: { workflow_run: { workflows: [CI] } }",
        "hand.yml": "name: By hand\non: workflow_dispatch\njobs: { a: { environment: staging } }"
    });
    let with = |s: &mut Value| {
        s["workflows"] = flows.clone();
        s["deployed"] = json!([["Production", "staging"], ["Production"], ["Preview"]]);
        s["ran"] = json!({ "live.yml": [["push", "success"]], "copy.yml": [["push", "skipped"]] });
    };
    let answers = async |rules: &Value, id: &str, change: &dyn Fn(&mut Value)| {
        let (day, start) = a_day(rules.clone()).await;
        day.change(|s| {
            *s = start.clone();
            change(s);
        });
        let said = day.call(id, read_as(json!({}))).await;
        let state = the(&mut read(&day.state()), 482)["state"].clone();
        assert_eq!(state, "MERGED", "{said}");
        said
    };
    for id in [OPEN, ANY] {
        let said = answers(&rules, id, &with).await;
        assert_eq!(
            said["deploys"],
            json!([
                "the shop window",
                "Live",
                "Production",
                "Deploy the original",
                "Release"
            ]),
            "{said}"
        );
        // Skipped until now, it can run with this one.
        let words = "deploys \"the shop window\", \"Live\", \"Production\", may deploy \"Deploy the original\", \"Release\"";
        assert_eq!(said["sets_off"], words);
        assert_eq!(said["deploys_unknown"], Value::Null);
        // Nothing found, and everything read.
        let said = answers(&listed(), id, &|_| {}).await;
        for field in ["sets_off", "deploys", "deploys_unknown"] {
            assert!(said.get(field).is_none(), "{field}: {said}");
        }
        // What can't be read is never passed over in silence, and holds nothing up.
        let hidden = |s: &mut Value| {
            with(s);
            s["ran"] = json!({ "live.yml": "hidden", "copy.yml": [["push", "skipped"]] });
        };
        let said = answers(&listed(), id, &hidden).await;
        assert_eq!(
            said["sets_off"],
            "deploys \"Production\", may deploy \"Deploy the original\", \"Live\", \"Release\""
        );
        let dark = |s: &mut Value| s["withheld_parts"] = json!(["r0.item.baseRef.past"]);
        let said = answers(&listed(), id, &dark).await;
        assert_eq!(
            (&said["sets_off"], &said["deploys_unknown"]),
            (&json!("may deploy"), &json!(true))
        );
    }
    // Switched off it starts nothing.
    let off = |s: &mut Value| {
        s["workflows"] =
            json!({ "live.yml": "name: Live\non: push\njobs: { a: { environment: live } }" });
        s["switched_off"] = json!(["live.yml"]);
    };
    let said = answers(&listed(), ANY, &off).await;
    assert!(said.get("deploys").is_none(), "{said}");
}

/// In the account's own repository a chat may merge these, and whoever reads the
/// line or the answer sees what is special about it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_special_about_a_merge_is_said_and_not_asked() {
    let (day, start) = a_day(listed()).await;
    let describer = "github::pr::merge::describe";
    let plain = |_: &mut Value| {};
    let changes = |s: &mut Value| s["roots"] = json!({ HEAD: { ".github": "changed" } });
    let elsewhere = |s: &mut Value| {
        the(s, 482)["base"] = json!("production");
        s["branches"] = json!({ "shop": { "main": "1".repeat(40), "production": "2".repeat(40), "warehouse-backoff": HEAD } });
    };
    let unchecked = |s: &mut Value| {
        the(s, 482)["checks"] = json!([]);
        s["workflows"] = json!({ "ci.yml": "on: { pull_request: { paths: ['server/**'] } }" });
    };
    let live = |s: &mut Value| {
        s["workflows"]["live.yml"] = json!("name: Deploy it\non: { push: { branches: [main] } }");
    };
    let squash = json!({ "head_sha": HEAD, "method": "squash" });
    let rebase = json!({ "head_sha": HEAD, "method": "rebase" });
    for (change, how, line, answer) in [
        (&plain as &dyn Fn(&mut Value), &squash, "", Value::Null),
        (
            &changes,
            &squash,
            ", changes .github",
            json!("changes .github"),
        ),
        (&elsewhere, &squash, "", Value::Null),
        (&unchecked, &squash, ", no check ran", json!("no check ran")),
        (
            &live,
            &squash,
            ", deploys \"Deploy it\"",
            json!("deploys \"Deploy it\""),
        ),
        (
            &plain,
            &rebase,
            ", may change .github",
            json!("may change .github"),
        ),
    ] {
        let call = call(how.clone());
        day.change(|s| {
            *s = start.clone();
            change(s);
        });
        let base = the(&mut read(&day.state()), 482)["base"].clone();
        let base = base.as_str().unwrap_or("main").to_string();
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = day.call(describer, held).await;
        let words = said["summary"].as_str().unwrap();
        assert!(words.contains(&format!("into \"{base}\"")), "{words}");
        assert!(words.ends_with(&format!("ed{line}")), "{line}: {words}");
        assert_eq!(
            (&said["may_start"], said.get("past_bot")),
            (&json!(true), None)
        );
        let done = day.call(OPEN, call).await;
        assert_eq!(done["sets_off"], answer, "{done}");
        assert_eq!(the(&mut read(&day.state()), 482)["state"], "MERGED");
    }
    // In the half second that a gate has, nothing is known, and that is said.
    std::fs::write(day.folder.path().join("slow"), "2").unwrap();
    let said = day
        .call(describer, json!({ "arguments": call(json!({})) }))
        .await;
    let words = said["summary"].as_str().unwrap();
    assert!(
        words.contains("may deploy, change .github or close issues elsewhere"),
        "{words}"
    );
    assert!(words.contains(", into its branch"), "{words}");
    std::fs::remove_file(day.folder.path().join("slow")).unwrap();
    // One that lands there gets it.
    let (day, _) = a_day(with_a_bot()).await;
    let held = json!({ "arguments": call(json!({})), "within_ms": 4_000 });
    let said = day.call(describer, held).await;
    let words = said["summary"].as_str().unwrap();
    assert!(words.contains(", by its landing bot"), "{words}");
    // Without the commit it is refused, whatever the person answers.
    let said = day
        .call(describer, json!({ "arguments": blind(json!({})) }))
        .await;
    let words = said["summary"].as_str().unwrap();
    assert!(
        words.contains("head_sha") && words.contains("whatever you answer"),
        "{words}"
    );
}

/// The merge closes #482, and gives #477 a new commit when that one comes from the
/// branch it goes into.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_merge_does_to_pull_requests_may_deploy() {
    let (day, start) = a_day(listed()).await;
    let onto = |s: &mut Value| {
        the(s, 482)["base"] = json!("production");
        the(s, 477)["head"] = json!("production");
        s["branches"] = json!({ "shop": { "main": "1".repeat(40), "production": "2".repeat(40), "warehouse-backoff": HEAD } });
        s["workflows"]["look.yml"] = json!("name: Web preview\non: pull_request");
    };
    let closes = |s: &mut Value| {
        s["workflows"]["out.yml"] =
            json!("name: Release\non: { pull_request: { types: [closed] } }");
        s["workflows"]["tidy.yml"] =
            json!("name: Clean up the release\non: { pull_request: { types: [closed] } }");
    };
    let both = |s: &mut Value| {
        onto(s);
        closes(s);
    };
    let silent = |s: &mut Value| {
        onto(s);
        s["withheld_parts"] = json!(["r0.item.baseRef.from"]);
    };
    // Its branch feeds one of the original too, which GitHub does not show here. The
    // stand-in has that one come from every branch, so the open one asks.
    let above = |s: &mut Value| s["upstream"] = json!([null]);
    for (change, wants) in [
        (&onto as &dyn Fn(&mut Value), "may deploy \"Web preview\""),
        (&closes, "may deploy \"Release\""),
        (&both, "may deploy \"Release\", \"Web preview\""),
        (&silent, "may deploy"),
        (&above, "may deploy"),
    ] {
        for (id, describer, call) in [
            (OPEN, "github::pr::merge::describe", call(json!({}))),
            (ANY, "github::pr::merge-any::describe", call(json!({}))),
        ] {
            day.change(|s| {
                *s = start.clone();
                change(s);
            });
            let state = read(&day.state());
            let is_silent = state["withheld_parts"].is_array();
            if id == OPEN && (is_silent || state["upstream"].is_array()) {
                continue;
            }
            let base = the(&mut read(&day.state()), 482)["base"].clone();
            let base = json!({ "base": base.as_str().unwrap_or("main") });
            let call = also(&call, base);
            let held = json!({ "arguments": call, "within_ms": 4_000 });
            let said = day.call(describer, held).await;
            let words = said["summary"].as_str().unwrap();
            assert!(words.contains(&format!(", {wants}")), "{wants}: {words}");
            let done = day.call(id, call).await;
            assert_eq!(done["sets_off"], wants, "{done}");
        }
    }
}

/// GitHub reads a workflow that follows another one from the default branch alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_follows_a_merge_elsewhere_is_read_from_the_default_branch() {
    const SHIP: &str = "name: Ship\non: { workflow_run: { workflows: [.github/workflows/ci.yml] } }\njobs: { a: { environment: live } }";
    let (day, start) = a_day(listed()).await;
    // Where #482 goes, and where the workflow that follows is.
    let with = |base: &'static str, is_default: bool, is_dark: bool| {
        move |s: &mut Value| {
            let (main, production) = ("1".repeat(40), "2".repeat(40));
            the(s, 482)["base"] = json!(base);
            s["branches"] = json!({ "shop": { "main": main, "production": production, "warehouse-backoff": HEAD } });
            let plain = s["workflows"].clone();
            let mut more = plain.clone();
            more["ship.yml"] = json!(SHIP);
            let (at, other) = if is_default {
                (more, plain)
            } else {
                (plain, more)
            };
            s["workflows_at"] = json!({ main: at, production: other });
            if is_dark {
                s["withheld_parts"] = json!(["r0.default"]);
            }
        }
    };
    let ship = (json!("may deploy \"Ship\""), json!(["Ship"]), Value::Null);
    let nothing = (Value::Null, Value::Null, Value::Null);
    let maybe = (json!("may deploy"), Value::Null, json!(true));
    for (base, is_default, is_dark, wants) in [
        ("production", true, false, &ship),
        ("production", false, false, &nothing),
        ("main", true, false, &ship),
        ("production", true, true, &maybe),
    ] {
        day.change(|s| {
            *s = start.clone();
            with(base, is_default, is_dark)(s);
        });
        let case = format!("{base} {is_default} {is_dark}");
        let call = also(&call(json!({})), json!({ "base": base }));
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = day.call("github::pr::merge-any::describe", held).await;
        let words = said["summary"].as_str().unwrap();
        match wants.0.as_str() {
            Some(wants) => assert!(words.contains(&format!(", {wants}")), "{case}: {words}"),
            None => assert!(!words.contains("deploy"), "{case}: {words}"),
        }
        let done = day.call(ANY, call).await;
        let told = ["sets_off", "deploys", "deploys_unknown"].map(|field| done[field].clone());
        let [sets_off, deploys, unknown] = told;
        assert_eq!(&(sets_off, deploys, unknown), wants, "{case}: {done}");
    }
}

/// The newest commit of #481 is one of those that #482 brings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_merged_along_is_said_or_asked_about() {
    const BELOW: &str = "a7733e1000000000000000000000000000000000";
    let stacked = |who: &str, body: &str| {
        let (who, body) = (who.to_string(), body.to_string());
        move |s: &mut Value| {
            s["compared"] = json!({ "total": 2, "parents": [1, 1], "shas": [BELOW, HEAD] });
            let other = the(s, 481);
            other["sha"] = json!("a7733e1");
            other["author"] = json!(who);
            other["body"] = json!(body);
        }
    };
    let own = || stacked("ana", "The first step.");
    let (day, start) = a_day(listed()).await;
    let state_of = |number: u64| the(&mut read(&day.state()), number)["state"].clone();
    let merge = json!({ "method": "merge" });
    for (id, describer, call) in [
        (OPEN, "github::pr::merge::describe", call(merge.clone())),
        (
            ANY,
            "github::pr::merge-any::describe",
            read_as(merge.clone()),
        ),
    ] {
        day.change(|s| {
            *s = start.clone();
            own()(s);
        });
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = day.call(describer, held).await;
        let words = said["summary"].as_str().unwrap();
        assert!(
            words.ends_with(", merge commit, also merges #481"),
            "{words}"
        );
        let done = day.call(id, call).await;
        assert_eq!(done["also_merges"], json!([481]), "{done}");
        assert_eq!(done["sets_off"], "also merges #481");
        assert_eq!(
            (state_of(482), state_of(481)),
            (json!("MERGED"), json!("MERGED"))
        );
    }
    // A squash and a rebase bring new commits.
    for method in ["squash", "rebase"] {
        let call = call(json!({ "method": method }));
        let done = day.tried(&start, own(), OPEN, &call).await.0.unwrap();
        assert!(done.get("also_merges").is_none(), "{done}");
        assert_eq!(state_of(481), "OPEN", "{method}");
    }
    let quiet = |s: &mut Value| {
        own()(s);
        s["withheld_parts"] = json!(["r0.open"]);
    };
    let elsewhere = stacked("ana", "Fixes acme/engine#12");
    let theirs = stacked("leo", "The first step.");
    for (with, why) in [
        (
            &theirs as &dyn Fn(&mut Value),
            "#481, which is somebody else's",
        ),
        (
            &elsewhere,
            "#481, which closes issues in other repositories",
        ),
        (&quiet, "does not say which other pull requests"),
    ] {
        let said = day
            .stays_open(&start, with, OPEN, &call(merge.clone()))
            .await;
        assert!(
            said.contains("ask_first") && said.contains(why),
            "{why}: {said}"
        );
        assert_eq!(state_of(481), "OPEN");
    }
    // A person may.
    let done = day
        .tried(&start, &theirs, ANY, &read_as(merge))
        .await
        .0
        .unwrap();
    assert_eq!(done["also_merges"], json!([481]), "{done}");
    // How a bot merges nobody knows.
    let (day, start) = a_day(with_a_bot()).await;
    let said = day
        .stays_open(&start, &theirs, OPEN, &call(json!({})))
        .await;
    assert!(said.contains("somebody else's"), "{said}");
}

/// GitHub waits for what a branch requires. Else gh merges at once, while the
/// checks still run.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auto_never_merges_past_a_check_that_still_runs() {
    let (day, start) = a_day(listed()).await;
    let going = |required: bool, state: &'static str| {
        move |s: &mut Value| {
            let check = &mut the(s, 482)["checks"][4];
            check["seconds"] = json!(400_000_000);
            check["required"] = json!(required);
            the(s, 482)["merge_state"] = json!(state);
            s["auto_allowed"] = json!(true);
        }
    };
    let auto = call(json!({ "auto": true }));
    day.runs_it(&start, going(true, "BLOCKED"), OPEN, &auto)
        .await;
    let item = the(&mut read(&day.state()), 482).clone();
    assert_eq!(
        (&item["state"], &item["auto"]),
        (&json!("OPEN"), &json!("SQUASH"))
    );
    // The same without it: that says what waits.
    let said = day
        .stays_open(&start, going(true, "BLOCKED"), OPEN, &call(json!({})))
        .await;
    assert!(
        said.contains("e2e phone") && said.contains("With `auto: true`"),
        "{said}"
    );
    for (required, state) in [(false, "UNSTABLE"), (false, "BLOCKED"), (true, "UNSTABLE")] {
        let said = day
            .stays_open(&start, going(required, state), OPEN, &auto)
            .await;
        assert!(
            said.contains("waits only for what the branch requires"),
            "{said}"
        );
        assert_eq!(the(&mut read(&day.state()), 482)["auto"], Value::Null);
    }
    let not_allowed = |s: &mut Value| {
        going(true, "BLOCKED")(s);
        s["auto_allowed"] = json!(false);
    };
    day.stays_open(&start, not_allowed, OPEN, &auto).await;
    // Everything passed: it goes in now.
    day.runs_it(&start, |_| {}, OPEN, &auto).await;
    assert_eq!(the(&mut read(&day.state()), 482)["state"], "MERGED");
}

/// What git does with `.github`, by what GitHub says of the commits: for a bot that
/// lands there. Elsewhere it is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn github_has_to_stay_as_the_branch_has_it() {
    let (day, mut start) = a_day(with_a_bot()).await;
    start["labels"] = json!({ "inventory-land": ["000000", "Lands"] });
    let old = json!({ ".github": "old" });
    let new = json!({ ".github": "new" });
    // The branch changed it since, and the pull request did not.
    let moved_on = json!({ HEAD: old, SINCE: old, TIP: new });
    let with = |roots: Value, compared: Value| {
        move |s: &mut Value| {
            s["roots"] = roots;
            s["compared"] = compared;
        }
    };
    let quiet = [
        with(moved_on.clone(), json!({})),
        // It took the branch in, and has what that has now.
        with(
            json!({ HEAD: new, SINCE: old, TIP: new }),
            json!({ "parents": [1, 2, 1] }),
        ),
    ];
    for one in quiet {
        day.runs_it(&start, one, OPEN, &call(json!({}))).await;
    }
    let mut edited = moved_on.clone();
    edited["tried on"] = new.clone();
    edited["tried"] = json!({ ".github": "edited" });
    let changes = "it changes .github";
    for (one, word) in [
        // There may be another commit where they split off.
        (
            with(moved_on.clone(), json!({ "parents": [1, 2, 1] })),
            "took other branches in",
        ),
        (with(moved_on.clone(), json!({ "total": 300 })), "too long"),
        // It carries a change that the branch took back.
        (
            with(json!({ HEAD: new, SINCE: old, TIP: old }), json!({})),
            changes,
        ),
        // git carries an edit into a file that the branch moved there.
        (with(edited, json!({})), changes),
    ] {
        let said = day.stays_open(&start, one, OPEN, &call(json!({}))).await;
        assert!(
            said.contains("ask_first") && said.contains(word),
            "{word}: {said}"
        );
    }
    let silent = |s: &mut Value| {
        s["roots"] = moved_on.clone();
        s["uncompared"] = json!(true);
    };
    let said = day.stays_open(&start, silent, OPEN, &call(json!({}))).await;
    assert!(said.contains("does not say whether it changes"), "{said}");
    // The branch moves while the two are compared: once more, and then it holds.
    let (day, start) = a_day(listed()).await;
    let moves = |s: &mut Value| {
        let at = |main: &str| json!({ "shop": { "main": main, "warehouse-backoff": HEAD } });
        s["branches"] = at(TIP);
        s["after_compare"] = json!({ "branches": at(&"2".repeat(40)) });
    };
    day.runs_it(&start, moves, OPEN, &call(json!({}))).await;
    let is_one = |run: &&Value| {
        run[1]
            .as_str()
            .is_some_and(|path| path.contains("/compare/"))
    };
    assert_eq!(day.runs().iter().filter(is_one).count(), 2);
}

/// GitHub ties a merge to its commit and not to its branch: so neither starts
/// while the other one is at work.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_edit_and_a_merge_wait_for_each_other() {
    let (day, mut start) = a_day(listed()).await;
    start["branches"] = json!({ "shop": {
        "main": TIP, "production": "2".repeat(40), "warehouse-backoff": HEAD
    } });
    let away = also(
        &on_shop(json!({ "number": 482 }), json!({})),
        json!({ "base": "production" }),
    );
    let hold = day.folder.path().join("hold-graphql");
    let held = day.folder.path().join("graphql-held");
    let release = day.folder.path().join("release-graphql");
    let begin = || {
        for path in [&held, &release] {
            if path.exists() {
                std::fs::remove_file(path).unwrap();
            }
        }
        std::fs::write(&hold, "").unwrap();
    };
    let release_first = async || {
        tokio::time::timeout(tokio::time::Duration::from_secs(15), async {
            while !held.exists() {
                tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the first operation reached its locked look");
        std::fs::write(&release, "").unwrap();
    };
    let edits = ["github::pr::edit", "github::pr::edit-any"];
    for merge in [OPEN, ANY] {
        for edit in edits {
            // It begins while the merge looks, and comes after it.
            day.change(|s| *s = start.clone());
            begin();
            let (merged, _) = tokio::join!(day.engine.ask(merge, read_as(json!({}))), async {
                release_first().await;
                day.engine.ask(edit, away.clone()).await
            });
            assert!(merged.is_ok(), "{merge} {edit}: {merged:?}");
            assert_eq!(
                the(&mut read(&day.state()), 482)["into"],
                "main",
                "{merge} {edit}"
            );
            // The other way round nothing is merged: it goes elsewhere by then.
            day.change(|s| *s = start.clone());
            begin();
            let (edited, merged) = tokio::join!(day.engine.ask(edit, away.clone()), async {
                release_first().await;
                day.engine.ask(merge, read_as(json!({}))).await
            });
            assert!(edited.is_ok(), "{edited:?}");
            let said = merged.unwrap_err();
            assert_eq!(said["code"], "base_moved", "{said}");
            assert_eq!(the(&mut read(&day.state()), 482)["state"], "OPEN");
        }
    }
}

/// Nobody waits for ever, and a call that ends lets the next one go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_waits_too_long_is_told_so() {
    let config = json!({ "repository_rules": listed(), "default_timeout_ms": 2_000 });
    let day = Day::with(config, &RULES).await;
    day.item(482).await;
    day.change(|s| {
        is_mine(s);
        the(s, 482)["author"] = json!("ana");
    });
    let slow = day.folder.path().join("slow");
    std::fs::write(&slow, "1.4").unwrap();
    let title = |title: &str| on_shop(json!({ "number": 482, "title": title }), json!({}));
    let waits = async |id: &str| {
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        day.engine.ask(id, title("Three")).await
    };
    // The edit of an issue takes the number of a pull request too.
    let (first, second, third) = tokio::join!(
        day.engine.ask("github::pr::edit", title("One")),
        waits("github::pr::edit-any"),
        waits("github::issue::edit-any")
    );
    std::fs::remove_file(&slow).unwrap();
    assert!(first.is_ok(), "{first:?}");
    for said in [second.unwrap_err(), third.unwrap_err()] {
        assert_eq!(said["code"], "busy", "{said}");
        assert!(
            said["message"].as_str().unwrap().contains("still at work"),
            "{said}"
        );
    }
    day.call("github::pr::edit", title("Two")).await;
    assert_eq!(the(&mut read(&day.state()), 482)["title"], "Two");
}

/// A merge that waits goes by the lists as they are once it is its turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_that_changes_while_a_merge_waits_counts() {
    let (day, start) = a_day(listed()).await;
    day.change(|s| *s = start.clone());
    let slow = day.folder.path().join("slow");
    std::fs::write(&slow, "1.5").unwrap();
    let after = async |ms: u64| tokio::time::sleep(tokio::time::Duration::from_millis(ms)).await;
    let title = on_shop(json!({ "number": 482, "title": "Other" }), json!({}));
    let other = on_shop(json!({ "number": 477, "title": "Other" }), json!({}));
    let (edited, merged, waited, ()) = tokio::join!(
        // Two runs of gh at least.
        day.engine.ask("github::pr::edit", title),
        async {
            after(100).await;
            day.engine.ask(OPEN, call(json!({}))).await
        },
        async {
            after(200).await;
            day.engine.ask("github::pr::edit", other).await
        },
        async {
            after(2_200).await;
            let mut now = day.engine.configuration.lock().unwrap();
            now.as_mut().unwrap()["repository_rules"]["ask"] = json!(["acme/shop"]);
            std::fs::remove_file(&slow).unwrap();
        }
    );
    assert!(edited.is_ok(), "{edited:?}");
    for ended in [merged, waited] {
        let said = ended.unwrap_err();
        assert_eq!(said["code"], "ask_first", "{said}");
        assert!(said.to_string().contains("repository_rules.ask"), "{said}");
    }
    assert_eq!(the(&mut read(&day.state()), 482)["state"], "OPEN");
    assert_ne!(the(&mut read(&day.state()), 477)["title"], "Other");
}

/// A merge closes what the text names when it lands: so no edit puts it there
/// without a question, by the pull request's function or by the issue's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_text_that_closes_elsewhere_asks_with_either_edit() {
    let (day, start) = a_day(listed()).await;
    for id in ["github::pr::edit", "github::issue::edit"] {
        let row = the_row(id);
        let edit = |more: Value| on_shop(json!({ "number": 482 }), more);
        for more in [
            json!({ "title": "Retry, fixes acme/engine#12" }),
            json!({ "body": "Fixes acme/engine#12" }),
            json!({ "body": "Fixes https://github.com/acme/engine/issues/12" }),
        ] {
            let call = edit(more);
            day.asks(&start, |_| {}, row, &call).await;
            day.runs_it(&start, |_| {}, row.any, &call).await;
            let held = json!({ "arguments": call, "within_ms": 4_000 });
            let said = day.call(&format!("{id}-any::describe"), held).await;
            let said = said["summary"].as_str().unwrap();
            assert!(said.contains(", may close issues elsewhere"), "{said}");
        }
        // After a title that ends with the word.
        let slow = edit(json!({ "body": "acme/engine#12 is slow" }));
        day.runs_it(&start, |_| {}, id, &slow).await;
        day.asks(&start, but("title", json!("What it fixes")), row, &slow)
            .await;
        // Its own, by any name.
        for more in [
            json!({ "body": "Fixes #478 and ACME/shop#478, like acme/engine#12" }),
            json!({ "title": "Fixes the retries" }),
        ] {
            day.runs_it(&start, |_| {}, id, &edit(more)).await;
        }
    }
    // Nothing merges an issue.
    let issue = on_shop(
        json!({ "number": 478, "body": "Fixes acme/engine#12" }),
        json!({}),
    );
    day.runs_it(&start, |_| {}, "github::issue::edit", &issue)
        .await;
}

/// A list that is missing, or that has a mistake anywhere, lets nothing in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_whole_lists_every_merge_asks() {
    let bot = |repository: &str, comment: &str| json!([{ "repository": repository, "label": "bug", "comment": comment }]);
    for rules in [
        json!({ "ask": [] }),
        json!({ "refuse": [] }),
        json!({ "ask": ["acme/shop"], "refuse": [] }),
        json!({ "ask": ["acme/*"], "refuse": [] }),
        json!({ "ask": ["acme/gone"], "refuse": [] }),
        json!({ "ask": ["acme/old-shop"], "refuse": [] }),
        json!({ "ask": [], "refuse": [], "queue": bot("acme/shop", "Queued.") }),
        json!({ "ask": [], "refuse": [], "queue": bot("acme/gone", "Land {head}") }),
        json!({ "ask": [], "refuse": [], "queue": bot("acme/*", "Land {head}") }),
    ] {
        let (day, start) = a_day(rules.clone()).await;
        let said = day.stays_open(&start, |_| {}, OPEN, &call(json!({}))).await;
        assert!(said.contains("ask_first"), "{rules}: {said}");
        day.runs_it(&start, |_| {}, ANY, &read_as(json!({}))).await;
    }
    // It may be the one that takes nothing: a yes changes nothing about that.
    for entry in ["acme/gone", "nobody/*", "shop"] {
        let (day, start) = a_day(json!({ "ask": [], "refuse": [entry] })).await;
        for id in [OPEN, ANY] {
            let said = day
                .stays_open(&start, |_| {}, id, &read_as(json!({})))
                .await;
            assert!(said.contains("rules_unreadable"), "{id} {entry}: {said}");
            assert!(said.contains(entry), "{said}");
        }
    }
    // One that went out of use changes nothing, and the log says so once.
    let old = json!({ "ask": [], "refuse": [], "merge": ["acme/billing"] });
    let (day, start) = a_day(old).await;
    for _ in 0..2 {
        day.runs_it(&start, |_| {}, OPEN, &call(json!({}))).await;
    }
    let said = |day: &Day| {
        let log = std::fs::read_to_string(day.folder.path().join("log")).unwrap();
        log.matches("repository_rules.merge is not read any more")
            .count()
    };
    assert_eq!(said(&day), 1);
    // A list with a misspelled name is none, and the log says so once too.
    let odd = json!({ "ask": [], "refuse": [], "ask_merges": ["acme/shop"] });
    let (day, start) = a_day(odd).await;
    for _ in 0..2 {
        day.runs_it(&start, |_| {}, OPEN, &call(json!({}))).await;
    }
    let unknown = |day: &Day| {
        let log = std::fs::read_to_string(day.folder.path().join("log")).unwrap();
        (
            log.matches("repository_rules.ask_merges is no setting")
                .count(),
            log.matches("is no setting of this worker").count(),
        )
    };
    assert_eq!(unknown(&day), (1, 1));
    // Read anew for each call.
    let (day, start) = a_day(listed()).await;
    day.runs_it(&start, |_| {}, OPEN, &call(json!({}))).await;
    assert_eq!((said(&day), unknown(&day)), (0, (0, 0)));
    *day.engine.configuration.lock().unwrap() = None;
    let said = day.stays_open(&start, |_| {}, OPEN, &call(json!({}))).await;
    assert!(said.contains("ask_first"), "{said}");
    let said = day
        .stays_open(&start, |_| {}, ANY, &read_as(json!({})))
        .await;
    assert!(said.contains("rules_unreadable"), "{said}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_merges_what_they_read() {
    let (day, start) = a_day(json!({ "ask": [], "refuse": ["acme/billing"] })).await;
    // Whatever it was that left it to them.
    let odd = |s: &mut Value| {
        let item = the(s, 482);
        item["author"] = json!("leo");
        item["merge_state"] = json!("UNSTABLE");
        s["owner"] = json!("O_acme");
        s["roots"] = json!({ HEAD: { ".github": "changed" } });
    };
    day.runs_it(&start, odd, ANY, &read_as(json!({}))).await;
    let ran = day.merged_with();
    assert!(ran.contains(&"--match-head-commit".to_string()) && ran.contains(&HEAD.to_string()));

    let upper = HEAD.to_uppercase();
    day.runs_it(&start, |_| {}, ANY, &read_as(json!({ "head_sha": upper })))
        .await;
    for (call, code) in [
        (blind(json!({ "base": "main" })), "no_commit"),
        (call(json!({})), "no_base"),
        (read_as(json!({ "head_sha": "9f2c1ab" })), "invalid_commit"),
        (read_as(json!({ "head_sha": BEFORE })), "head_moved"),
        (read_as(json!({ "base": "production" })), "base_moved"),
        (read_as(json!({ "base": "b".repeat(250) })), "too_long"),
        (read_as(json!({ "repo": "acme/old-shop" })), "moved"),
        (
            read_as(json!({ "repo": "acme/billing", "number": 212 })),
            "takes_none",
        ),
        (read_as(json!({ "number": 478 })), "is_an_issue"),
        (read_as(json!({ "admin": true })), "not taken"),
    ] {
        let said = day.stays_open(&start, |_| {}, ANY, &call).await;
        assert!(said.contains(code), "{code}: {said}");
    }
    // Nobody is asked for a yes that changes nothing.
    for id in [OPEN, ANY] {
        for (field, value, code) in [
            ("merge_state", json!("BLOCKED"), "not_mergeable"),
            ("merge_state", json!("BEHIND"), "not_mergeable"),
            ("merge_state", json!("DIRTY"), "not_mergeable"),
            ("stacked", json!(true), "stacked"),
        ] {
            let said = day
                .stays_open(&start, but(field, value), id, &read_as(json!({})))
                .await;
            assert!(said.contains(code), "{id}: {said}");
            let ran = day.runs();
            assert!(
                !ran.iter().any(|run| run[0] == "pr" && run[1] == "merge"),
                "{ran:?}"
            );
        }
    }
    // A merge queue goes on by itself, and later: that is what the person reads.
    let queue = || but("merge_queue", json!(true));
    let said = day
        .stays_open(&start, queue(), ANY, &read_as(json!({})))
        .await;
    assert!(
        said.contains("merge_queue") && said.contains("auto: true"),
        "{said}"
    );
    assert_eq!(the(&mut read(&day.state()), 482)["auto"], Value::Null);
    day.runs_it(&start, queue(), ANY, &read_as(json!({ "auto": true })))
        .await;
    // It waits for what is missing.
    let call = read_as(json!({ "auto": true }));
    day.runs_it(&start, but("merge_state", json!("BLOCKED")), ANY, &call)
        .await;
    let item = the(&mut read(&day.state()), 482).clone();
    assert_eq!(
        (&item["state"], &item["auto"]),
        (&json!("OPEN"), &json!("SQUASH"))
    );
}

/// What GitHub has not worked out yet is refused, after one more look.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_merges_while_github_works_it_out() {
    let (day, start) = a_day(listed()).await;
    for id in [OPEN, ANY] {
        // Once more after a moment, and then it is there.
        day.runs_it(
            &start,
            but("unknown_for", json!(1)),
            id,
            &read_as(json!({})),
        )
        .await;
        let said = day
            .stays_open(
                &start,
                but("unknown_for", json!(9)),
                id,
                &read_as(json!({})),
            )
            .await;
        assert!(said.contains("not_ready"), "{said}");
        let left = the(&mut read(&day.state()), 482)["unknown_for"].clone();
        assert_eq!(left, 7, "one wait, and no more");
    }
}

/// Between the look and the merge.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_changes_in_between_is_not_merged() {
    let (day, start) = a_day(listed()).await;
    for id in [OPEN, ANY] {
        let pushed = but("after_look", json!({ "sha": "eeeeeee" }));
        let said = day
            .stays_open(&start, pushed, id, &read_as(json!({})))
            .await;
        assert!(said.contains("head_moved"), "{said}");
        // GitHub's own word for what a protection holds back by then, or the worker's.
        let held = but("after_look", json!({ "merge_state": "BLOCKED" }));
        let said = day.stays_open(&start, held, id, &read_as(json!({}))).await;
        assert!(said.replace('_', " ").contains("not mergeable"), "{said}");
    }
    // A check turned red while the rest was looked up, and nothing requires it.
    let mut checks = the(&mut start.clone(), 482)["checks"].clone();
    checks[4]["conclusion"] = json!("FAILURE");
    for state in ["UNSTABLE", "CLEAN"] {
        let red = but(
            "after_look",
            json!({ "checks": checks, "merge_state": state }),
        );
        let said = day.stays_open(&start, red, OPEN, &call(json!({}))).await;
        assert!(
            said.contains("ask_first") && said.contains("e2e phone"),
            "{said}"
        );
    }
}

/// How often somebody wrote the text for the bot under #482.
fn told(state: &mut Value) -> usize {
    let text = format!("Queued to land at {HEAD}.");
    let talk = the(state, 482)["talk"].as_array().unwrap();
    talk.iter().filter(|one| one["body"] == text).count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn where_a_bot_lands_it_is_told() {
    let (day, mut start) = a_day(with_a_bot()).await;
    start["labels"] = json!({ "inventory-land": ["000000", "Lands"] });
    for ready in ["CLEAN", "BEHIND"] {
        let (ended, wrote) = day
            .tried(
                &start,
                but("merge_state", json!(ready)),
                OPEN,
                &call(json!({})),
            )
            .await;
        let said = ended.unwrap();
        assert!(wrote);
        assert_eq!(said["queued"], true, "{said}");
        assert_eq!(said["unchanged"], Value::Null, "{said}");
        let address = said["output"].as_str().unwrap();
        assert!(address.contains("/pull/482#issuecomment-"), "{said}");
        assert!(
            said["note"].as_str().unwrap().contains("`method`"),
            "{said}"
        );
        let mut state = read(&day.state());
        assert_eq!(told(&mut state), 1);
        let item = the(&mut state, 482);
        assert_eq!(item["state"], "OPEN");
        assert!(
            item["labels"]
                .as_array()
                .unwrap()
                .contains(&json!("inventory-land"))
        );
        // Said once: nothing followed it.
        let again = day.call(OPEN, call(json!({}))).await;
        assert_eq!(
            (&again["queued"], &again["unchanged"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(again["output"], said["output"]);
        assert_eq!(told(&mut read(&day.state())), 1);
    }
    // Something followed it: it is said anew.
    day.call(
        "github::pr::comment-any",
        json!({ "repo": "acme/shop", "number": 482, "body": "Not yet" }),
    )
    .await;
    day.call(OPEN, call(json!({}))).await;
    assert_eq!(told(&mut read(&day.state())), 2);

    // The bot decides these.
    for more in [json!({ "delete_branch": true }), json!({ "auto": false })] {
        let (ended, wrote) = day.tried(&start, |_| {}, OPEN, &call(more)).await;
        assert!(ended.unwrap_err().contains("bot_decides") && !wrote);
    }
    // What asks elsewhere asks here, and nothing is written.
    for (field, value) in [("author", json!("leo")), ("merge_state", json!("UNSTABLE"))] {
        let (ended, wrote) = day
            .tried(&start, but(field, value), OPEN, &call(json!({})))
            .await;
        assert!(
            ended.unwrap_err().contains("ask_first") && !wrote,
            "{field}"
        );
    }
    let waits = |s: &mut Value| {
        the(s, 482)["auto"] = json!("SQUASH");
        the(s, 482)["merge_state"] = json!("BEHIND");
    };
    let (ended, wrote) = day.tried(&start, waits, OPEN, &call(json!({}))).await;
    assert!(ended.unwrap_err().contains("auto-merge is on") && !wrote);
    let no_label = |s: &mut Value| s["labels"] = json!({});
    let (ended, wrote) = day.tried(&start, no_label, OPEN, &call(json!({}))).await;
    assert!(ended.unwrap_err().contains("label") && !wrote);

    let changes = |s: &mut Value| s["roots"] = json!({ HEAD: { ".github": "changed" } });
    let (ended, wrote) = day.tried(&start, changes, OPEN, &call(json!({}))).await;
    assert!(ended.unwrap_err().contains("it changes .github") && !wrote);

    // Half of it: said, with the comment that is there.
    let closed = |s: &mut Value| s["refuses_labels"] = json!(true);
    let (ended, _) = day.tried(&start, closed, OPEN, &call(json!({}))).await;
    let said = ended.unwrap_err();
    assert!(
        said.contains("half_queued") && said.contains("#issuecomment-"),
        "{said}"
    );
    assert!(said.contains("can not label"), "{said}");
    let pushed = but("after_look", json!({ "sha": "eeeeeee" }));
    let (ended, _) = day.tried(&start, pushed, OPEN, &call(json!({}))).await;
    let said = ended.unwrap_err();
    assert!(
        said.contains("half_queued") && said.contains(NEXT),
        "{said}"
    );

    // gh ended well, and GitHub shows something else.
    for (lost, word) in [("label", "is not on"), ("comment", "as it was written")] {
        let loses = |s: &mut Value| s["loses"] = json!(lost);
        let (ended, _) = day.tried(&start, loses, OPEN, &call(json!({}))).await;
        let said = ended.unwrap_err();
        assert!(
            said.contains("half_queued") && said.contains(word),
            "{said}"
        );
    }

    // A person merges past it.
    day.runs_it(&start, |_| {}, ANY, &read_as(json!({}))).await;
    assert_eq!(the(&mut read(&day.state()), 482)["state"], "MERGED");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_person_reads_what_is_merged_and_why_they_are_asked() {
    let (day, start) = a_day(listed()).await;
    let describer = "github::pr::merge-any::describe";
    let asks = day.engine.metadata_of(ANY);
    assert_eq!(asks["approval_describe"], describer);
    assert_eq!(day.engine.metadata_of(describer)["read_only"], true);
    let open = "github::pr::merge::describe";
    assert_eq!(day.engine.metadata_of(OPEN)["approval_describe"], open);
    assert_eq!(day.engine.metadata_of(open)["read_only"], true);
    let title = the(&mut start.clone(), 482)["title"].clone();
    let line = |bot: &str| {
        format!(
            r#"GitHub: merge pull request #482 {title} in "acme/shop", at "9f2c1ab000000000", into "main", squashed{bot}"#
        )
    };
    // Nobody was refused before: then the line looks itself, or says that it can't.
    let red = |s: &mut Value| {
        the(s, 482)["checks"][4]["conclusion"] = json!("FAILURE");
        the(s, 482)["merge_state"] = json!("UNSTABLE");
    };
    let mut patient = json!({ "arguments": read_as(json!({})) });
    patient["within_ms"] = json!(4_000);
    day.change(red);
    let said = day.call(describer, patient.clone()).await;
    let because = ". It asks since the check \"e2e phone\" ended as \"FAILURE\"";
    assert_eq!(said["summary"], line("") + because);
    day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
    let said = day.call(describer, patient.clone()).await;
    let words = said["summary"].as_str().unwrap();
    assert!(
        words.ends_with(". Why it asks could not be looked up"),
        "{words}"
    );
    day.change(|s| *s = start.clone());
    let said = day.call(describer, patient).await;
    assert_eq!(said["summary"], line(""));
    // The refusal a moment ago says why, also when GitHub is silent by now.
    let failed = |s: &mut Value| {
        the(s, 482)["checks"][4]["conclusion"] = json!("FAILURE");
        the(s, 482)["merge_state"] = json!("UNSTABLE");
    };
    day.stays_open(&start, failed, OPEN, &read_as(json!({})))
        .await;
    day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
    let held = json!({ "arguments": read_as(json!({})) });
    let said = day.call(describer, held.clone()).await;
    assert_eq!(
        said["summary"],
        line("") + ". It asks since the check \"e2e phone\" ended as \"FAILURE\""
    );
    assert_eq!(
        (&said["may_start"], &said["past_bot"]),
        (&json!(true), &json!(false))
    );
    // That was about another way to merge it, or another commit or branch.
    for more in [json!({ "head_sha": NEXT }), json!({ "base": "production" })] {
        let other = json!({ "arguments": read_as(more) });
        let said = day.call(describer, other).await;
        let said = said["summary"].as_str().unwrap();
        assert!(!said.contains("It asks since"), "{said}");
    }
    let delete = json!({ "arguments": read_as(json!({ "delete_branch": true })) });
    let said = day.call(describer, delete).await;
    let said = said["summary"].as_str().unwrap();
    assert!(said.contains("deleting its branch"), "{said}");
    assert!(!said.contains("It asks since"), "{said}");
    let auto = json!({ "arguments": read_as(json!({ "auto": true })) });
    let said = day.call(describer, auto).await;
    let said = said["summary"].as_str().unwrap();
    assert!(
        !said.contains("e2e") && said.contains("now or later, with new pushes"),
        "{said}"
    );
    // What it closes elsewhere is said by itself, with what else is open.
    let closes = |s: &mut Value| {
        the(s, 482)["body"] = json!("Fixes acme/engine#12");
        s["roots"] = json!({ HEAD: { ".github": "changed" } });
    };
    day.stays_open(&start, closes, OPEN, &read_as(json!({})))
        .await;
    let said = day.call(describer, held.clone()).await;
    let said = said["summary"].as_str().unwrap();
    assert!(
        said.contains(", changes .github, closes issues elsewhere. It asks since it closes"),
        "{said}"
    );
    day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
    // Without a commit it is refused, whatever the person answers.
    let bare = json!({ "arguments": blind(json!({ "base": "main" })) });
    let said = day.call(describer, bare).await;
    let said = said["summary"].as_str().unwrap();
    assert!(
        said.contains("It is refused, whatever you answer."),
        "{said}"
    );

    let (day, _) = a_day(with_a_bot()).await;
    let mut slow = held.clone();
    slow["within_ms"] = json!(4_000);
    let said = day.call(describer, slow).await;
    assert_eq!(said["summary"], line(", past its landing bot"));
    assert_eq!(said["past_bot"], true);
    let mut slow = held.clone();
    slow["within_ms"] = json!(4_000);
    let before = the(&mut read(&day.state()), 482)["body"].clone();
    day.change(|s| the(s, 482)["body"] = json!("Fixes acme/engine#12"));
    let said = day.call(describer, slow).await;
    assert_eq!(
        said["summary"],
        line(", closes issues elsewhere, past its landing bot")
    );
    day.change(|s| the(s, 482)["body"] = before);
    // The branch has a queue: without `auto` it is refused after any answer.
    day.change(|s| the(s, 482)["merge_queue"] = json!(true));
    let mut slow = held.clone();
    slow["within_ms"] = json!(4_000);
    let said = day.call(describer, slow.clone()).await;
    let said = said["summary"].as_str().unwrap();
    assert!(said.contains("needs `auto: true`"), "{said}");
    slow["arguments"]["auto"] = json!(true);
    let said = day.call(describer, slow).await;
    let said = said["summary"].as_str().unwrap();
    assert!(
        said.contains(", by merge queue, now or later, with new pushes"),
        "{said}"
    );
    // Nobody can tell.
    day.change(|s| the(s, 482)["merge_queue"] = json!(false));
    *day.engine.configuration.lock().unwrap() = None;
    let said = day.call(describer, held).await;
    assert_eq!(said["past_bot"], true);
    let said = said["summary"].as_str().unwrap();
    assert!(said.contains("pass a landing bot"), "{said}");
}

/// The bot merges later, with the title and the text as they are by then. So they
/// are left to a person from the moment its label is on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn new_words_ask_while_the_label_of_the_bot_is_on() {
    let (day, start) = a_day(with_a_bot()).await;
    let many: Vec<String> = (0..101).map(|n| format!("label-{n}")).collect();
    let edits = ["github::pr::edit", "github::issue::edit"];
    for id in edits {
        let row = the_row(id);
        for more in [json!({ "title": "Other" }), json!({ "body": "Other" })] {
            let call = on_shop(json!({ "number": 482 }), more);
            let held = json!({ "arguments": call, "within_ms": 4_000 });
            for (labels, is_sign, words) in [
                (json!(["inventory-land"]), true, "be its landing bot's sign"),
                (
                    json!(["bug", "Inventory-LAND"]),
                    true,
                    "be its landing bot's sign",
                ),
                // GitHub gives a hundred of them.
                (json!(many), true, "maybe be a landing bot's sign"),
                (json!(["inventory"]), false, ""),
                (json!([]), false, ""),
            ] {
                let with = but("labels", labels.clone());
                if is_sign {
                    day.asks(&start, with, row, &call).await;
                } else {
                    day.runs_it(&start, with, id, &call).await;
                }
                day.change(|s| {
                    *s = start.clone();
                    the(s, 482)["labels"] = labels.clone();
                });
                let said = day.call(&format!("{id}-any::describe"), held.clone()).await;
                let line = said["summary"].as_str().unwrap();
                assert_eq!(said["may_start"], is_sign, "{labels}: {line}");
                assert!(line.contains(words), "{line}");
                assert_eq!(line.contains("landing bot"), is_sign, "{line}");
            }
            let on = but("labels", json!(["inventory-land"]));
            day.runs_it(&start, on, row.any, &call).await;
        }
    }
    // What says nothing in the merge, and an issue, which nothing lands.
    let on =
        |number: u64| move |s: &mut Value| the(s, number)["labels"] = json!(["inventory-land"]);
    for (number, more) in [
        (482, json!({ "milestone": "January" })),
        (478, json!({ "title": "Other" })),
    ] {
        let call = on_shop(json!({ "number": number }), more);
        day.runs_it(&start, on(number), "github::issue::edit", &call)
            .await;
    }
    // Where no bot is listed GitHub is asked nothing more for it.
    let (day, start) = a_day(listed()).await;
    let mut runs = Vec::new();
    for more in [
        json!({ "milestone": "January" }),
        json!({ "title": "Other" }),
    ] {
        let call = on_shop(json!({ "number": 482 }), more);
        day.change(|s| *s = start.clone());
        let before = day.runs().len();
        day.call("github::issue::edit", call).await;
        runs.push(day.runs().len() - before);
    }
    assert_eq!(runs[0], runs[1]);
}

/// Only `github::pr::merge` tells the bot, once nothing is left open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_else_tells_the_bot_by_the_way() {
    let (day, mut start) = a_day(with_a_bot()).await;
    start["labels"] = json!({ "inventory-land": ["000000", "Lands"] });
    // The label is on from before: a text alone would queue it again.
    the(&mut start, 482)["labels"] = json!(["inventory", "inventory-land"]);
    let thread = &the(&mut start, 482)["threads"][0]["comments"][0]["fullDatabaseId"];
    let thread: u64 = thread.as_str().unwrap().parse().unwrap();
    let texts = [
        ("github::pr::comment", json!({ "body": "Mine" })),
        (
            "github::pr::reply",
            json!({ "body": "Mine", "comment_id": thread }),
        ),
        (
            "github::pr::review",
            json!({ "body": "Mine", "event": "comment" }),
        ),
    ];
    let label = "github::pr::label";
    let on = |more: Value| also(&on_shop(json!({ "number": 482 }), json!({})), more);
    let asks = async |id: &str, more: Value| {
        let (ended, wrote) = day.tried(&start, |_| {}, id, &on(more.clone())).await;
        let said = ended.expect_err(id);
        let any = format!("{id}-any");
        assert!(said.contains("ask_first") && said.contains(&any), "{said}");
        assert!(
            ["bot", "a list of repository_rules is missing"]
                .iter()
                .any(|why| said.contains(why))
                && !wrote,
            "{id} {more}: {said}, {wrote}"
        );
    };
    for (id, more) in &texts {
        asks(id, more.clone()).await;
        let any = format!("{id}-any");
        day.runs_it(&start, |_| {}, &any, &on(more.clone())).await;
    }
    for more in [
        json!({ "add_labels": ["inventory-land"] }),
        json!({ "add_labels": ["Inventory-LAND"] }),
        json!({ "add_labels": ["bug,inventory-land"] }),
        json!({ "add_labels": ["bug", "\"inventory-land\""] }),
        json!({ "remove_labels": ["inventory-land"] }),
        json!({ "add_labels": ["bug"], "remove_labels": ["INVENTORY-land"] }),
    ] {
        asks(label, more).await;
    }
    // The bot would land it there, with the same commit.
    let edit = "github::pr::edit";
    asks(edit, json!({ "base": "mira/477" })).await;
    // It would merge with the new words, which nobody looks at again.
    asks(edit, json!({ "title": "Other" })).await;
    let bug = on(json!({ "add_labels": ["bug"], "remove_labels": ["inventory"] }));
    day.runs_it(&start, |_| {}, label, &bug).await;
    // The person reads that, and a program that it may start something.
    let line = async |id: &str, more: Value| {
        day.change(|s| *s = start.clone());
        let held = json!({ "arguments": on(more), "within_ms": 4_000 });
        let said = day.call(&format!("{id}-any::describe"), held).await;
        (
            said["summary"].as_str().unwrap().to_string(),
            said["may_start"].clone(),
        )
    };
    let signs = [
        (label, json!({ "add_labels": ["Inventory-land"] })),
        (label, json!({ "remove_labels": ["inventory-land"] })),
        (edit, json!({ "base": "mira/477" })),
        (edit, json!({ "title": "Other" })),
        ("github::issue::edit", json!({ "body": "Other" })),
    ];
    let signs: Vec<_> = signs.into_iter().chain(texts.clone()).collect();
    for (id, more) in &signs {
        let (said, may_start) = line(id, more.clone()).await;
        assert!(said.contains("be its landing bot's sign"), "{id}: {said}");
        assert_eq!(may_start, true, "{id}");
    }
    let (said, may_start) = line(label, json!({ "add_labels": ["bug"] })).await;
    assert!(!said.contains("bot") && may_start == false, "{said}");
    // These take no pull request, so they can't tell it anything.
    for (id, more) in [
        (
            "github::issue::label",
            json!({ "add_labels": ["inventory-land"] }),
        ),
        ("github::issue::comment", json!({ "body": "Mine" })),
        ("github::issue::close", json!({ "comment": "Mine" })),
        ("github::issue::reopen", json!({ "comment": "Mine" })),
    ] {
        for id in [id.to_string(), format!("{id}-any")] {
            let (ended, wrote) = day.tried(&start, |_| {}, &id, &on(more.clone())).await;
            let said = ended.expect_err(&id);
            assert!(said.contains("is_a_pull_request") && !wrote, "{id}: {said}");
        }
    }
    let issue = on_shop(json!({ "number": 478, "body": "Mine" }), json!({}));
    day.runs_it(&start, |_| {}, "github::issue::comment", &issue)
        .await;
    // In another repository none lands, and without the lists nobody can tell.
    let there = json!({ "repo": "acme/billing", "number": 212, "body": "Mine" });
    day.runs_it(&start, |_| {}, "github::pr::comment", &there)
        .await;
    // No entry at all is one without `ask`.
    let mut no_ask = read(&day.folder.path().join("config.yaml"));
    let rules = no_ask["repository_rules"].as_object_mut().unwrap();
    rules.remove("ask");
    rules.remove("queue");
    for config in [Some(no_ask), Some(Value::Null), None] {
        *day.engine.configuration.lock().unwrap() = config;
        for (id, more) in &texts {
            asks(id, more.clone()).await;
        }
        asks(label, json!({ "add_labels": ["bug"] })).await;
        asks(edit, json!({ "base": "mira/477" })).await;
        asks(edit, json!({ "body": "Other" })).await;
        for (id, more) in &signs {
            let (said, may_start) = line(id, more.clone()).await;
            assert!(
                said.contains("maybe be a landing bot's sign"),
                "{id}: {said}"
            );
            assert_eq!(may_start, true, "{id}");
        }
    }
}

/// There is one function, which merges the newest commit there is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_the_flag_a_merge_is_what_it_was() {
    let day = Day::new(json!({ "repository_rules": with_a_bot() })).await;
    assert!(!day.engine.has(ANY));
    day.item(482).await;
    day.change(|s| the(s, 482)["merge_state"] = json!("CLEAN"));
    let before = day.runs().len();
    let done = day.call(OPEN, blind(json!({}))).await;
    assert_eq!(done, json!({ "output": "" }));
    let ran = &day.runs()[before..];
    let wants = json!([["pr", "merge", "482", "-R", "acme/shop", "--squash"]]);
    assert_eq!(json!(ran), wants);
}
