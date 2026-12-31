//! What the worker's functions do to each other: the real `github` binary
//! over a fake `gh` that refuses what GitHub refuses, called as anybody on the
//! bus calls it.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use github::functions::own::{Lets, Row, TABLE};
use serde_json::{Value, json};

#[path = "support/loopback.rs"]
mod loopback;
use loopback::{Engine, Worker, worker};

#[path = "acts/merging.rs"]
mod merging;

const HEAD: &str = "9f2c1ab000000000000000000000000000000000";
/// The one before it, still in the pull request.
const BEFORE: &str = "a7733e1000000000000000000000000000000000";

struct Day {
    engine: std::sync::Arc<Engine>,
    folder: tempfile::TempDir,
    _worker: Worker,
}

impl Day {
    async fn new(config: Value) -> Self {
        Self::with(config, &[]).await
    }

    async fn with(config: Value, env: &[(&str, &str)]) -> Self {
        let engine = Engine::start().await;
        let folder = tempfile::tempdir().unwrap();
        let worker = worker(&engine, folder.path(), config, env);
        if !env.is_empty() {
            // The lists of the repository rules are the configuration worker's.
            *engine.configuration.lock().unwrap() = Some(read(&folder.path().join("config.yaml")));
        }
        Self {
            engine,
            folder,
            _worker: worker,
        }
    }

    async fn call(&self, function: &str, data: Value) -> Value {
        self.engine.call(function, data).await
    }

    /// The code and the words of the error it ends with.
    async fn refused(&self, function: &str, data: Value) -> (String, String) {
        let error = match self.engine.ask(function, data).await {
            Ok(answer) => panic!("{function} did it: {answer}"),
            Err(error) => error,
        };
        let words = |key: &str| error[key].as_str().unwrap_or_default().to_string();
        (words("code"), words("message"))
    }

    async fn refused_as(&self, wants: &str, function: &str, data: Value) {
        let (code, words) = self.refused(function, data).await;
        assert_eq!(code, wants, "{words}");
    }

    fn state(&self) -> PathBuf {
        self.folder.path().join("day.json")
    }

    /// The state changes by itself, as when somebody pushes.
    fn change(&self, with: impl FnOnce(&mut Value)) {
        // As the fake gh does it: one that nobody waits for may still run.
        let beside = |name: &str| self.folder.path().join(name);
        let lock = std::fs::File::create(beside("day.json.lock")).unwrap();
        lock.lock().unwrap();
        let mut state = read(&self.state());
        with(&mut state);
        std::fs::write(beside("day.json.new"), state.to_string()).unwrap();
        std::fs::rename(beside("day.json.new"), self.state()).unwrap();
    }

    /// The gh runs so far.
    fn runs(&self) -> Vec<Value> {
        read(&self.state())["calls"].as_array().unwrap().clone()
    }

    async fn item(&self, number: u64) -> Value {
        self.call(
            "github::item",
            json!({ "repo": "acme/shop", "number": number }),
        )
        .await
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn the(state: &mut Value, number: u64) -> &mut Value {
    let items = state["items"].as_array_mut().unwrap();
    items.iter_mut().find(|i| i["number"] == number).unwrap()
}

/// A commit that arrives while somebody reads.
fn push(state: &mut Value) {
    let item = the(state, 482);
    item["sha"] = json!("eeeeeee");
    item["talk"].as_array_mut().unwrap().push(json!({
        "__typename": "PullRequestCommit", "createdAt": "2026-12-18T17:25:00Z",
        "commit": { "oid": format!("eeeeeee{}", "0".repeat(33)), "abbreviatedOid": "eeeeeee", "messageHeadline": "One more thing",
            "committedDate": "2026-12-18T17:25:00Z", "author": { "name": "acme-agent", "user": "acme-agent" } }
    }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_approved_is_the_commit_that_was_read() {
    let day = Day::new(json!({})).await;
    let review = |event: &str, commit: &str| json!({ "repo": "acme/shop", "number": 482, "event": event, "body": "Seen", "commit_sha": commit });
    day.item(482).await;
    // One that was never there, and one that is no longer the newest.
    for commit in ["0".repeat(40).as_str(), BEFORE] {
        for event in ["approve", "request-changes"] {
            let (code, words) = day
                .refused("github::pr::review", review(event, commit))
                .await;
            assert_eq!(code, "head_moved", "{words}");
            assert!(
                words.contains("acme/shop#482") && words.contains("9f2c1ab"),
                "{words}"
            );
        }
    }
    let item = day.item(482).await;
    assert_eq!(item["pull"]["my_review"], Value::Null);
    // A comment stays on the code it was written on.
    day.call("github::pr::review", review("comment", BEFORE))
        .await;
    day.call("github::pr::review", review("approve", HEAD))
        .await;
    let mine = &day.item(482).await["pull"]["my_review"];
    assert_eq!(
        (&mine["approved"], &mine["older"]),
        (&json!(true), &json!(false))
    );
    let reviews: Vec<Value> = the(&mut read(&day.state()), 482)["talk"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["__typename"] == "PullRequestReview" && t["author"] == "ana")
        .map(|t| t["commit"]["oid"].clone())
        .collect();
    assert_eq!(reviews, [BEFORE, HEAD]);
    // Nobody named a commit: as before, the newest one.
    day.change(push);
    let any = json!({ "repo": "acme/shop", "number": 482, "event": "approve" });
    day.call("github::pr::review", any).await;
    // The merge says it the same way.
    let merge = json!({ "repo": "acme/shop", "number": 482, "method": "squash", "auto": true, "head_sha": HEAD });
    let (code, _) = day.refused("github::pr::merge", merge).await;
    assert_eq!(code, "head_moved");
    assert_eq!(day.item(482).await["card"]["state"], "OPEN");
}

/// gh merges whatever is there when it is given an empty commit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_that_is_not_whole_is_refused() {
    let day = Day::new(json!({})).await;
    day.item(482).await;
    let before = day.runs().len();
    for sha in ["", "9f2c1ab", "HEAD"] {
        for (function, more) in [
            (
                "github::pr::merge",
                json!({ "method": "squash", "head_sha": sha }),
            ),
            (
                "github::pr::review",
                json!({ "event": "approve", "commit_sha": sha }),
            ),
            (
                "github::pr::review",
                json!({ "event": "comment", "body": "x", "commit_sha": sha }),
            ),
        ] {
            let mut data = json!({ "repo": "acme/shop", "number": 482 });
            data.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let (code, words) = day.refused(function, data).await;
            assert_eq!(code, "invalid_commit", "{function} {sha}: {words}");
        }
    }
    assert_eq!(day.runs().len(), before, "gh was asked: {:?}", day.runs());
}

/// Its author sends it to another branch while somebody reads.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_merge_goes_into_the_branch_that_was_read() {
    let day = Day::new(json!({})).await;
    let item = day.item(482).await;
    assert_eq!(item["pull"]["base"], "main");
    day.change(|s| the(s, 482)["base"] = json!("production"));
    let merge = |base: &str| json!({ "repo": "acme/shop", "number": 482, "method": "squash", "auto": true, "head_sha": HEAD, "base": base });
    let (code, words) = day.refused("github::pr::merge", merge("main")).await;
    assert_eq!(code, "base_moved");
    assert!(
        words.contains("acme/shop#482") && words.contains("production"),
        "{words}"
    );
    assert!(
        !day.runs().iter().any(|r| r[1] == "merge"),
        "{:?}",
        day.runs()
    );
    day.call("github::pr::merge", merge("production")).await;
    assert_eq!(day.item(482).await["pull"]["auto_method"], "squash");
}

/// Everything as long as GitHub takes it: more than one answer of gh may have.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_longest_conversation_is_still_read() {
    let day = Day::new(json!({})).await;
    day.item(478).await;
    let long = "w".repeat(65_536);
    day.change(|s| {
        let item = the(s, 482);
        let said = |n: usize| {
            json!({ "__typename": "IssueComment", "fullDatabaseId": (9_000 + n).to_string(), "author": "leo", "body": long,
                "createdAt": "2026-12-18T17:07:00Z", "isMinimized": false, "minimizedReason": null })
        };
        item["talk"] = json!((0..80).map(said).collect::<Vec<_>>());
        let thread = item["threads"][0].clone();
        let of = |n: usize| {
            let mut t = thread.clone();
            let one = t["comments"][0].clone();
            t["comments"] = json!((0..30).map(|c| {
                let mut one = one.clone();
                one["fullDatabaseId"] = json!((20_000 + n * 100 + c).to_string());
                one["body"] = json!(long);
                one
            }).collect::<Vec<_>>());
            t
        };
        item["threads"] = json!((0..10).map(of).collect::<Vec<_>>());
    });
    let ask = |more: Value| {
        let mut data = json!({ "repo": "acme/shop", "number": 482, "fresh": true });
        data.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        data
    };
    let mut before = json!({});
    let mut found = Vec::new();
    loop {
        let item = day.call("github::item", ask(before)).await;
        assert_eq!(item["card"]["number"], 482);
        for e in item["talk"].as_array().unwrap().iter().rev() {
            found.extend(e["id"].as_u64().filter(|_| e["kind"] == "comment"));
        }
        if item["earlier"].is_null() {
            break;
        }
        before = json!({ "before": item["earlier"] });
    }
    assert_eq!(found, (9_000..9_080).rev().collect::<Vec<u64>>());
    // The threads on the code: the start of each, and how many are left out.
    let files = day
        .call("github::pr::files", ask(json!({ "patches": true })))
        .await;
    let threads = files["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 10);
    let mut texts = 0;
    for t in threads {
        let comments = t["comments"].as_array().unwrap();
        assert!(comments[0]["body"].as_str().unwrap().len() >= 1_000);
        assert_eq!(comments.len() as u64 + t["more"].as_u64().unwrap(), 30);
        texts += comments
            .iter()
            .map(|c| c["body"].as_str().unwrap().len())
            .sum::<usize>();
    }
    assert!(texts <= 240_000, "{texts}");
}

/// GitHub's body is on stdout, and gh's own line has no reason in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_comes_with_githubs_reason() {
    let day = Day::new(json!({})).await;
    day.item(482).await;
    day.change(|s| the(s, 482)["author"] = json!("ana"));
    for (event, reason) in [
        (
            json!({ "event": "approve" }),
            "Can not approve your own pull request",
        ),
        (
            json!({ "event": "comment", "comments": [{ "path": "no/such.ts", "line": 1, "body": "x" }] }),
            "Pull request review thread path is invalid",
        ),
    ] {
        let mut data = json!({ "repo": "acme/shop", "number": 482, "commit_sha": HEAD });
        data.as_object_mut()
            .unwrap()
            .extend(event.as_object().unwrap().clone());
        let (_, words) = day.refused("github::pr::review", data).await;
        assert!(words.contains(reason), "{words}");
    }
    let dismiss =
        json!({ "repo": "acme/shop", "number": 482, "review_id": 1, "message": "No longer" });
    let (_, words) = day.refused("github::pr::dismiss-review", dismiss).await;
    assert!(words.contains("Not Found"), "{words}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_repository_that_is_not_there_is_said_in_its_place() {
    let day = Day::new(json!({})).await;
    let asked = json!({ "repos": ["acme/gone", "acme/shop"] });
    let got = day.call("github::pending", asked).await;
    let repos = got["repos"].as_array().unwrap();
    let row = |name: &str| repos.iter().find(|r| r["repo"] == name).unwrap();
    assert!(!row("acme/shop")["items"].as_array().unwrap().is_empty());
    assert_eq!(row("acme/shop")["problem"], Value::Null);
    assert_eq!(row("acme/gone")["problem"]["code"], "not_found");
    assert_eq!(row("acme/gone")["items"], json!([]));
    // It is not one more thing GitHub kept back from the whole list.
    assert_eq!(got["problems"], json!([]));
    let only = json!({ "repos": ["acme/gone"] });
    let got = day.call("github::pending", only).await;
    assert_eq!(got["repos"][0]["problem"]["code"], "not_found");
    let (code, _) = day
        .refused("github::repo::overview", json!({ "repo": "acme/gone" }))
        .await;
    assert_eq!(code, "not_found");
}

/// GitHub gives a query ten seconds, and answers `HTTP 502` to one that takes
/// more: a read is asked once again, and a write never is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_that_github_gave_up_on_is_asked_again() {
    let day = Day::new(json!({})).await;
    let gives_up = |times: u64| {
        let mut state = read(&day.state());
        state["gives_up"] = json!(times);
        std::fs::write(day.state(), state.to_string()).unwrap();
    };
    day.item(482).await;
    gives_up(1);
    let got = day.call("github::pending", json!({})).await;
    assert_eq!((&got["late"], &got["next"]), (&Value::Null, &Value::Null));
    assert!(!got["order"].as_array().unwrap().is_empty());
    gives_up(1);
    let viewed = json!({ "repo": "acme/shop", "number": 482, "path": "inventory/src/sync.ts", "viewed": true });
    day.call("github::pr::viewed", viewed).await;
    gives_up(24);
    let (code, words) = day
        .refused("github::pending", json!({ "fresh": true, "limit": 9 }))
        .await;
    assert_eq!(code, "github_error");
    assert!(words.contains("HTTP 502"), "{words}");
}

/// The page after another begins where that one ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pages_of_what_waits_have_each_thing_once() {
    let day = Day::new(json!({})).await;
    let keys = |got: &Value| -> Vec<String> {
        let refs = got["order"].as_array().unwrap().iter();
        refs.map(|r| format!("{}#{}", r["repo"], r["number"]))
            .collect()
    };
    let mut whole = keys(&day.call("github::pending", json!({})).await);
    let mut paged = Vec::new();
    let mut ask = json!({ "limit": 2 });
    for _ in 0..12 {
        let got = day.call("github::pending", ask.clone()).await;
        paged.extend(keys(&got));
        if got["next"].is_null() {
            break;
        }
        ask["before"] = got["next"].clone();
    }
    whole.sort();
    paged.sort();
    assert_eq!(paged, whole);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_what_writes_makes_the_lists_old() {
    let day = Day::new(json!({})).await;
    let reads = |runs: Vec<Value>| runs.iter().filter(|r| r[1] == "graphql").count();
    day.call("github::pending", json!({})).await;
    let first = reads(day.runs());
    // An agent that looks around.
    for args in [
        json!(["pr", "list", "-R", "acme/shop"]),
        json!(["auth", "status"]),
        json!(["api", "repos/acme/shop/pulls/482"]),
        json!(["search", "prs", "cart"]),
    ] {
        let _ = day
            .engine
            .ask("github::exec", json!({ "args": args }))
            .await;
    }
    let path = json!({ "path": "repos/acme/shop/pulls/482" });
    day.call("github::api", path).await;
    day.call("github::pending", json!({})).await;
    assert_eq!(reads(day.runs()), first, "nothing was written");
    let close = json!({ "args": ["issue", "close", "478", "-R", "acme/shop"] });
    day.call("github::exec", close).await;
    let left = day.call("github::pending", json!({})).await;
    assert!(
        reads(day.runs()) > first && !left["order"].to_string().contains("478"),
        "{}",
        left["order"]
    );
}

/// Each write, and what the next read says of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_write_the_next_read_is_a_new_one() {
    let day = Day::new(json!({})).await;
    day.change(|s| {
        *s = json!({ "now": "2026-12-18T17:26:00Z", "labels": { "area: a, b": ["ededed", ""], "say \"hi\"": ["ededed", ""] } });
    });
    let on = |number: u64, more: Value| {
        let mut data = json!({ "repo": "acme/shop", "number": number });
        data.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        data
    };
    let odd = json!(["area: a, b", "say \"hi\""]);
    for (number, function, data, place, wants) in [
        (
            478,
            "github::issue::edit",
            on(478, json!({ "add_labels": odd, "title": "Sold twice" })),
            "/card/title",
            json!("Sold twice"),
        ),
        (
            478,
            "github::issue::comment",
            on(478, json!({ "body": "Mine" })),
            "/card/comments",
            json!(4),
        ),
        (
            478,
            "github::issue::close",
            on(478, json!({})),
            "/card/state",
            json!("CLOSED"),
        ),
        (
            478,
            "github::issue::reopen",
            on(478, json!({})),
            "/card/state",
            json!("OPEN"),
        ),
        (
            482,
            "github::pr::comment",
            on(482, json!({ "body": "Mine" })),
            "/card/comments",
            json!(3),
        ),
        (
            482,
            "github::pr::edit",
            on(482, json!({ "add_labels": odd, "title": "Wait for it" })),
            "/card/title",
            json!("Wait for it"),
        ),
        (
            482,
            "github::pr::review",
            on(482, json!({ "event": "approve" })),
            "/pull/my_review/approved",
            json!(true),
        ),
        (
            482,
            "github::pr::ready",
            on(482, json!({ "undo": true })),
            "/card/pr/draft",
            json!(true),
        ),
        (
            482,
            "github::pr::ready",
            on(482, json!({ "reviewers": ["leo"] })),
            "/card/pr/draft",
            json!(false),
        ),
        (
            482,
            "github::pr::merge",
            on(482, json!({ "method": "squash", "auto": true })),
            "/card/pr/auto_merge",
            json!(true),
        ),
        (
            482,
            "github::pr::disable-auto-merge",
            on(482, json!({})),
            "/card/pr/auto_merge",
            json!(false),
        ),
        (
            482,
            "github::run::rerun",
            json!({ "repo": "acme/shop", "run_id": 482001, "failed": true }),
            "/card/pr/checks/failed",
            json!(0),
        ),
    ] {
        let before = day.item(number).await;
        assert_ne!(
            before.pointer(place),
            Some(&wants),
            "{function} has to change {place}"
        );
        day.call(function, data).await;
        let after = day.item(number).await;
        assert_eq!(after.pointer(place), Some(&wants), "{function}");
    }
    for number in [478, 482] {
        let labels = day.item(number).await["card"]["labels"].to_string();
        assert!(
            labels.contains("area: a, b") && labels.contains("say \\\"hi\\\""),
            "{labels}"
        );
    }
    let file = json!({ "repo": "acme/shop", "number": 482, "path": "inventory/src/sync.ts" });
    let viewed =
        async || day.call("github::pr::files", file.clone()).await["files"][0]["viewed"].clone();
    assert_eq!(viewed().await, false);
    let mut mark = file.clone();
    mark["viewed"] = json!(true);
    day.call("github::pr::viewed", mark).await;
    assert_eq!(viewed().await, true);
    // An answer in a thread, and a review taken back.
    let thread = async || {
        day.call(
            "github::pr::files",
            json!({ "repo": "acme/shop", "number": 482, "patches": true }),
        )
        .await["threads"][0]
            .clone()
    };
    let before = thread().await;
    let id = before["comment_id"].as_u64().unwrap();
    let reply = json!({ "repo": "acme/shop", "number": 482, "comment_id": id, "body": "Done" });
    day.call("github::pr::reply", reply).await;
    let said = |t: &Value| t["comments"].as_array().unwrap().len();
    assert_eq!(said(&thread().await), said(&before) + 1);
    let mine = day.item(482).await["pull"]["my_review"]["id"].clone();
    let dismiss =
        json!({ "repo": "acme/shop", "number": 482, "review_id": mine, "message": "Not yet" });
    day.call("github::pr::dismiss-review", dismiss).await;
    assert_eq!(day.item(482).await["pull"]["my_review"], Value::Null);
    // What is new in the list.
    let open = async || {
        let got = day.call("github::repo::overview", json!({ "repo": "acme/shop" }));
        let got = got.await;
        (got["open_prs"].clone(), got["open_issues"].clone())
    };
    let (prs, issues) = open().await;
    let more = |n: &Value| json!(n.as_u64().unwrap() + 1);
    let new = json!({ "repo": "acme/shop", "title": "New", "body": "", "labels": odd });
    day.call("github::issue::create", new).await;
    assert_eq!(open().await, (prs.clone(), more(&issues)));
    let revert = json!({ "repo": "acme/shop", "number": 475 });
    day.call("github::pr::revert", revert).await;
    assert_eq!(open().await, (more(&prs), more(&issues)));
}

/// Their own draft waits for them, and leaves the drafts when they say so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn out_of_draft_and_back_with_who_is_asked() {
    let day = Day::new(json!({})).await;
    day.item(474).await;
    let suggested = json!([["mira", false, true], ["leo", true, false]]);
    day.change(|s| {
        the(s, 474)["author"] = json!("ana");
        the(s, 474)["suggested"] = suggested;
    });
    let waits = async || {
        let got = day.call("github::pending", json!({ "fresh": true })).await;
        let shop = got["repos"].as_array().unwrap().iter();
        let shop = shop.clone().find(|r| r["repo"] == "acme/shop").unwrap();
        let mut items = shop["items"].as_array().unwrap().iter();
        let found = items.find(|i| i["number"] == 474);
        (
            found.map_or(Value::Null, |i| i["waits"]["reason"].clone()),
            got["order"].as_array().unwrap().len(),
        )
    };
    day.call("github::pr::viewed", json!({ "repo": "acme/billing", "number": 212, "path": "invoice/footer.html", "viewed": true })).await;
    let (reason, all) = waits().await;
    assert_eq!(reason, "draft");
    let of = json!({ "repo": "acme/shop", "number": 474 });
    let who = day.call("github::repo::choices", of.clone()).await["suggested"].clone();
    assert_eq!(
        who,
        json!([
            { "who": { "login": "mira", "name": "Mira", "bot": false }, "wrote": false, "reviewed": true },
            { "who": { "login": "leo", "name": "Leo", "bot": false }, "wrote": true, "reviewed": false }
        ])
    );
    let ready = async |more: Value| {
        let mut data = of.clone();
        let more = more.as_object().unwrap().clone();
        data.as_object_mut().unwrap().extend(more);
        day.call("github::pr::ready", data).await
    };
    let item = async || {
        let got = day.item(474).await;
        let to = |p: &str| got.pointer(p).unwrap().clone();
        (
            to("/card/pr/draft"),
            to("/card/pr/waits_for"),
            to("/can/ready"),
        )
    };
    assert_eq!(item().await, (json!(true), json!([]), json!(true)));
    // Out of draft, and somebody who cannot be asked: both are said.
    let half = ready(json!({ "reviewers": ["mira", "nobody"] })).await;
    assert_eq!(
        (&half["draft"], &half["asked"]),
        (&json!(false), &json!([]))
    );
    let why = half["not_asked"]["message"].as_str().unwrap();
    assert!(
        why.contains("only be requested from collaborators"),
        "{why}"
    );
    assert_eq!(item().await.0, false);
    // It is no draft any more, and nothing else of it waits for her.
    assert_eq!(waits().await, (Value::Null, all - 1));
    // The same again asks the ones that are left.
    let again = ready(json!({ "reviewers": ["mira"] })).await;
    assert_eq!(
        again,
        json!({ "draft": false, "unchanged": true, "asked": ["mira"], "not_asked": null })
    );
    assert_eq!(item().await.1[0]["login"], "mira");
    let back = ready(json!({ "undo": true })).await;
    assert_eq!(
        (&back["draft"], &back["unchanged"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(item().await.0, true);
    // Nothing is sent of what cannot be meant.
    let sent = day.runs().len();
    for more in [
        json!({ "reviewers": ["mira"], "undo": true }),
        json!({ "reviewers": ["a b"] }),
        json!({ "reviewers": ["../x"] }),
        json!({ "reviewers": [""] }),
        // GitHub would ask acme's team of that name.
        json!({ "reviewers": ["mira", "norte/web"] }),
    ] {
        let mut data = of.clone();
        let more = more.as_object().unwrap().clone();
        data.as_object_mut().unwrap().extend(more);
        let (code, _) = day.refused("github::pr::ready", data).await;
        assert_eq!(code, "invalid_reviewer");
    }
    assert_eq!(day.runs().len(), sent);
    // One of this organization goes, however it is written.
    let team = ready(json!({ "reviewers": ["ACME/web"] })).await;
    let why = team["not_asked"]["message"].as_str().unwrap();
    assert!(why.contains("not a collaborator of the acme/shop"), "{why}");
    ready(json!({ "undo": true })).await;
    // One that does not leave the draft is one error, and nobody is asked.
    day.change(|s| the(s, 474)["state"] = json!("CLOSED"));
    let mut data = of;
    data["reviewers"] = json!(["leo"]);
    day.refused("github::pr::ready", data).await;
    let runs = day.runs();
    assert!(
        !runs
            .last()
            .unwrap()
            .to_string()
            .contains("requested_reviewers")
    );
}

/// The part of the list that GitHub does not give is said, in each row.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_without_its_checks_says_so() {
    let day = Day::new(json!({})).await;
    day.item(482).await;
    let numbers = |got: &Value| got["order"].to_string();
    let of = |got: &Value, number: u64| {
        let repos = got["repos"].as_array().unwrap().iter();
        let mut items = repos.flat_map(|r| r["items"].as_array().unwrap());
        items.find(|i| i["number"] == number).cloned()
    };
    let fresh = json!({ "fresh": true });
    for (part, name) in [("...PullMerge", "merge"), ("...PullChecks", "checks")] {
        day.change(|s| s["fails_on"] = json!(part));
        let got = day.call("github::pending", fresh.clone()).await;
        assert_eq!(got["problems"][0]["code"], "not_answered", "{name}");
        // A review that was asked of her waits either way.
        let review = of(&got, 477).unwrap();
        assert_eq!(review["pr"]["unread"], json!([name]));
        assert!(review["pr"]["head_sha"].as_str().unwrap().len() > 6);
        assert_eq!(review["pr"]["ready"], false);
        // Approved and with a failed check: neither is known to be so.
        let approved = of(&got, 482).map(|c| c["waits"]["reason"].clone());
        assert_ne!(approved, Some(json!("ready")));
    }
    day.change(|s| s["fails_on"] = Value::Null);
    let whole = day.call("github::pending", fresh.clone()).await;
    assert_eq!(whole["problems"], json!([]));
    assert_eq!(of(&whole, 477).unwrap()["pr"]["unread"], json!([]));
    // With a whole one from before, that is the better answer.
    day.change(|s| s["fails_on"] = json!("...PullChecks"));
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    let late = day.call("github::pending", fresh).await;
    assert_eq!(late["late"]["code"], "github_error");
    assert_eq!(numbers(&late), numbers(&whole));
}

/// A newest commit without checks, and the one before it that had some.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_no_checks_the_last_run_is_an_older_commits() {
    let day = Day::new(json!({})).await;
    let before = day.item(482).await;
    assert_eq!(before["pull"]["last_run"], Value::Null);
    day.change(|s| {
        let item = the(s, 482);
        item["before"] = json!({ "a7733e1": item["checks"] });
        item["checks"] = json!([]);
        item["conflicts"] = json!(true);
    });
    day.call(
        "github::issue::comment",
        json!({ "repo": "acme/shop", "number": 478, "body": "x" }),
    )
    .await;
    let got = day.item(482).await;
    let run = &got["pull"]["last_run"];
    assert_eq!(
        (&run["commit"]["sha"], &run["behind"]),
        (&json!("a7733e1"), &json!(1))
    );
    assert_eq!(run["checks"], before["pull"]["checks"]);
    assert_eq!(got["pull"]["checks"], json!([]));
    // None of them had any.
    day.change(|s| the(s, 482)["before"] = json!({}));
    day.call(
        "github::issue::comment",
        json!({ "repo": "acme/shop", "number": 478, "body": "y" }),
    )
    .await;
    assert_eq!(day.item(482).await["pull"]["last_run"], Value::Null);
}

/// `gh auth switch` changes who asks without a word to the worker.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_belongs_to_the_account_it_was_read_with() {
    let day = Day::new(json!({ "token": "" })).await;
    let active = day.folder.path().join("active-login");
    let other = day.folder.path().join("leo.json");
    std::fs::write(&active, day.state().to_str().unwrap()).unwrap();
    std::fs::write(&other, r#"{"now":"2026-12-18T17:26:00Z"}"#).unwrap();
    let ana = day.call("github::pending", json!({})).await;
    assert_eq!(ana["viewer"]["login"], "ana");
    std::fs::write(&active, other.to_str().unwrap()).unwrap();
    // The first answer makes the state; then it is leo's.
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    day.call(
        "github::item",
        json!({ "repo": "acme/shop", "number": 482 }),
    )
    .await;
    let mut state = read(&other);
    state["login"] = json!("leo");
    state["fails"] = json!("error connecting to api.github.com");
    std::fs::write(&other, state.to_string()).unwrap();
    // GitHub does not answer: what stands in is never another person's list.
    let (code, _) = day.refused("github::pending", json!({})).await;
    assert_eq!(code, "offline");
    state["fails"] = Value::Null;
    std::fs::write(&other, state.to_string()).unwrap();
    let leo = day.call("github::pending", json!({})).await;
    assert_eq!(leo["viewer"]["login"], "leo");
}

/// The switch comes between the look at whose token it is and the read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_read_during_a_switch_is_not_kept_for_the_one_before() {
    let day = Day::new(json!({ "token": "" })).await;
    let (ana, leo) = (day.state(), day.folder.path().join("leo.json"));
    let active = day.folder.path().join("active-login");
    std::fs::write(&active, ana.to_str().unwrap()).unwrap();
    day.call("github::pending", json!({})).await;
    let mut state = read(&ana);
    state["login"] = json!("leo");
    std::fs::write(&leo, state.to_string()).unwrap();
    let switch = day.folder.path().join("switch-login");
    std::fs::write(&switch, leo.to_str().unwrap()).unwrap();
    assert_eq!(day.item(482).await["viewer"]["login"], "leo");
    assert!(!switch.exists(), "gh was asked as ana, and read as leo");
    // Ana is back before what was read grows old.
    std::fs::write(&active, ana.to_str().unwrap()).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    assert_eq!(day.item(482).await["viewer"]["login"], "ana");
}

const NOW: &str = "2026-12-18T17:26:00Z";

/// A day of nobody's yet, for gh signed in as ana and as leo: their states, and
/// how gh becomes leo's (or nobody's, with "") once a run with `been` was there
/// and before one with `now`.
async fn two_accounts(ana: Value, leo: Value) -> (Day, [PathBuf; 2]) {
    let day = Day::new(json!({ "token": "" })).await;
    let files = [day.state(), day.folder.path().join("leo.json")];
    for (file, state) in files.iter().zip([ana, leo]) {
        std::fs::write(file, state.to_string()).unwrap();
    }
    let active = day.folder.path().join("active-login");
    std::fs::write(active, files[0].to_str().unwrap()).unwrap();
    (day, files)
}
fn switch(day: &Day, been: &str, now: &str, to: &str) {
    let words = format!("{been}\n{now}\n{to}");
    std::fs::write(day.folder.path().join("switch-then"), words).unwrap();
}

/// GitHub leaves the checks out for ana, who has no whole list of before. Then
/// gh is leo's, or nobody's, and that one is given nothing at all: what came of
/// hers is no answer for them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_without_its_checks_is_only_for_who_it_was_read_for() {
    let part = json!({ "now": NOW, "fails_on": "...PullChecks" });
    let down = json!({ "now": NOW, "fails": "error connecting to api.github.com" });
    for (to, wants) in [("leo", "offline"), ("", "not_signed_in")] {
        let (day, [_, leo]) = two_accounts(part.clone(), down.clone()).await;
        let to = if to.is_empty() {
            ""
        } else {
            leo.to_str().unwrap()
        };
        switch(&day, "api graphql", "auth token", to);
        let (code, words) = day.refused("github::pending", json!({})).await;
        assert_eq!(code, wants, "{words}");
        let switched = !day.folder.path().join("switch-then").exists();
        assert!(switched, "her list was read before that");
    }
    // Leo is given his own, without its checks too.
    let mut his = part.clone();
    his["login"] = json!("leo");
    let (day, [_, leo]) = two_accounts(part, his).await;
    switch(&day, "api graphql", "auth token", leo.to_str().unwrap());
    let his = day.call("github::pending", json!({})).await;
    assert_eq!(his["problems"][0]["code"], "not_answered");
    assert_eq!(his["viewer"]["login"], "leo");
}

/// Out of draft and who is asked are two writes, and of one person.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_takes_it_out_of_draft_is_who_asks() {
    let ready = json!({ "repo": "acme/shop", "number": 474, "reviewers": ["mira"] });
    let whole = json!({ "now": NOW });
    let asked = |file: &Path| {
        let runs = read(file)["calls"].as_array().cloned().unwrap_or_default();
        let asks = |run: &&Value| run.to_string().contains("requested_reviewers");
        runs.iter().filter(asks).count()
    };
    // Somebody else signs in between the two: nobody is asked, and it says so.
    let (day, [ana, leo]) = two_accounts(whole.clone(), whole.clone()).await;
    day.item(474).await;
    switch(&day, "pr ready", "auth token", leo.to_str().unwrap());
    let half = day.call("github::pr::ready", ready.clone()).await;
    assert_eq!(
        (&half["draft"], &half["asked"], &half["not_asked"]["code"]),
        (&json!(false), &json!([]), &json!("account_changed"))
    );
    assert_eq!((asked(&ana), asked(&leo)), (0, 0));
    // Or when all but the asking itself was done: it is still hers.
    let (day, [ana, leo]) = two_accounts(whole.clone(), whole.clone()).await;
    day.item(474).await;
    switch(
        &day,
        "pr ready",
        "requested_reviewers",
        leo.to_str().unwrap(),
    );
    let both = day.call("github::pr::ready", ready).await;
    assert_eq!(
        (&both["draft"], &both["asked"], &both["not_asked"]),
        (&json!(false), &json!(["mira"]), &Value::Null)
    );
    assert_eq!((asked(&ana), asked(&leo)), (1, 0));
}

/// From nothing to a pull request's branch without a checkout.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_and_its_commits_need_no_checkout() {
    let day = Day::new(json!({})).await;
    let new = |more: Value| on_shop(json!({ "branch": "fix/cart" }), more);
    let made = day.call("github::branch::create", new(json!({}))).await;
    let start = "1".repeat(40);
    assert_eq!(made, json!({ "head_sha": start }));
    let (code, words) = day.refused("github::branch::create", new(json!({}))).await;
    assert_eq!(code, "branch_exists", "{words}");
    // From another branch, from a commit, and from what is not there.
    for (branch, from) in [("two", "fix/cart"), ("three", start.as_str())] {
        let made = day
            .call(
                "github::branch::create",
                new(json!({ "branch": branch, "from": from })),
            )
            .await;
        assert_eq!(made["head_sha"], json!(start));
    }
    for from in ["no/such", &"2".repeat(40)] {
        let from = new(json!({ "branch": "four", "from": from }));
        let (code, words) = day.refused("github::branch::create", from).await;
        assert_eq!(code, "not_found", "{words}");
    }

    let commit = |head: &str, more: Value| {
        let call = json!({
            "branch": "fix/cart", "head_sha": head, "message": "Fix the cart\n\nIt was empty.",
            "files": [{ "path": "cart.ts", "content": "ok\n" }], "delete": ["old.ts"]
        });
        on_shop(call, more)
    };
    let first = day
        .call("github::commit::create", commit(&start, json!({})))
        .await;
    let head = first["head_sha"].as_str().unwrap().to_string();
    assert!(first["url"].as_str().unwrap().ends_with(&head), "{first}");
    // The next one builds on it, and not on what was there before.
    day.call("github::commit::create", commit(&head, json!({})))
        .await;
    let (code, words) = day
        .refused("github::commit::create", commit(&head, json!({})))
        .await;
    assert_eq!(code, "head_moved", "{words}");

    let kept = read(&day.state())["commits"].clone();
    assert_eq!(kept.as_array().unwrap().len(), 2);
    assert_eq!(
        (&kept[0]["message"], &kept[0]["fileChanges"]),
        (
            &json!({ "headline": "Fix the cart", "body": "It was empty." }),
            &json!({
                "additions": [{ "path": "cart.ts", "contents": "b2sK" }],
                "deletions": [{ "path": "old.ts" }]
            })
        )
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_never_goes_where_it_was_not_meant_to() {
    let day = Day::new(json!({})).await;
    let start = "1".repeat(40);
    let commit = |more: Value| {
        let call = json!({
            "branch": "fix/cart", "head_sha": start, "message": "m",
            "files": [{ "path": "a", "content": "" }]
        });
        on_shop(call, more)
    };
    day.call(
        "github::branch::create",
        on_shop(json!({ "branch": "fix/cart" }), json!({})),
    )
    .await;
    for (more, wants) in [
        (json!({ "branch": "main" }), "default_branch"),
        (json!({ "branch": "no/such" }), "not_found"),
        // Never read as main, by GitHub either.
        (json!({ "branch": "refs/heads/main" }), "not_found"),
        (json!({ "branch": "Main" }), "not_found"),
        (json!({ "head_sha": "2".repeat(40) }), "head_moved"),
        (json!({ "head_sha": "1111111" }), "invalid_commit"),
        (json!({ "files": [] }), "no_changes"),
    ] {
        let (code, words) = day.refused("github::commit::create", commit(more)).await;
        assert_eq!(code, wants, "{words}");
    }
    // GitHub does not say which branch is the default one.
    day.change(|s| s["headless"] = json!(true));
    let (code, words) = day
        .refused("github::commit::create", commit(json!({})))
        .await;
    assert_eq!(code, "default_branch", "{words}");
    assert!(words.contains("did not say"), "{words}");
    day.change(|s| s["headless"] = json!(false));
    // Somebody pushes after the look and before the write: GitHub sees it.
    day.change(|s| s["pushes"] = json!({ "fix/cart": "3".repeat(40) }));
    let (code, words) = day
        .refused("github::commit::create", commit(json!({})))
        .await;
    assert_eq!(code, "head_moved", "{words}");
    let state = read(&day.state());
    assert_eq!(state["commits"], Value::Null);
    assert_eq!(state["branches"]["shop"]["fix/cart"], "3".repeat(40));
}

/// At the look and at the write.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_github_keeps_back_is_said_as_what_it_is() {
    let day = Day::new(json!({})).await;
    let new = |branch: &str| on_shop(json!({ "branch": branch }), json!({}));
    let made = day.call("github::branch::create", new("fix/cart")).await;
    let commit = json!({ "branch": "fix/cart", "head_sha": made["head_sha"], "message": "m", "delete": ["a"] });
    let commit = on_shop(commit, json!({}));
    for (kind, said, wants) in [
        (
            "FORBIDDEN",
            "Resource protected by organization SAML enforcement.",
            "saml",
        ),
        (
            "INSUFFICIENT_SCOPES",
            "Your token needs the workflow scope",
            "missing_scope",
        ),
        (
            "FORBIDDEN",
            "Resource not accessible by personal access token",
            "forbidden",
        ),
    ] {
        for (field, function, call) in [
            ("repository", "github::branch::create", new("two")),
            ("repository", "github::commit::create", commit.clone()),
            ("createRef", "github::branch::create", new("two")),
            (
                "createCommitOnBranch",
                "github::commit::create",
                commit.clone(),
            ),
        ] {
            day.change(|s| s["withheld"] = json!({ field: [kind, said] }));
            let (code, words) = day.refused(function, call).await;
            assert_eq!((code.as_str(), words.as_str()), (wants, said), "{field}");
        }
    }
    let state = read(&day.state());
    assert_eq!(state["commits"], Value::Null);
    assert_eq!(state["branches"]["shop"]["two"], Value::Null);
}

/// What was kept of a pull request is read again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_shows_in_the_pull_request_of_its_branch() {
    let day = Day::new(json!({})).await;
    let before = day.item(482).await["card"]["pr"]["head_sha"].clone();
    assert_eq!(before, HEAD);
    let branch = the(&mut read(&day.state()), 482)["head"].clone();
    let commit =
        json!({ "branch": branch, "head_sha": HEAD, "message": "m", "delete": ["old.ts"] });
    let made = day
        .call("github::commit::create", on_shop(commit, json!({})))
        .await;
    assert_eq!(
        day.item(482).await["card"]["pr"]["head_sha"],
        made["head_sha"]
    );
}

/// A call about acme/shop, with `more` over it.
fn on_shop(mut call: Value, more: Value) -> Value {
    let own = call.as_object_mut().unwrap();
    own.insert("repo".into(), json!("acme/shop"));
    own.extend(more.as_object().unwrap().clone());
    call
}

const RULES: [(&str, &str); 1] = [("GITHUB_REPOSITORY_RULES", "true")];

fn pull(repo: &str) -> Value {
    json!({ "repo": repo, "title": "Fix it", "body": "It was broken.", "head": "fix/it" })
}

fn opened(state: &Value) -> usize {
    let items = state["items"].as_array().unwrap();
    items.iter().filter(|i| i["title"] == "Fix it").count()
}

/// What an approval policy, which sees only a function's name, rests on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_request_goes_where_the_repository_rules_let_it() {
    let rules = json!({ "ask": ["acme/billing"], "refuse": ["Acme/Mailer"] });
    let day = Day::with(json!({ "repository_rules": rules }), &RULES).await;
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    day.call("github::pending", json!({})).await;
    day.change(|s| {
        s["moved"] = json!({ "old-billing": "billing", "old-shop": "shop", "post": "mailer" })
    });

    // On no list: it opens. A maintainer may be named.
    let mut named = pull("acme/shop");
    named["body"] = json!("@mira, could you look?");
    named["repo"] = json!("ACME/old-shop");
    let made = day.call(create, named).await;
    assert!(made["output"].as_str().unwrap().contains("acme/shop/pull/"));
    assert_eq!(opened(&read(&day.state())), 1);
    // Under GitHub's own name, and nobody else may push to the branch.
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(r#""-R","acme/shop""#), "{ran}");
    assert!(ran.contains("--no-maintainer-edit"), "{ran}");

    // However the name is written, and whatever it was before.
    for repo in ["acme/billing", "ACME/Billing", "acme/old-billing"] {
        let (code, words) = day.refused(create, pull(repo)).await;
        assert_eq!(code, "ask_first", "{words}");
        assert!(words.contains(any), "{words}");
    }
    for (function, repo) in [
        (create, "acme/mailer"),
        (create, "acme/Post"),
        (any, "ACME/MAILER"),
        (any, "acme/post"),
    ] {
        let (code, words) = day.refused(function, pull(repo)).await;
        assert_eq!(code, "takes_none", "{words}");
    }
    // Nobody can tell which one that is.
    let (code, words) = day.refused(create, pull("acme/gone")).await;
    assert_eq!(code, "ask_first", "{words}");
    assert_eq!(opened(&read(&day.state())), 1);

    // GitHub says nothing of an entry: refused is refused, by its name.
    // What isn't may be that one.
    day.change(|s| s["withheld_parts"] = json!(["r1"]));
    for function in [create, any] {
        day.refused_as("rules_unreadable", function, pull("acme/shop"))
            .await;
        day.refused_as("takes_none", function, pull("acme/mailer"))
            .await;
    }
    // And of the repository itself.
    day.change(|s| s["withheld_parts"] = json!(["r0"]));
    day.refused_as("ask_first", create, pull("acme/shop")).await;
    for function in [create, any] {
        day.refused_as("takes_none", function, pull("Acme/mailer"))
            .await;
    }
    day.refused_as("github_error", any, pull("acme/shop")).await;
    // Half an answer for a reason that is not about the part: none.
    day.change(|s| s["withheld_as"] = json!("RATE_LIMITED"));
    for function in [create, any] {
        day.refused_as("rate_limited", function, pull("acme/shop"))
            .await;
    }
    day.change(|s| s["withheld_parts"] = json!([]));
    assert_eq!(opened(&read(&day.state())), 1);

    day.refused_as("github_error", any, pull("acme/gone")).await;
    // Not left out in silence.
    for function in [create, any] {
        let mut odd = pull("acme/shop");
        odd["reviewers"] = json!(["mira"]);
        let (_, words) = day.refused(function, odd).await;
        assert!(words.contains("not taken"), "{words}");
    }
    assert_eq!(opened(&read(&day.state())), 1);

    // Once a person said yes, and to the name they read.
    let (code, words) = day.refused(any, pull("acme/old-billing")).await;
    assert_eq!(code, "moved", "{words}");
    assert!(words.contains("acme/billing"), "{words}");
    let mut long = pull("acme/billing");
    long["head"] = json!("h".repeat(250));
    let (code, words) = day.refused(any, long).await;
    assert_eq!(code, "too_long", "{words}");
    day.call(any, pull("Acme/Billing")).await;
    assert_eq!(opened(&read(&day.state())), 2);
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains("--no-maintainer-edit"), "{ran}");

    // GitHub answers nothing: neither opens one.
    day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
    for function in [create, any] {
        let (code, words) = day.refused(function, pull("acme/shop")).await;
        assert_eq!(code, "offline", "{words}");
    }
    day.change(|s| s["fails"] = Value::Null);
    assert_eq!(opened(&read(&day.state())), 2);
    let info = day.call("github::info", json!({})).await;
    assert_eq!(info["repository_rules"], true);
}

/// A mistake in the lists asks more often, never less.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_whole_rules_a_person_is_asked_everywhere() {
    for config in [
        json!({}),
        json!({ "repository_rules": { "ask": [] } }),
        json!({ "repository_rules": { "refuse": ["acme/mailer"] } }),
        json!({ "repository_rules": { "ask": ["acme/gone"], "refuse": [] } }),
        json!({ "repository_rules": { "ask": ["billing"], "refuse": [] } }),
    ] {
        let day = Day::with(config.clone(), &RULES).await;
        let (code, words) = day.refused("github::pr::create", pull("acme/shop")).await;
        assert_eq!(code, "ask_first", "{config}: {words}");
        assert_eq!(opened(&read(&day.state())), 0);
        day.call("github::pr::create-any", pull("acme/shop")).await;
        assert_eq!(opened(&read(&day.state())), 1);
    }
    let empty = json!({ "repository_rules": { "ask": [], "refuse": [] } });
    let day = Day::with(empty, &RULES).await;
    day.call("github::pr::create", pull("acme/shop")).await;
}

/// It may be the very project that takes nothing, and a yes would open it there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn while_an_entry_of_refuse_is_not_known_nothing_is_opened() {
    let none = json!([]);
    for (entry, ask, says) in [
        ("nobody/*", &none, "no nobody/*"),
        ("acme/gone", &none, "no acme/gone"),
        ("billing", &none, "\"billing\" in repository_rules.refuse"),
        // The other list is missing too.
        ("acme/mailr", &Value::Null, "no acme/mailr"),
    ] {
        let rules = json!({ "repository_rules": { "ask": ask, "refuse": [entry] } });
        let day = Day::with(rules, &RULES).await;
        for id in ["github::pr::create", "github::pr::create-any"] {
            let (code, words) = day.refused(id, pull("acme/shop")).await;
            assert_eq!(code, "rules_unreadable", "{id} {entry}: {words}");
            assert!(words.contains(says), "{id} {entry}: {words}");
        }
        assert_eq!(opened(&read(&day.state())), 0, "{entry}");
    }
}

/// What the lists say now counts, whoever tells the worker or not: a change, a
/// list written wrong, and a configuration worker that is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_lists_are_read_for_every_call() {
    let rules = json!({ "ask": [], "refuse": [] });
    let day = Day::with(json!({ "repository_rules": rules }), &RULES).await;
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    let whole = read(&day.folder.path().join("config.yaml"));
    let with = |ask: Value| {
        let mut config = whole.clone();
        config["repository_rules"]["ask"] = ask;
        *day.engine.configuration.lock().unwrap() = Some(config);
    };
    day.call(create, pull("acme/shop")).await;
    with(json!(["acme/shop"]));
    day.refused_as("ask_first", create, pull("acme/shop")).await;
    day.call(create, pull("acme/docs")).await;
    // Written wrong: also what was open before asks.
    for ask in [json!("acme/shop"), json!([7]), json!({ "acme/shop": true })] {
        with(ask);
        day.refused_as("ask_first", create, pull("acme/docs")).await;
        day.refused_as("rules_unreadable", any, pull("acme/docs"))
            .await;
        // What else the worker was told still holds.
        day.item(482).await;
    }
    with(json!([]));
    day.call(create, pull("acme/docs")).await;
    // Nothing stored: no list, as before the first one.
    *day.engine.configuration.lock().unwrap() = Some(Value::Null);
    day.refused_as("ask_first", create, pull("acme/docs")).await;
    day.call(any, pull("acme/docs")).await;
    *day.engine.configuration.lock().unwrap() = None;
    day.refused_as("ask_first", create, pull("acme/docs")).await;
    day.refused_as("rules_unreadable", any, pull("acme/docs"))
        .await;
}

/// The lists are of the host gh itself uses, so another one need not know their
/// entries; `refuse` holds everywhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_host_of_its_own_a_person_is_asked() {
    let config = json!({
        "allowed_hosts": ["ghe.example.com"],
        "repository_rules": { "ask": [], "refuse": ["acme/mailer", "nobody/*"] },
    });
    let day = Day::with(config, &RULES).await;
    let there = |name: &str| pull(&format!("ghe.example.com/acme/{name}"));
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    let (code, words) = day.refused(create, there("shop")).await;
    assert_eq!(code, "ask_first", "{words}");
    for function in [create, any] {
        let (code, words) = day.refused(function, there("mailer")).await;
        assert_eq!(code, "takes_none", "{words}");
    }
    day.call(any, there("shop")).await;
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(r#""-R","ghe.example.com/acme/shop""#), "{ran}");
    // The person has to read the name it has now, there too.
    day.change(|s| s["moved"] = json!({ "old-shop": "shop" }));
    let (code, words) = day.refused(any, there("old-shop")).await;
    assert_eq!(code, "moved", "{words}");
    assert!(words.contains("ghe.example.com/acme/shop"), "{words}");

    // Written as a call names it, which no list can: it may well mean this one.
    let config = json!({
        "allowed_hosts": ["ghe.example.com"],
        "repository_rules": { "ask": [], "refuse": ["ghe.example.com/acme/mailer"] },
    });
    let day = Day::with(config, &RULES).await;
    for function in [create, any] {
        day.refused_as("rules_unreadable", function, there("mailer"))
            .await;
    }
}

/// The lists alone do nothing, and there is no second function.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_the_flag_nothing_changes() {
    let rules = json!({ "ask": ["acme/shop"], "refuse": ["acme/*"] });
    let day = Day::new(json!({ "repository_rules": rules })).await;
    day.call("github::pr::create", pull("acme/shop")).await;
    let runs = day.runs();
    assert!(!runs.iter().any(|run| run[1] == "graphql"), "{runs:?}");
    assert!(!json!(runs).to_string().contains("maintainer"), "{runs:?}");
    let info = day.call("github::info", json!({})).await;
    assert_eq!(info["repository_rules"], false);
    assert!(!day.engine.has("github::pr::create-any"));
    // The other writes: one function each, with its labels, and no look.
    let label = json!({ "repo": "acme/shop", "number": 482, "add_labels": ["bug"] });
    day.call("github::pr::edit", label).await;
    let comment = json!({ "repo": "acme/shop", "number": 482, "body": "@mira, look" });
    day.call("github::pr::comment", comment).await;
    let runs = day.runs();
    assert!(!runs.iter().any(|run| run[1] == "graphql"), "{runs:?}");
    for row in &TABLE {
        assert!(!day.engine.has(row.any), "{}", row.any);
        assert_eq!(day.engine.has(row.id), !row.id.ends_with("::label"));
    }
}

/// approval-gate takes a describer only when it is marked read_only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_function_to_ask_about_has_a_line_for_the_person() {
    let day = Day::with(json!({}), &RULES).await;
    let call = json!({ "arguments": pull("acme/billing") });
    let said = day.call("github::pr::create-any::describe", call).await;
    assert_eq!(
        said["summary"],
        r#"GitHub: open a pull request in "acme/billing" into its default branch from "fix/it": "Fix it", "It was broken.""#
    );
    let describer = "github::pr::create-any::describe";
    let asks = day.engine.metadata_of("github::pr::create-any");
    assert_eq!(asks["approval_describe"], describer);
    assert_eq!(day.engine.metadata_of(describer)["read_only"], true);
    let open = day.engine.metadata_of("github::pr::create");
    assert_eq!(open["approval_describe"], Value::Null);
}

/// A call of each row that changes something in acme/shop.
fn call_of(row: &Row, state: &mut Value) -> Value {
    let thread = &the(state, 482)["threads"][0]["comments"][0]["fullDatabaseId"];
    let comment: u64 = thread.as_str().unwrap().parse().unwrap();
    let more = match row.id {
        "github::branch::create" => json!({ "branch": "fix/new" }),
        "github::commit::create" => {
            json!({ "branch": "warehouse-backoff", "head_sha": HEAD, "message": "m", "delete": ["old.ts"] })
        }
        "github::pr::edit" => json!({ "number": 482, "title": "Other" }),
        "github::pr::label" => json!({ "number": 482, "add_labels": ["bug"] }),
        "github::issue::label" => json!({ "number": 478, "remove_labels": ["bug"] }),
        "github::pr::disable-auto-merge" => json!({ "number": 482 }),
        "github::run::cancel" | "github::run::rerun" => json!({ "run_id": 482001 }),
        "github::issue::create" => json!({ "title": "New", "body": "It is." }),
        "github::issue::edit" => json!({ "number": 478, "milestone": "January" }),
        "github::issue::close" => json!({ "number": 478, "reason": "completed" }),
        "github::issue::reopen" => json!({ "number": 473 }),
        "github::issue::comment" => json!({ "number": 478, "body": "Mine" }),
        "github::pr::comment" => json!({ "number": 482, "body": "Mine" }),
        "github::pr::reply" => json!({ "number": 482, "comment_id": comment, "body": "Mine" }),
        "github::pr::review" => json!({ "number": 482, "event": "comment", "body": "Mine" }),
        "github::pr::ready" => json!({ "number": 474 }),
        other => panic!("{other} is new: how is it called?"),
    };
    on_shop(more, json!({}))
}

/// Those that write nothing on `refuse`, whoever was asked.
const REFUSED: [&str; 4] = [
    "github::issue::create",
    "github::pr::edit",
    "github::issue::edit",
    "github::pr::ready",
];

/// All that a write can change.
fn kept(state: &Value) -> Value {
    let branch = &state["branches"]["shop"]["fix/new"];
    json!([state["items"], state["commits"], state["next"], branch])
}

/// acme is the account of the signed-in person, and nobody else is let in.
fn is_mine(state: &mut Value) {
    state["owner"] = json!("U_ana");
    state["access"] = json!(["ana"]);
}

/// A day with the flag on, and the state that every try starts from.
async fn a_day_of_rows() -> (Day, Value) {
    a_day_with(json!({ "ask": ["acme/billing"], "refuse": ["acme/docs"] })).await
}

async fn a_day_with(rules: Value) -> (Day, Value) {
    let config = json!({ "repository_rules": rules, "allowed_hosts": ["ghe.example.com"] });
    let day = Day::with(config, &RULES).await;
    day.item(482).await;
    day.change(|s| {
        s["moved"] = json!({ "old-shop": "shop" });
        // With a workflow, but none that has to do with labels.
        s["workflows"] = json!({ "ci.yml": "on: [push, pull_request]" });
    });
    let start = read(&day.state());
    (day, start)
}

impl Day {
    /// Calls it in a state of its own, and says how it ended and whether
    /// something was written.
    async fn tried(
        &self,
        start: &Value,
        with: impl FnOnce(&mut Value),
        function: &str,
        call: &Value,
    ) -> (Result<Value, String>, bool) {
        self.change(|s| {
            *s = start.clone();
            with(s);
        });
        let before = kept(&read(&self.state()));
        let ended = self.engine.ask(function, call.clone()).await;
        let ended = ended.map_err(|e| format!("{}: {}", e["code"], e["message"]));
        (ended, kept(&read(&self.state())) != before)
    }

    async fn runs_it(&self, start: &Value, with: impl FnOnce(&mut Value), id: &str, call: &Value) {
        let (ended, wrote) = self.tried(start, with, id, call).await;
        assert!(ended.is_ok() && wrote, "{id} {call}: {ended:?}, {wrote}");
    }

    async fn asks(&self, start: &Value, with: impl FnOnce(&mut Value), row: &Row, call: &Value) {
        let (ended, wrote) = self.tried(start, with, row.id, call).await;
        let said = ended.expect_err(row.id);
        assert!(
            said.contains("ask_first") && said.contains(row.any),
            "{} {call}: {said}",
            row.id
        );
        assert!(!wrote, "{} wrote: {said}", row.id);
    }
}

fn also(call: &Value, more: Value) -> Value {
    on_shop(call.clone(), more)
}

async fn row_by_row(part: usize) {
    let (day, start) = a_day_of_rows().await;
    for row in TABLE.iter().skip(part).step_by(4) {
        let mut start = start.clone();
        if row.id == "github::pr::disable-auto-merge" {
            the(&mut start, 482)["auto"] = json!("SQUASH");
        }
        let call = call_of(row, &mut start.clone());
        let old = also(&call, json!({ "repo": "ACME/old-shop" }));
        // Where it may, by any name, and under the one it has now.
        for call in [&call, &old] {
            day.runs_it(&start, is_mine, row.id, call).await;
        }
        let ran = day.runs().pop().unwrap().to_string();
        assert!(!ran.contains("old-shop"), "{ran}");
        // Elsewhere, by any name too.
        for call in [&call, &old] {
            day.asks(&start, |_| {}, row, call).await;
        }
        // Somebody else is signed in now.
        let other = |s: &mut Value| {
            is_mine(s);
            s["login"] = json!("leo");
        };
        day.asks(&start, other, row, &call).await;
        let on_host = also(&call, json!({ "repo": "ghe.example.com/acme/shop" }));
        day.asks(&start, is_mine, row, &on_host).await;

        // A part of the answer is missing.
        let mut parts = vec!["viewer", "r0", "r0.id", "r0.owner", "r0.nameWithOwner"];
        if call["number"].is_u64() {
            parts.extend(["r0.item", "r0.item.repository"]);
        }
        if row.lets == Lets::OwnPull {
            parts.extend(["r0.item.author", "r0.item.autoMergeRequest"]);
        }
        if row.lets == Lets::OnlyMe {
            parts.extend(["r0.isPrivate", "r0.isFork", "r0.collaborators"]);
        }
        parts.extend(["r0.head", "r0.head.tree", "r0.head.workflows"]);
        let is_of_pull = row.id.starts_with("github::pr::") && row.id != "github::pr::comment";
        if is_of_pull {
            parts.extend(["r0.item.commits", "r0.item.headRefOid", "r0.item.baseRef"]);
        }
        match row.id {
            "github::pr::label" => parts.push("r0.item.autoMergeRequest"),
            "github::commit::create" => parts.extend(["r0.branch", "r0.into", "r0.pushed"]),
            "github::run::cancel" => parts.push("r0.databaseId"),
            "github::run::rerun" => parts.extend([
                "r0.databaseId",
                "r0.commit",
                "r0.ran",
                "r0.defaultBranchRef",
            ]),
            _ => {}
        }
        for part in parts {
            let without = |s: &mut Value| {
                is_mine(s);
                s["withheld_parts"] = json!([part]);
            };
            day.asks(&start, without, row, &call).await;
        }

        // Its own, but not as the row wants it.
        let public = |s: &mut Value| {
            is_mine(s);
            s["repos"]["shop"]["private"] = json!(false);
        };
        let shared = |s: &mut Value| {
            is_mine(s);
            s["access"] = json!(["ana", "leo"]);
        };
        let by_push = |s: &mut Value| {
            is_mine(s);
            s["run"] = json!({ "event": "push" });
        };
        match row.lets {
            Lets::OnlyMe => day.asks(&start, public, row, &call).await,
            _ => day.runs_it(&start, public, row.id, &call).await,
        }
        match row.lets {
            Lets::OnlyMe => day.asks(&start, shared, row, &call).await,
            _ => day.runs_it(&start, shared, row.id, &call).await,
        }
        for invited in [json!([{ "id": 1 }]), json!("hidden")] {
            let invites = |s: &mut Value| {
                is_mine(s);
                s["invited"] = invited;
            };
            match row.lets {
                Lets::OnlyMe => day.asks(&start, invites, row, &call).await,
                _ => day.runs_it(&start, invites, row.id, &call).await,
            }
        }
        match row.lets {
            Lets::OwnPullRun => day.asks(&start, by_push, row, &call).await,
            _ => day.runs_it(&start, by_push, row.id, &call).await,
        }

        // A field that is written wrong is not left out in silence.
        for id in [row.id, row.any] {
            let odd = also(&call, json!({ "lables": ["bug"] }));
            let (ended, wrote) = day.tried(&start, is_mine, id, &odd).await;
            let said = ended.expect_err(id);
            assert!(said.contains("not taken") && !wrote, "{id}: {said}");
        }

        // Once a person said yes: anywhere, and to the name they read.
        day.runs_it(&start, |_| {}, row.any, &call).await;
        for (more, wants) in [
            (json!({ "repo": "acme/old-shop" }), "moved"),
            (
                json!({ "repo": format!("acme/{}", "s".repeat(300)) }),
                "too_long",
            ),
        ] {
            let call = also(&call, more);
            let (ended, wrote) = day.tried(&start, is_mine, row.any, &call).await;
            let said = ended.expect_err(row.any);
            assert!(said.contains(wants) && !wrote, "{}: {said}", row.any);
        }
        // Nobody knows what the name or the number means.
        let mut parts = vec!["r0", "r0.id", "r0.nameWithOwner"];
        if call["number"].is_u64() {
            parts.extend(["r0.item", "r0.item.repository"]);
        }
        for part in parts {
            let without = |s: &mut Value| s["withheld_parts"] = json!([part]);
            let (ended, wrote) = day.tried(&start, without, row.any, &call).await;
            let said = ended.expect_err(row.any);
            let is_told = said.contains("github_error");
            assert!(is_told && !wrote, "{} {part}: {said}", row.any);
        }
        // GitHub does not answer.
        for id in [row.id, row.any] {
            let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
            let (ended, wrote) = day.tried(&start, down, id, &call).await;
            let said = ended.expect_err(id);
            assert!(said.contains("offline") && !wrote, "{id}: {said}");
        }

        // What the person reads.
        let describer = day.engine.metadata_of(row.any)["approval_describe"].clone();
        let describer = describer.as_str().unwrap();
        assert_eq!(day.engine.metadata_of(describer)["read_only"], true);
        assert_eq!(
            day.engine.metadata_of(row.id)["approval_describe"],
            Value::Null
        );
        day.change(|s| *s = start.clone());
        let held = json!({ "arguments": call });
        let mut line = String::new();
        // Without GitHub's title it is the number alone, and no title is claimed.
        if let Some(number) = call["number"].as_u64() {
            day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
            let said = day.call(describer, held.clone()).await;
            let said = said["summary"].as_str().unwrap();
            let bare = format!("#{number} in \"acme/shop\"");
            assert!(said.contains(&bare), "{said}");
            day.change(|s| *s = start.clone());
        }
        // It is there when it comes in time.
        for _ in 0..20 {
            let said = day.call(describer, held.clone()).await;
            line = said["summary"].as_str().unwrap().to_string();
            assert!(
                line.starts_with("GitHub: ") && line.contains(r#""acme/shop""#),
                "{line}"
            );
            let number = call["number"].as_u64();
            let title = number.map(|n| the(&mut start.clone(), n)["title"].clone());
            let Some(title) = title else { break };
            let titled = format!("#{} {title}", number.unwrap());
            if line.contains(&titled) {
                break;
            }
            line.clear();
        }
        assert!(!line.is_empty(), "{}: no title in 20 tries", row.any);
        assert_eq!(kept(&read(&day.state())), kept(&start), "{describer} wrote");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_write_runs_where_its_row_lets_it_1() {
    row_by_row(0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_write_runs_where_its_row_lets_it_2() {
    row_by_row(1).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_write_runs_where_its_row_lets_it_3() {
    row_by_row(2).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_write_runs_where_its_row_lets_it_4() {
    row_by_row(3).await;
}

/// What a call says can ask too, also where only the account itself reads it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_call_says_can_make_it_ask() {
    let (day, start) = a_day_of_rows().await;
    let name = "Look, @mira";
    for (id, more) in [
        ("github::commit::create", json!({ "message": name })),
        (
            "github::commit::create",
            json!({ "delete": [".github/workflows/ci.yml"] }),
        ),
        ("github::commit::create", json!({ "delete": [".GitHub"] })),
        (
            "github::commit::create",
            json!({ "files": [{ "path": ".github/x", "content": "" }] }),
        ),
        ("github::pr::edit", json!({ "title": name })),
        ("github::pr::edit", json!({ "body": name })),
        ("github::issue::create", json!({ "title": name })),
        ("github::issue::create", json!({ "body": "see &#64;mira" })),
        ("github::issue::create", json!({ "assignees": ["@me"] })),
        ("github::issue::edit", json!({ "title": name })),
        ("github::issue::edit", json!({ "body": name })),
        ("github::issue::edit", json!({ "add_assignees": ["mira"] })),
        (
            "github::issue::edit",
            json!({ "remove_assignees": ["ana"] }),
        ),
        ("github::issue::close", json!({ "comment": name })),
        ("github::issue::reopen", json!({ "comment": name })),
        ("github::issue::comment", json!({ "body": name })),
        ("github::pr::comment", json!({ "body": name })),
        ("github::pr::reply", json!({ "body": name })),
        ("github::pr::review", json!({ "body": name })),
        (
            "github::pr::review",
            json!({ "comments": [{ "path": "inventory/src/sync.ts", "line": 40, "body": name }] }),
        ),
        ("github::pr::ready", json!({ "reviewers": ["leo"] })),
    ] {
        let row = TABLE.iter().find(|row| row.id == id).unwrap();
        let call = also(&call_of(row, &mut start.clone()), more);
        day.asks(&start, is_mine, row, &call).await;
    }
    // The address of who wrote it with somebody is no name.
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::commit::create")
        .unwrap();
    let with = json!({ "message": "Fix it\n\nCo-Authored-By: Mira <mira@example.com>" });
    let call = also(&call_of(row, &mut start.clone()), with);
    day.runs_it(&start, is_mine, row.id, &call).await;
    // A note in another repository is one of the limits.
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::issue::comment")
        .unwrap();
    let call = also(
        &call_of(row, &mut start.clone()),
        json!({ "body": "See acme/engine#4" }),
    );
    day.runs_it(&start, is_mine, row.id, &call).await;
    // A file with an @ in its path names nobody.
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::commit::create")
        .unwrap();
    let call = call_of(row, &mut start.clone());
    let file = also(
        &call,
        json!({ "delete": ["packages/@acme/x.ts", "docs/.github/x"] }),
    );
    day.runs_it(&start, is_mine, row.id, &file).await;
}

/// A label that starts something may publish, or run with the secrets.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_label_is_set_where_no_workflow_looks_at_it() {
    let (day, start) = a_day_of_rows().await;
    let labels = json!({ "title": "New", "body": "", "labels": ["bug"] });
    for (id, call) in [
        ("github::pr::label", None),
        ("github::issue::label", None),
        ("github::issue::create", Some(on_shop(labels, json!({})))),
    ] {
        let row = TABLE.iter().find(|row| row.id == id).unwrap();
        let call = call.unwrap_or_else(|| call_of(row, &mut start.clone()));
        let with = |workflows: Value| {
            move |s: &mut Value| {
                is_mine(s);
                s["workflows"] = workflows;
            }
        };
        day.runs_it(&start, is_mine, id, &call).await;
        day.runs_it(&start, with(Value::Null), id, &call).await;
        for workflow in [
            "on: { pull_request: { types: [labeled] } }",
            "on: issues",
            "on: push\njobs: { a: { if: \"contains(github.event.pull_request.labels.*.name, 'x')\" } }",
            "on: [push",
        ] {
            let workflows = json!({ "ci.yml": "on: push", "other.yaml": workflow });
            day.asks(&start, with(workflows), row, &call).await;
        }
        let unread = json!({ "ci.yml": null });
        day.asks(&start, with(unread), row, &call).await;
        day.runs_it(
            &start,
            with(json!({ "ci.yml": "on: issues" })),
            row.any,
            &call,
        )
        .await;
    }
    // The edits take none, whoever was asked.
    for (id, number, to) in [
        ("github::pr::edit", 482, "github::pr::label"),
        ("github::issue::edit", 478, "github::issue::label"),
    ] {
        for field in ["add_labels", "remove_labels"] {
            let call = on_shop(
                json!({ "number": number, "title": "T", field: ["bug"] }),
                json!({}),
            );
            for id in [id.to_string(), format!("{id}-any")] {
                let (ended, wrote) = day.tried(&start, is_mine, &id, &call).await;
                let said = ended.expect_err(&id);
                assert!(said.contains("labels_apart") && said.contains(to), "{said}");
                assert!(!wrote, "{id}");
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_account_s_own_pull_request_can_be_edited_anywhere() {
    let (day, start) = a_day_of_rows().await;
    let edit = on_shop(
        json!({ "number": 482, "title": "Other", "base": "mira/477" }),
        json!({}),
    );
    let opened = |s: &mut Value| the(s, 482)["author"] = json!("ana");
    day.runs_it(&start, opened, "github::pr::edit", &edit).await;
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::pr::edit")
        .unwrap();
    for part in ["r0.item.author", "viewer", "r0.owner"] {
        let without = |s: &mut Value| {
            opened(s);
            s["withheld_parts"] = json!([part]);
        };
        day.asks(&start, without, row, &edit).await;
    }
    // Nothing else about it is the account's.
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::pr::comment")
        .unwrap();
    let comment = call_of(row, &mut start.clone());
    day.asks(&start, opened, row, &comment).await;
}

/// The pages take a second click by `may_start` alone. So it is false only where
/// a write is known to do nothing beyond itself, and that for each of them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn may_start_is_false_only_when_a_write_is_known_to_start_nothing() {
    let (day, start) = a_day_of_rows().await;
    let says = async |day: &Day, row: &Row, call: &Value| {
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = day.call(&format!("{}::describe", row.any), held).await;
        said["may_start"].clone()
    };
    let listens = "on: { issues: , issue_comment: , create: , pull_request_review: , \
                   pull_request: { types: [edited, labeled, auto_merge_disabled, ready_for_review] }, \
                   workflow_run: { workflows: [CI] }, push: { branches: ['warehouse-*'] } }";
    let bots = json!({ "ask": [], "refuse": [], "queue": [
        { "repository": "acme/shop", "label": "bug", "comment": "Land {head}" }
    ] });
    let landing = Day::with(json!({ "repository_rules": bots }), &RULES).await;
    landing.item(482).await;
    landing.change(|s| *s = start.clone());
    for row in &TABLE {
        let call = call_of(row, &mut start.clone());
        day.change(|s| *s = start.clone());
        // What runs again may do whatever it did.
        let always = row.id == "github::run::rerun";
        assert_eq!(says(&day, row, &call).await, always, "{}", row.id);
        // GitHub is silent.
        day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
        assert_eq!(says(&day, row, &call).await, true, "{}", row.id);
        day.change(|s| {
            *s = start.clone();
            s["workflows"] = json!({ "bot.yml": listens });
        });
        assert_eq!(says(&day, row, &call).await, true, "{}", row.id);
        // A bot lands there: another base, its label, and any text are its sign.
        let (call, is_sign) = match row.id {
            "github::pr::edit" => (also(&call, json!({ "base": "mira/477" })), true),
            "github::pr::label" | "github::pr::comment" => (call, true),
            "github::pr::reply" | "github::pr::review" | "github::pr::ready" => (call, true),
            _ => (call, always),
        };
        assert_eq!(says(&landing, row, &call).await, is_sign, "{}", row.id);
    }
    // A text that has the merge close an issue elsewhere does more, too.
    day.change(|s| *s = start.clone());
    for id in ["github::pr::edit", "github::issue::edit"] {
        for (body, does_more) in [("Fixes acme/engine#12", true), ("Fixes #478", false)] {
            let call = on_shop(json!({ "number": 482, "body": body }), json!({}));
            let said = says(&day, the_row(id), &call).await;
            assert_eq!(said, does_more, "{id} {body}");
        }
    }
}

/// The person is told, though nothing says whether it is one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_from_a_commit_may_start_what_a_stranger_wrote() {
    let (day, start) = a_day_of_rows().await;
    day.change(|s| *s = start.clone());
    let words = "maybe a stranger's commit, whose scripts CI may run with the repository's secrets";
    for (from, is_commit) in [
        (json!(HEAD), true),
        (json!("warehouse-backoff"), false),
        (Value::Null, false),
    ] {
        let mut call = on_shop(json!({ "branch": "fix/new" }), json!({}));
        if !from.is_null() {
            call["from"] = from.clone();
        }
        let held = json!({ "arguments": call, "within_ms": 4_000 });
        let said = day.call("github::branch::create-any::describe", held).await;
        assert_eq!(
            said["summary"].as_str().unwrap().contains(words),
            is_commit,
            "{said}"
        );
        assert_eq!(said["may_start"], is_commit, "{from}: {said}");
    }
}

/// A commit of a stranger's fork is found in the original too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_starts_at_what_is_the_account_s_own() {
    let (day, start) = a_day_of_rows().await;
    let row = TABLE
        .iter()
        .find(|row| row.id == "github::branch::create")
        .unwrap();
    let from = |from: &str| on_shop(json!({ "branch": "fix/new", "from": from }), json!({}));
    let known = |s: &mut Value| {
        is_mine(s);
        s["history"] = json!([HEAD]);
    };
    day.runs_it(&start, is_mine, row.id, &from("warehouse-backoff"))
        .await;
    day.runs_it(&start, is_mine, row.id, &from(&"1".repeat(40)))
        .await;
    day.runs_it(&start, known, row.id, &from(HEAD)).await;
    day.asks(&start, is_mine, row, &from(HEAD)).await;
    let without = |s: &mut Value| {
        known(s);
        s["withheld_parts"] = json!(["r0.defaultBranchRef"]);
    };
    day.asks(&start, without, row, &from(HEAD)).await;
    day.runs_it(&start, |_| {}, row.any, &from(HEAD)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_issue_that_moved_is_not_written_to_where_nobody_looked() {
    let (day, start) = a_day_of_rows().await;
    let moved = |s: &mut Value| {
        is_mine(s);
        s["transferred"] = json!({ "205": "billing" });
    };
    let comment = on_shop(json!({ "number": 205, "body": "Mine" }), json!({}));
    for id in ["github::issue::comment", "github::issue::comment-any"] {
        let (ended, wrote) = day.tried(&start, moved, id, &comment).await;
        let said = ended.expect_err(id);
        assert!(
            said.contains("moved") && said.contains("acme/billing"),
            "{said}"
        );
        assert!(!wrote, "{id}");
    }
}

/// A list comes before everything else that lets a write run: `ask` for each open
/// one, `refuse` for both of those that open something or edit what is there.
async fn rows_by_the_lists(part: usize) {
    let lists = |ask: Value, refuse: Value| json!({ "ask": ask, "refuse": refuse });
    let none = || json!([]);
    // The lists, what the open one says, and what the other one says where a yes
    // changes nothing about it: that of a row on `refuse`.
    let cases = [
        (
            lists(json!(["acme/shop"]), none()),
            "repository_rules.ask",
            None,
        ),
        (
            lists(json!(["ACME/*"]), none()),
            "repository_rules.ask",
            None,
        ),
        // Under a name from before a move, and one that GitHub does not know.
        (
            lists(json!(["acme/old-shop"]), none()),
            "acme/shop at GitHub now",
            None,
        ),
        (lists(json!(["acme/gone"]), none()), "acme/gone", None),
        (
            lists(json!(["shop"]), none()),
            "is neither owner/name nor owner/*",
            None,
        ),
        (json!({ "refuse": [] }), "is missing or can't be read", None),
        (json!({ "ask": [] }), "is missing or can't be read", None),
        (
            lists(none(), json!(["acme/shop"])),
            "repository_rules.refuse",
            Some("takes_none"),
        ),
        (
            lists(none(), json!(["acme/*"])),
            "repository_rules.refuse",
            Some("takes_none"),
        ),
        (
            lists(none(), json!(["acme/gone"])),
            "acme/gone",
            Some("rules_unreadable"),
        ),
        (
            lists(none(), json!(["shop"])),
            "is neither owner/name nor owner/*",
            Some("rules_unreadable"),
        ),
    ];
    let (rules, says, refusal) = cases.into_iter().nth(part).expect("a case");
    let (day, start) = a_day_with(rules.clone()).await;
    let start = {
        let mut start = start;
        // Opened by the account itself, which lets `github::pr::edit` run anywhere.
        the(&mut start, 482)["author"] = json!("ana");
        start
    };
    for row in &TABLE {
        let mut start = start.clone();
        if row.id == "github::pr::disable-auto-merge" {
            the(&mut start, 482)["auto"] = json!("SQUASH");
        }
        let call = call_of(row, &mut start.clone());
        let old = also(&call, json!({ "repo": "ACME/old-shop" }));
        let refusal = refusal.filter(|_| REFUSED.contains(&row.id));
        for call in [&call, &old] {
            let (ended, wrote) = day.tried(&start, is_mine, row.id, call).await;
            let said = ended.expect_err(row.id);
            let wants = refusal.unwrap_or("ask_first");
            assert!(said.contains(wants) && !wrote, "{} {rules}: {said}", row.id);
            let is_told = refusal == Some("takes_none") || said.contains(says);
            assert!(is_told, "{} {rules}: {said}", row.id);
        }
        // Somebody said yes to it.
        let Some(refusal) = refusal else {
            day.runs_it(&start, is_mine, row.any, &call).await;
            continue;
        };
        let (ended, wrote) = day.tried(&start, is_mine, row.any, &call).await;
        let said = ended.expect_err(row.any);
        assert!(said.contains(refusal) && !wrote, "{}: {said}", row.any);
        assert!(!said.contains("opens nothing"), "{said}");
    }
}

macro_rules! by_the_lists {
    ($($name:ident $part:literal),*) => {$(
        #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $name() {
            rows_by_the_lists($part).await;
        }
    )*};
}
by_the_lists!(
    a_list_comes_before_every_write_0 0, a_list_comes_before_every_write_1 1,
    a_list_comes_before_every_write_2 2, a_list_comes_before_every_write_3 3,
    a_list_comes_before_every_write_4 4, a_list_comes_before_every_write_5 5,
    a_list_comes_before_every_write_6 6, a_list_comes_before_every_write_7 7,
    a_list_comes_before_every_write_8 8, a_list_comes_before_every_write_9 9,
    a_list_comes_before_every_write_10 10
);

/// They are read for every call, and with the look itself: no request more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_lists_cost_no_request_and_have_to_be_there() {
    let (day, start) = a_day_of_rows().await;
    let asked = async |day: &Day, id: &str, call: &Value| {
        day.change(|s| {
            *s = start.clone();
            is_mine(s);
        });
        let before = day.runs().len();
        day.call(id, call.clone()).await;
        let runs = day.runs();
        let new = runs[before..].iter();
        new.filter(|run| run[1] == "graphql").count()
    };
    let branch = on_shop(json!({ "branch": "fix/new" }), json!({}));
    let made = asked(&day, "github::branch::create", &branch).await;
    let issue = on_shop(json!({ "title": "New", "body": "" }), json!({}));
    assert_eq!(asked(&day, "github::issue::create", &issue).await, 1);
    let (empty, _) = a_day_with(json!({ "ask": [], "refuse": [] })).await;
    assert_eq!(asked(&empty, "github::branch::create", &branch).await, made);
    // Nobody can read them: the open ones ask, and a yes is enough where none of
    // them has a say.
    *day.engine.configuration.lock().unwrap() = None;
    for row in &TABLE {
        let mut start = start.clone();
        if row.id == "github::pr::disable-auto-merge" {
            the(&mut start, 482)["auto"] = json!("SQUASH");
        }
        let call = call_of(row, &mut start.clone());
        day.asks(&start, is_mine, row, &call).await;
        if !REFUSED.contains(&row.id) {
            day.runs_it(&start, is_mine, row.any, &call).await;
            continue;
        }
        let (ended, wrote) = day.tried(&start, is_mine, row.any, &call).await;
        let said = ended.expect_err(row.any);
        assert!(said.contains("rules_unreadable") && !wrote, "{said}");
    }
}

/// An entry of `refuse` holds on every host, by its name there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_edit_on_another_host_goes_by_refuse_too() {
    let (day, start) = a_day_of_rows().await;
    let new = |name: &str| json!({ "repo": format!("ghe.example.com/acme/{name}"), "title": "New", "body": "" });
    let row = the_row("github::issue::create");
    day.asks(&start, is_mine, row, &new("shop")).await;
    for id in [row.id, row.any] {
        let (ended, wrote) = day.tried(&start, is_mine, id, &new("docs")).await;
        let said = ended.expect_err(id);
        assert!(said.contains("takes_none") && !wrote, "{id}: {said}");
    }
}

/// A watcher gets a notice of it, as of a comment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_sees_an_issue_is_told_of_a_new_one() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::issue::create");
    let call = call_of(row, &mut start.clone());
    let shared = |s: &mut Value| {
        is_mine(s);
        s["access"] = json!(["ana", "leo"]);
    };
    let invited = |s: &mut Value| {
        is_mine(s);
        s["invited"] = json!([{ "id": 1 }]);
    };
    day.runs_it(&start, is_mine, row.id, &call).await;
    day.asks(&start, shared, row, &call).await;
    day.asks(&start, invited, row, &call).await;
    day.runs_it(&start, shared, row.any, &call).await;
}

/// What turns a check green, approves, or changes what it goes into can be the
/// last thing that an auto-merge waits for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_may_set_off_an_auto_merge_asks() {
    let (day, start) = a_day_of_rows().await;
    let auto = |s: &mut Value| {
        is_mine(s);
        the(s, 482)["auto"] = json!("SQUASH");
    };
    for (id, more, does_ask) in [
        ("github::run::rerun", json!({}), true),
        (
            "github::pr::review",
            json!({ "event": "approve", "commit_sha": HEAD }),
            true,
        ),
        ("github::pr::edit", json!({ "base": "mira/477" }), true),
        ("github::issue::edit", json!({ "number": 482 }), true),
        ("github::pr::label", json!({}), true),
        ("github::commit::create", json!({}), true),
        ("github::pr::review", json!({}), false),
        ("github::pr::comment", json!({}), false),
        ("github::run::cancel", json!({}), false),
    ] {
        let row = TABLE.iter().find(|row| row.id == id).unwrap();
        let call = also(&call_of(row, &mut start.clone()), more);
        day.runs_it(&start, is_mine, id, &call).await;
        if does_ask {
            day.asks(&start, auto, row, &call).await;
            let describer = format!("{}::describe", row.any);
            let said = day.call(&describer, json!({ "arguments": call })).await;
            let line = said["summary"].as_str().unwrap();
            assert!(line.contains("merge with auto-merge on"), "{line}");
        } else {
            day.runs_it(&start, auto, id, &call).await;
        }
    }
}

/// A fork shares its commits, and what runs on them, with the original.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_reaches_the_original_of_a_fork_asks() {
    let (day, start) = a_day_of_rows().await;
    let fork = |upstream: Value, run: Value| {
        move |s: &mut Value| {
            is_mine(s);
            s["repos"]["shop"]["fork"] = json!(true);
            s["upstream"] = upstream;
            s["run"] = run;
        }
    };
    let of = |id: &str| TABLE.iter().find(|row| row.id == id).unwrap();
    let there = json!({ "pull_requests": [{ "base": { "repo": { "id": 1 } } }] });
    // A commit to its own branch, also while the original looks at it.
    let commit = of("github::commit::create");
    let call = call_of(commit, &mut start.clone());
    let open = json!([null]);
    day.runs_it(&start, fork(open.clone(), json!({})), commit.id, &call)
        .await;
    let merging = json!([{ "enabledAt": "2026-12-18T17:00:00Z" }]);
    day.asks(&start, fork(merging, json!({})), commit, &call)
        .await;
    let rerun = of("github::run::rerun");
    let call = call_of(rerun, &mut start.clone());
    day.runs_it(&start, fork(json!([]), json!({})), rerun.id, &call)
        .await;
    day.asks(&start, fork(open, json!({})), rerun, &call).await;
    for run in [there, json!({ "repository": { "id": 1 } })] {
        for row in [rerun, of("github::run::cancel")] {
            day.asks(&start, fork(json!([]), run.clone()), row, &call)
                .await;
        }
    }
    // Who sees the original may see the fork.
    for id in ["github::issue::create", "github::pr::comment"] {
        let call = call_of(of(id), &mut start.clone());
        day.asks(&start, fork(json!([]), json!({})), of(id), &call)
            .await;
    }
}

/// What is pushed to a branch reaches each pull request that comes from it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_asks_where_its_pull_request_goes_by_the_lists() {
    let row = the_row("github::commit::create");
    let other = the_row("github::branch::create");
    let fork = |s: &mut Value| {
        is_mine(s);
        s["repos"]["shop"]["fork"] = json!(true);
        s["upstream"] = json!([null]);
    };
    for (ask, refuse, list) in [
        (json!(["mira/shop"]), json!([]), Some("ask")),
        (json!(["mira/*"]), json!([]), Some("ask")),
        (json!([]), json!(["Mira/Shop"]), Some("refuse")),
        (json!([]), json!(["mira/*"]), Some("refuse")),
        (json!(["acme/billing"]), json!(["acme/docs"]), None),
    ] {
        let (day, start) = a_day_with(json!({ "ask": ask, "refuse": refuse })).await;
        let call = call_of(row, &mut start.clone());
        let Some(list) = list else {
            day.runs_it(&start, fork, row.id, &call).await;
            continue;
        };
        let (ended, wrote) = day.tried(&start, fork, row.id, &call).await;
        let said = ended.expect_err(row.id);
        let words = format!("goes into mira/shop, which is on repository_rules.{list}");
        assert!(
            said.contains("ask_first") && said.contains(&words) && !wrote,
            "{said}"
        );
        // Without that pull request it runs, a person may, and a new branch has none.
        day.runs_it(&start, is_mine, row.id, &call).await;
        day.runs_it(&start, fork, row.any, &call).await;
        let new = call_of(other, &mut start.clone());
        day.runs_it(&start, fork, other.id, &new).await;
    }
}

/// Nobody is asked for a yes that changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_says_when_a_list_refuses_it() {
    let words = "It is refused, whatever you answer.";
    let pull = pull("acme/shop");
    let merge = on_shop(
        json!({ "number": 482, "method": "squash", "head_sha": HEAD, "base": "main" }),
        json!({}),
    );
    for (refuse, is_refused) in [
        ("acme/shop", true),
        ("ACME/*", true),
        ("shop", true),
        ("acme/docs", false),
    ] {
        let (day, start) = a_day_with(json!({ "ask": [], "refuse": [refuse] })).await;
        let mut calls = vec![
            ("github::pr::create-any", pull.clone()),
            ("github::pr::merge-any", merge.clone()),
        ];
        for id in REFUSED {
            calls.push((the_row(id).any, call_of(the_row(id), &mut start.clone())));
        }
        for (any, call) in calls {
            let describer = format!("{any}::describe");
            let said = day.call(&describer, json!({ "arguments": call })).await;
            let line = said["summary"].as_str().unwrap();
            assert_eq!(line.contains(words), is_refused, "{refuse} {any}: {line}");
        }
        // The others go on there after a yes.
        let comment = the_row("github::issue::comment");
        let held = json!({ "arguments": call_of(comment, &mut start.clone()) });
        let said = day.call(&format!("{}::describe", comment.any), held).await;
        assert!(!said["summary"].as_str().unwrap().contains(words), "{said}");
    }
}

/// It opens a pull request, and has no second function to ask about.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_revert_opens_nothing_where_the_lists_refuse_it() {
    let revert = json!({ "repo": "acme/shop", "number": 475 });
    let id = "github::pr::revert";
    for (ask, refuse, wants) in [
        (json!([]), json!(["acme/shop"]), Some("takes_none")),
        (json!([]), json!(["acme/gone"]), Some("rules_unreadable")),
        (json!(["acme/shop"]), json!([]), None),
    ] {
        let (day, start) = a_day_with(json!({ "ask": ask, "refuse": refuse })).await;
        let Some(wants) = wants else {
            day.runs_it(&start, |_| {}, id, &revert).await;
            continue;
        };
        let (ended, wrote) = day.tried(&start, |_| {}, id, &revert).await;
        let said = ended.expect_err(id);
        assert!(said.contains(wants) && !wrote, "{said}");
    }
    let day = Day::new(json!({ "repository_rules": { "refuse": ["acme/shop"] } })).await;
    day.call(id, revert).await;
}

/// gh takes both numbers there, and the line would say that it is an issue.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_request_is_no_issue() {
    let (day, start) = a_day_of_rows().await;
    for row in TABLE
        .iter()
        .filter(|row| row.id.starts_with("github::issue::"))
    {
        if row.id == "github::issue::edit" {
            // The only way to the people and the milestone of one.
            let call = also(&call_of(row, &mut start.clone()), json!({ "number": 482 }));
            day.runs_it(&start, is_mine, row.id, &call).await;
            continue;
        }
        let call = call_of(row, &mut start.clone());
        if !call["number"].is_u64() {
            continue;
        }
        let call = also(&call, json!({ "number": 482 }));
        for id in [row.id, row.any] {
            let (ended, wrote) = day.tried(&start, is_mine, id, &call).await;
            let said = ended.expect_err(id);
            assert!(said.contains("is_a_pull_request") && !wrote, "{id}: {said}");
        }
    }
}

fn the_row(id: &str) -> &'static Row {
    TABLE.iter().find(|row| row.id == id).unwrap()
}

/// `/deploy production` in a comment starts a job where a workflow listens.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_workflow_listens_to_asks() {
    let (day, start) = a_day_of_rows().await;
    let remark = json!([{ "path": "inventory/src/sync.ts", "line": 40, "body": "Why?" }]);
    let edited = "on: { pull_request: { types: [edited] } }";
    let ended = "on: { workflow_run: { workflows: [CI] } }";
    let stopped = "on: { pull_request: { types: [auto_merge_disabled] } }";
    let edited_there = "on: { pull_request_target: { types: [edited] } }";
    let assigned = "on: { pull_request: { types: [assigned] } }";
    let unassigned = "on: { pull_request: { types: [unassigned] } }";
    let milestoned = "on: { pull_request: { types: [milestoned] } }";
    let demilestoned = "on: { pull_request: { types: [demilestoned] } }";
    let labeled = "on: { pull_request: { types: [labeled] } }";
    let release = "on: { push: { branches: ['release/**', 'warehouse-*'] } }";
    for (id, more, workflow, does_ask) in [
        ("issue::comment", json!({}), "on: issue_comment", true),
        ("issue::comment", json!({}), "on: issues", false),
        ("pr::comment", json!({}), "on: [issue_comment]", true),
        (
            "pr::reply",
            json!({}),
            "on: pull_request_review_comment",
            true,
        ),
        ("pr::review", json!({}), "on: pull_request_review", true),
        (
            "pr::review",
            json!({}),
            "on: pull_request_review_comment",
            false,
        ),
        (
            "pr::review",
            json!({ "comments": remark }),
            "on: pull_request_review_comment",
            true,
        ),
        ("issue::create", json!({}), "on: issues", true),
        ("issue::edit", json!({}), "on: issues", true),
        ("issue::edit", json!({}), edited, false),
        ("issue::edit", json!({ "number": 482 }), edited, true),
        ("issue::close", json!({}), "on: issues", true),
        ("issue::close", json!({}), "on: issue_comment", false),
        (
            "issue::close",
            json!({ "comment": "Done" }),
            "on: issue_comment",
            true,
        ),
        ("issue::reopen", json!({}), "on: issues", true),
        ("pr::edit", json!({}), edited, true),
        ("pr::edit", json!({}), "on: pull_request", false),
        ("run::cancel", json!({}), ended, true),
        ("run::cancel", json!({}), labeled, false),
        ("run::rerun", json!({}), ended, true),
        // It would run again what a label started.
        ("run::rerun", json!({}), labeled, true),
        (
            "branch::create",
            json!({ "branch": "release/1" }),
            release,
            true,
        ),
        ("branch::create", json!({}), release, false),
        ("branch::create", json!({}), "on: create", true),
        ("commit::create", json!({}), release, true),
        ("commit::create", json!({}), "on: create", false),
        ("pr::disable-auto-merge", json!({}), stopped, true),
        ("pr::disable-auto-merge", json!({}), edited, false),
        ("pr::edit", json!({}), edited_there, true),
        ("issue::edit", json!({ "number": 482 }), edited_there, true),
        ("issue::edit", json!({ "number": 482 }), assigned, true),
        ("issue::edit", json!({ "number": 482 }), unassigned, true),
        ("issue::edit", json!({ "number": 482 }), milestoned, true),
        ("issue::edit", json!({ "number": 482 }), demilestoned, true),
        ("pr::reply", json!({}), "on: pull_request_review", true),
        (
            "issue::reopen",
            json!({ "comment": "Again" }),
            "on: issue_comment",
            true,
        ),
        ("issue::reopen", json!({}), "on: issue_comment", false),
    ] {
        let row = the_row(&format!("github::{id}"));
        let call = also(&call_of(row, &mut start.clone()), more);
        let with = |s: &mut Value| {
            is_mine(s);
            s["workflows"] = json!({ "ci.yml": "on: push", "other.yml": workflow });
            if id == "pr::disable-auto-merge" {
                the(s, 482)["auto"] = json!("SQUASH");
            }
        };
        if does_ask {
            day.asks(&start, with, row, &call).await;
        } else {
            let (ended, _) = day.tried(&start, with, row.id, &call).await;
            assert!(ended.is_ok(), "{id} {workflow}: {ended:?}");
        }
    }
    let pages = on_shop(json!({ "branch": "gh-pages" }), json!({}));
    day.asks(&start, is_mine, the_row("github::branch::create"), &pages)
        .await;
    let row = the_row("github::commit::create");
    let there = |s: &mut Value| {
        is_mine(s);
        the(s, 482)["head"] = json!("gh-pages");
    };
    let call = also(
        &call_of(row, &mut start.clone()),
        json!({ "branch": "gh-pages" }),
    );
    day.asks(&start, there, row, &call).await;
}

/// The line claims the worst until GitHub says that nothing listens.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_says_what_may_start_and_what_ran() {
    let (day, start) = a_day_of_rows().await;
    let of = |id: &str| json!({ "arguments": call_of(the_row(id), &mut start.clone()) });
    let comment = "github::issue::comment-any::describe";
    let starts = "which may start a workflow with the repository's secrets";
    let mut said = json!({});
    for _ in 0..20 {
        said = day.call(comment, of("github::issue::comment")).await;
        if said["may_start"] == false {
            break;
        }
    }
    let line = said["summary"].as_str().unwrap();
    assert!(
        said["may_start"] == false && !line.contains("may start"),
        "{line}"
    );
    day.change(|s| s["workflows"] = json!({ "ci.yml": "on: issue_comment" }));
    let said = day.call(comment, of("github::issue::comment")).await;
    let line = said["summary"].as_str().unwrap();
    assert!(said["may_start"] == true && line.contains(starts), "{line}");

    let rerun = "github::run::rerun-any::describe";
    let wants = "GitHub: rerun workflow run 482001 \"CI\" started by \"pull_request\" in \"acme/shop\", which may publish or deploy with the repository's secrets, or merge with auto-merge on";
    let mut line = String::new();
    for _ in 0..20 {
        let said = day.call(rerun, of("github::run::rerun")).await;
        line = said["summary"].as_str().unwrap().to_string();
        if line.contains("CI") {
            break;
        }
    }
    assert_eq!(line, wants);

    // GitHub takes its time: the gate waits half a second in all.
    std::fs::write(day.folder.path().join("slow"), "4").unwrap();
    for (describer, id, bare) in [
        (comment, "github::issue::comment", "#478 in \"acme/shop\""),
        (rerun, "github::run::rerun", "run 482001 in \"acme/shop\""),
    ] {
        let asked = std::time::Instant::now();
        let said = day.call(describer, of(id)).await;
        assert!(asked.elapsed().as_millis() < 2_000, "{:?}", asked.elapsed());
        let line = said["summary"].as_str().unwrap();
        assert!(
            line.contains(bare) && line.contains(", which may "),
            "{line}"
        );
        let is_unknown = line.contains("(couldn't look it up in time)");
        assert_eq!(is_unknown, id == "github::issue::comment", "{line}");
        assert_eq!(said["may_start"], true);
    }
    // Who can wait hears it, and nobody waits for ever.
    std::fs::write(day.folder.path().join("slow"), "0.8").unwrap();
    let mut patient = of("github::issue::comment");
    patient["within_ms"] = json!(3_900);
    day.change(|s| s["workflows"] = json!({ "ci.yml": "on: push" }));
    let said = day.call(comment, patient.clone()).await;
    let line = said["summary"].as_str().unwrap();
    assert!(
        said["may_start"] == false && line.contains("Checkout shows"),
        "{line}"
    );
    std::fs::write(day.folder.path().join("slow"), "20").unwrap();
    patient["within_ms"] = json!(60_000);
    let asked = std::time::Instant::now();
    assert_eq!(day.call(comment, patient).await["may_start"], true);
    assert!(asked.elapsed().as_millis() < 8_000, "{:?}", asked.elapsed());
}

/// A release that a merged pull request started is not published again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_goes_again_only_for_an_open_pull_request() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::run::rerun");
    let call = call_of(row, &mut start.clone());
    day.runs_it(&start, is_mine, row.id, &call).await;
    for state in ["MERGED", "CLOSED"] {
        let ended = |s: &mut Value| {
            is_mine(s);
            the(s, 482)["state"] = json!(state);
        };
        day.asks(&start, ended, row, &call).await;
    }
    for run in [
        json!({ "head_repository": { "id": 1 } }),
        json!({ "head_repository": null }),
        json!({ "conclusion": "action_required" }),
        json!({ "status": null }),
    ] {
        let with = |s: &mut Value| {
            is_mine(s);
            s["run"] = run;
        };
        day.asks(&start, with, row, &call).await;
    }
}

/// Without its commit it approves whatever is newest once a person said yes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_approval_names_its_commit() {
    let (day, start) = a_day_of_rows().await;
    let blind = on_shop(json!({ "number": 482, "event": "approve" }), json!({}));
    for id in ["github::pr::review", "github::pr::review-any"] {
        let (ended, wrote) = day.tried(&start, is_mine, id, &blind).await;
        let said = ended.expect_err(id);
        assert!(said.contains("no_commit") && !wrote, "{id}: {said}");
        let named = also(&blind, json!({ "commit_sha": HEAD }));
        day.runs_it(&start, is_mine, id, &named).await;
    }
}

/// It may clear the conflict that the auto-merge of another one waits for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_to_the_branch_that_one_goes_into_asks() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::commit::create");
    let call = call_of(row, &mut start.clone());
    let onto = |auto: Value| {
        move |s: &mut Value| {
            is_mine(s);
            the(s, 477)["base"] = json!("warehouse-backoff");
            the(s, 477)["auto"] = auto;
        }
    };
    day.runs_it(&start, onto(Value::Null), row.id, &call).await;
    day.asks(&start, onto(json!("SQUASH")), row, &call).await;
}

/// What was kept of an issue is read again, whichever of the two wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_write_of_the_rules_the_next_read_is_a_new_one() {
    let (day, _) = a_day_of_rows().await;
    day.change(is_mine);
    let comments = async || day.item(478).await["card"]["comments"].as_u64().unwrap();
    let mut before = comments().await;
    for id in ["github::issue::comment", "github::issue::comment-any"] {
        let call = on_shop(json!({ "number": 478, "body": "Mine" }), json!({}));
        day.call(id, call).await;
        let after = comments().await;
        assert_eq!(after, before + 1, "{id}");
        before = after;
    }
}

/// The open one looked a moment ago: the person reads what it saw, however slow
/// GitHub is now.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_remembers_what_the_open_one_saw() {
    let (day, start) = a_day_of_rows().await;
    let comment =
        |number: u64, repo: &str| json!({ "repo": repo, "number": number, "body": "Mine, @mira" });
    let line = async |id: &str, call: &Value| {
        let describer = format!("{id}-any::describe");
        let said = day.call(&describer, json!({ "arguments": call })).await;
        let line = said["summary"].as_str().unwrap().to_string();
        assert_eq!(
            line.contains(", which may "),
            said["may_start"] == true,
            "{line}"
        );
        line
    };
    let down = |s: &mut Value| s["fails"] = json!("error connecting to api.github.com");
    let id = "github::issue::comment";
    let row = the_row(id);
    // As in somebody else's project: who has access is kept back there.
    let elsewhere = |s: &mut Value| s["withheld_parts"] = json!(["r0.collaborators"]);
    for (with, call) in [
        (true, comment(478, "acme/shop")),
        // Asked for what it says, where it may write.
        (false, comment(478, "ACME/Shop")),
    ] {
        if with {
            day.asks(&start, elsewhere, row, &call).await;
        } else {
            day.asks(&start, is_mine, row, &call).await;
        }
        day.change(down);
        let seen = line(id, &comment(478, "acme/shop")).await;
        let wants = "GitHub: comment on issue #478 \"Checkout shows an error page when the warehouse is slow\" in \"acme/shop\", naming @mira: \"Mine, @mira\"";
        assert_eq!(seen, wants);
    }
    // Another number, and another function, were not looked at.
    let other = line(id, &comment(476, "acme/shop")).await;
    assert!(
        other.contains("#476 in") && other.contains("(couldn't look it up in time)"),
        "{other}"
    );
    let close = on_shop(json!({ "number": 478 }), json!({}));
    let other = line("github::issue::close", &close).await;
    assert!(
        other.contains("#478 in") && other.contains("may start"),
        "{other}"
    );
    // Where one listens it says so, and that it is sure.
    let listens = |s: &mut Value| s["workflows"] = json!({ "ci.yml": "on: issue_comment" });
    day.asks(&start, listens, row, &comment(478, "acme/shop"))
        .await;
    day.change(down);
    let seen = line(id, &comment(478, "acme/shop")).await;
    assert!(
        seen.contains("may start") && !seen.contains("couldn't"),
        "{seen}"
    );
    // A run by its name.
    let rerun = the_row("github::run::rerun");
    let call = call_of(rerun, &mut start.clone());
    day.asks(&start, |_| {}, rerun, &call).await;
    day.change(down);
    let seen = line(rerun.id, &call).await;
    assert!(
        seen.contains("482001 \"CI\" started by \"pull_request\" in"),
        "{seen}"
    );

    // It is only for the line: the call itself asks GitHub, and fails.
    let (code, _) = day.refused(row.any, comment(478, "acme/shop")).await;
    assert_eq!(code, "offline");
    // A write, of whatever, makes it old.
    day.asks(&start, |_| {}, row, &comment(478, "acme/shop"))
        .await;
    let written = on_shop(
        json!({ "number": 482, "path": "inventory/src/sync.ts", "viewed": true }),
        json!({}),
    );
    day.call("github::pr::viewed", written).await;
    day.change(down);
    let seen = line(id, &comment(478, "acme/shop")).await;
    assert!(
        seen.contains("#478 in") && seen.contains("couldn't"),
        "{seen}"
    );
}

/// `gh auth switch`: what one account saw is not shown to another.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_remembers_for_one_account_alone() {
    let day = Day::with(json!({ "token": "" }), &RULES).await;
    let active = day.folder.path().join("active-login");
    let other = day.folder.path().join("leo.json");
    std::fs::write(&active, day.state().to_str().unwrap()).unwrap();
    let call = on_shop(json!({ "number": 478, "body": "Mine" }), json!({}));
    day.item(478).await;
    let mut leo = read(&day.state());
    leo["login"] = json!("leo");
    the(&mut leo, 478)["title"] = json!("As leo sees it");
    std::fs::write(&other, leo.to_string()).unwrap();
    day.refused_as("ask_first", "github::issue::comment", call.clone())
        .await;
    // It is what was seen, and not what is there now.
    day.change(|s| the(s, 478)["title"] = json!("Changed since"));
    let line = async || {
        let held = json!({ "arguments": call });
        let said = day.call("github::issue::comment-any::describe", held).await;
        said["summary"].as_str().unwrap().to_string()
    };
    assert!(line().await.contains("Checkout shows"));
    std::fs::write(&active, other.to_str().unwrap()).unwrap();
    // The worker asks gh every three seconds who is signed in.
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    let mut seen = String::new();
    for _ in 0..20 {
        seen = line().await;
        assert!(!seen.contains("Checkout shows"), "{seen}");
        if seen.contains("As leo sees it") {
            break;
        }
    }
    assert!(seen.contains("As leo sees it"), "{seen}");
}

/// GitHub runs a push from the commit that is pushed, and a review from the one
/// that is reviewed, whatever the default branch has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_workflows_of_the_commit_itself_count() {
    let (day, start) = a_day_of_rows().await;
    let start_of = "1".repeat(40);
    for (id, more, workflow) in [
        (
            "commit::create",
            json!({}),
            "on: { push: { branches: ['warehouse-*'] } }",
        ),
        (
            "commit::create",
            json!({ "message": "Deploy" }),
            "on: push\njobs: { a: { if: \"contains(github.event.head_commit.message, 'deploy')\" } }",
        ),
        (
            "pr::edit",
            json!({}),
            "on: { pull_request: { types: [edited] } }",
        ),
        (
            "pr::label",
            json!({}),
            "on: { pull_request: { types: [labeled] } }",
        ),
        ("pr::review", json!({}), "on: pull_request_review"),
        ("pr::reply", json!({}), "on: pull_request_review_comment"),
        (
            "issue::edit",
            json!({ "number": 482 }),
            "on: { pull_request: { types: [milestoned] } }",
        ),
        (
            "run::rerun",
            json!({}),
            "on: { pull_request: { types: [labeled] } }",
        ),
    ] {
        let row = the_row(&format!("github::{id}"));
        let call = also(&call_of(row, &mut start.clone()), more);
        let with = |text: Value| {
            move |s: &mut Value| {
                is_mine(s);
                s["workflows_at"] = json!({ HEAD: { "ci.yml": text } });
            }
        };
        day.runs_it(&start, with(json!("on: push")), row.id, &call)
            .await;
        day.asks(&start, with(json!(workflow)), row, &call).await;
        // One that can't be read.
        day.asks(&start, with(Value::Null), row, &call).await;
    }
    // What the branch means when it is made does not count, but what was seen.
    let call = on_shop(
        json!({ "branch": "fix/new", "from": "warehouse-backoff" }),
        json!({}),
    );
    let moves = |s: &mut Value| {
        is_mine(s);
        s["after_look"] = json!({ "warehouse-backoff": "3".repeat(40) });
    };
    day.runs_it(&start, moves, "github::branch::create", &call)
        .await;
    let made = read(&day.state())["branches"]["shop"].clone();
    assert_eq!(made["warehouse-backoff"], "3".repeat(40));
    assert_eq!(made["fix/new"], HEAD);
    let call = on_shop(json!({ "branch": "fix/new" }), json!({}));
    let moves = |s: &mut Value| {
        is_mine(s);
        s["after_look"] = json!({ "main": "3".repeat(40) });
    };
    day.runs_it(&start, moves, "github::branch::create", &call)
        .await;
    assert_eq!(
        read(&day.state())["branches"]["shop"]["fix/new"],
        json!(start_of)
    );
}

/// Between the two questions somebody says yes to an invitation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_joins_during_the_look_is_seen() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::issue::comment");
    let call = call_of(row, &mut start.clone());
    let joins = |s: &mut Value| {
        is_mine(s);
        s["invited"] = json!([{ "id": 1 }]);
        s["joins"] = json!(true);
    };
    day.asks(&start, joins, row, &call).await;
}

/// A commit is asked about by its id: a part of it, or a name, can mean another.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commit_names_the_one_before_it_whole() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::commit::create");
    for sha in ["9f2c1ab", "HEAD", "main"] {
        let call = also(
            &call_of(row, &mut start.clone()),
            json!({ "head_sha": sha }),
        );
        for id in [row.id, row.any] {
            let (ended, wrote) = day.tried(&start, is_mine, id, &call).await;
            let said = ended.expect_err(id);
            assert!(said.contains("invalid_commit") && !wrote, "{id}: {said}");
        }
    }
}

/// GitHub merges a pull request with the branch it goes into before it takes the
/// workflows from it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_workflows_of_the_branch_it_goes_into_count() {
    let (day, start) = a_day_of_rows().await;
    let label = the_row("github::pr::label");
    let edit = the_row("github::pr::edit");
    let to_label = call_of(label, &mut start.clone());
    let onto = also(
        &call_of(edit, &mut start.clone()),
        json!({ "base": "mira/477" }),
    );
    let has = |text: &'static str, base: &'static str| {
        move |s: &mut Value| {
            is_mine(s);
            let sha = the(s, 477)["sha"].as_str().unwrap().to_string();
            s["workflows_at"] = json!({ format!("{sha:0<40}"): { "ci.yml": text } });
            the(s, 482)["base"] = json!(base);
        }
    };
    let labeled = "on: { pull_request: { types: [labeled] } }";
    let edited = "on: { pull_request: { types: [edited] } }";
    day.runs_it(&start, has("on: push", "mira/477"), label.id, &to_label)
        .await;
    day.asks(&start, has(labeled, "mira/477"), label, &to_label)
        .await;
    // It was deleted.
    day.asks(&start, has("on: push", "gone"), label, &to_label)
        .await;
    // Where it is to go from now on.
    day.runs_it(&start, has("on: push", "main"), edit.id, &onto)
        .await;
    day.asks(&start, has(edited, "main"), edit, &onto).await;
    let gone = also(&onto, json!({ "base": "gone" }));
    day.asks(&start, is_mine, edit, &gone).await;
    // Somebody pushes while GitHub answers.
    let pushed = |s: &mut Value| {
        is_mine(s);
        the(s, 482)["newest"] = json!(BEFORE);
    };
    day.asks(&start, pushed, label, &to_label).await;
}

/// From an old commit it would have old workflows, and a pull request into it
/// would start them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_branch_brings_no_other_workflows() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::branch::create");
    for from in ["warehouse-backoff", HEAD] {
        let call = on_shop(json!({ "branch": "fix/new", "from": from }), json!({}));
        let with = |files: Value| {
            move |s: &mut Value| {
                is_mine(s);
                s["history"] = json!([HEAD]);
                s["workflows_at"] = json!({ HEAD: files });
            }
        };
        let same = json!({ "ci.yml": "on: [push, pull_request]" });
        day.runs_it(&start, with(same), row.id, &call).await;
        for other in [
            json!({ "ci.yml": "on: push" }),
            json!({ "ci.yml": "on: [push, pull_request]", "old.yml": "on: push" }),
            Value::Null,
        ] {
            day.asks(&start, with(other), row, &call).await;
        }
        // An action beside them, which they run.
        let acts = |s: &mut Value| {
            is_mine(s);
            s["history"] = json!([HEAD]);
            s["actions_at"] = json!({ HEAD: { "deploy": "old" } });
        };
        day.asks(&start, acts, row, &call).await;
    }
}

/// An old run can be of a workflow that is no longer there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_of_a_workflow_that_nobody_read_asks() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::run::rerun");
    let call = call_of(row, &mut start.clone());
    for path in [json!(".github/workflows/old.yml"), Value::Null] {
        let with = |s: &mut Value| {
            is_mine(s);
            s["run"] = json!({ "path": path });
        };
        day.asks(&start, with, row, &call).await;
    }
}

/// Its run has the workflows of that branch too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_for_another_branch_than_the_default_one_asks() {
    let (day, start) = a_day_of_rows().await;
    let row = the_row("github::run::rerun");
    let call = call_of(row, &mut start.clone());
    let onto = |s: &mut Value| {
        is_mine(s);
        the(s, 482)["base"] = json!("mira/477");
    };
    day.asks(&start, onto, row, &call).await;
}
