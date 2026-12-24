//! What is read from Slack and announced, against a stand-in for Slack on
//! loopback. The engine-level test needs an engine binary (see
//! `support/engine.rs`) and skips without one.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use slack::WorkerConfig;
use slack::messages::look::Look;
use slack::messages::poll::{slack_now, step_for};
use slack::messages::reading::Place;
use slack::messages::{MessageArrived, read_bridge_event};
use support::standin::{self, Request, Response, StandIn};

/// A message `seconds` after now, as Slack stores it.
fn said(seconds: i64, user: &str) -> Value {
    json!({ "type": "message", "user": user, "ts": ts(seconds), "text": "made-up words" })
}

fn ts(seconds: i64) -> String {
    let now: i64 = slack_now().split('.').next().unwrap().parse().unwrap();
    format!("{}.000100", now + seconds)
}

type Pages = Arc<Mutex<Box<dyn Fn(&Request) -> Response + Send>>>;

/// A Slack whose bot is `UBOT`, whose person is `UME`, and which answers reads
/// with whatever `pages` gives.
async fn slack(pages: impl Fn(&Request) -> Response + Send + 'static) -> (StandIn, Pages) {
    let pages: Pages = Arc::new(Mutex::new(Box::new(pages)));
    let answers = pages.clone();
    let standin = standin::start(move |request| {
        if request.path == "/api/auth.test" {
            let user = match request.header("authorization") {
                Some("Bearer xoxp-person") => "UME",
                _ => "UBOT",
            };
            return Response::json(
                json!({ "ok": true, "user_id": user, "url": "https://acme.slack.com/" }),
            );
        }
        answers.lock().unwrap()(request)
    })
    .await;
    (standin, pages)
}

fn page(messages: Vec<Value>) -> Response {
    Response::json(json!({ "ok": true, "messages": messages, "has_more": false }))
}

fn cfg(slack: &StandIn) -> WorkerConfig {
    WorkerConfig {
        bot_token: "xoxb-bot".into(),
        api_base_url: format!("{}/api", slack.origin),
        ..WorkerConfig::default()
    }
}

/// These channels, from now on.
fn reading(channels: &[&str]) -> BTreeMap<Place, Look> {
    let place = |name: &&str| Place::Channel {
        workspace: "default".into(),
        channel: name.to_string(),
    };
    let look = Look::from(&slack_now());
    channels
        .iter()
        .map(|name| (place(name), look.clone()))
        .collect()
}

fn reads(slack: &StandIn) -> Vec<Request> {
    let mut requests = slack.requests();
    requests.retain(|r| r.path != "/api/auth.test");
    requests
}

fn ids(found: &[MessageArrived]) -> Vec<&str> {
    found.iter().map(|m| m.event_id.as_str()).collect()
}

#[tokio::test]
async fn nothing_is_read_that_nobody_asks_about() {
    let (slack, _) = slack(|_| page(vec![])).await;
    let deps = standin::deps(cfg(&slack), Arc::default());
    assert!(
        step_for(&deps, BTreeMap::new(), Instant::now())
            .await
            .is_empty()
    );
    assert!(slack.requests().is_empty());
}

#[tokio::test]
async fn a_new_message_is_found_once_by_either_source() {
    let new = said(5, "U1");
    let (slack, _) = slack({
        let page_of = vec![new.clone(), said(-60, "U1")];
        move |_| page(page_of.clone())
    })
    .await;
    let deps = standin::deps(cfg(&slack), Arc::default());
    let now = Instant::now();
    let wanted = reading(&["C1"]);
    let found = step_for(&deps, wanted.clone(), now).await;
    let id = format!("slack:default:C1:{}", ts_of(&new));
    assert_eq!(ids(&found), [id.as_str()]);
    assert_eq!(
        found[0].link.as_deref(),
        Some(
            format!(
                "https://acme.slack.com/archives/C1/p{}",
                ts_of(&new).replace('.', "")
            )
            .as_str()
        )
    );

    let mut event = new.clone();
    event["channel"] = json!("C1");
    let same = read_bridge_event(&deps, &event).await.unwrap();
    assert_eq!(same.event_id, id, "Slack's event for it has the same id");

    let later = now + Duration::from_secs(60);
    assert!(step_for(&deps, wanted, later).await.is_empty());
}

fn ts_of(message: &Value) -> &str {
    message["ts"].as_str().unwrap()
}

#[tokio::test]
async fn a_reply_in_a_thread_of_the_channel_is_read_too() {
    let (parent_ts, reply_ts) = (ts(-60), ts(5));
    let (slack, _) = slack({
        let (parent_ts, reply_ts) = (parent_ts.clone(), reply_ts.clone());
        move |request| {
            let parent = json!({ "user": "U1", "ts": parent_ts, "thread_ts": parent_ts, "latest_reply": reply_ts });
            if request.path == "/api/conversations.replies" {
                let reply = json!({ "user": "U2", "ts": reply_ts, "thread_ts": parent_ts });
                return page(vec![parent, reply]);
            }
            page(vec![parent])
        }
    })
    .await;
    let deps = standin::deps(cfg(&slack), Arc::default());
    let now = Instant::now();
    let wanted = reading(&["C1"]);
    assert!(step_for(&deps, wanted.clone(), now).await.is_empty());
    let found = step_for(&deps, wanted, now + Duration::from_secs(1)).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].thread_ts, Some(parent_ts.clone()));
    let asked = reads(&slack);
    assert_eq!(asked[1].form()["ts"], json!(parent_ts));
}

#[tokio::test]
async fn slack_is_asked_no_sooner_than_it_says() {
    let (slack, pages) = slack(|_| Response {
        status: 429,
        headers: vec![("retry-after".into(), "120".into())],
        body: br#"{"ok":false,"error":"ratelimited"}"#.to_vec(),
    })
    .await;
    let deps = standin::deps(cfg(&slack), Arc::default());
    let now = Instant::now();
    let wanted = reading(&["C1", "C2"]);
    let new = said(5, "U1");
    step_for(&deps, wanted.clone(), now).await;
    *pages.lock().unwrap() = Box::new(move |_| page(vec![new.clone()]));
    step_for(&deps, wanted.clone(), now + Duration::from_secs(119)).await;
    assert_eq!(
        reads(&slack).len(),
        1,
        "the refusal counts for the whole workspace"
    );
    // Not lost: the refused read is made again.
    let mut found = step_for(&deps, wanted.clone(), now + Duration::from_secs(120)).await;
    found.extend(step_for(&deps, wanted.clone(), now + Duration::from_secs(121)).await);
    assert_eq!((found.len(), reads(&slack).len()), (1, 2), "one at a time");
    found.extend(step_for(&deps, wanted, now + Duration::from_secs(210)).await);
    assert_eq!(found.len(), 2);
}

#[tokio::test]
async fn a_conversation_the_bot_cannot_read_is_read_as_the_person() {
    let new = said(5, "U1");
    let (slack, _) = slack(move |request| {
        if request.header("authorization") == Some("Bearer xoxb-bot") {
            return Response::json(json!({ "ok": false, "error": "channel_not_found" }));
        }
        page(vec![new.clone()])
    })
    .await;
    let cfg = WorkerConfig {
        user_token: Some("xoxp-person".into()),
        ..cfg(&slack)
    };
    let deps = standin::deps(cfg, Arc::default());
    let now = Instant::now();
    let wanted = reading(&["C1"]);
    assert!(step_for(&deps, wanted.clone(), now).await.is_empty());
    let found = step_for(&deps, wanted, now + Duration::from_secs(3)).await;
    assert_eq!(found.len(), 1);
    assert!(
        found[0].use_user_token,
        "the reader of the text needs the same token"
    );
}

#[tokio::test]
async fn what_a_person_writes_anywhere_is_found_by_search() {
    let (thread_ts, reply_ts) = (ts(-60), ts(5));
    let link = format!("https://acme.slack.com/archives/C7/p1?thread_ts={thread_ts}&cid=C7");
    let hit = json!({ "channel": { "id": "C7" }, "user": "U1", "ts": reply_ts, "permalink": link });
    let (slack, _) = slack(move |_| {
        Response::json(json!({ "ok": true, "messages": { "matches": [hit.clone()] } }))
    })
    .await;
    let cfg = WorkerConfig {
        user_token: Some("xoxp-person".into()),
        ..cfg(&slack)
    };
    let deps = standin::deps(cfg, Arc::default());
    let person = Place::Person {
        workspace: "default".into(),
        user: "U1".into(),
    };
    let wanted = BTreeMap::from([(person, Look::from(&slack_now()))]);
    let found = step_for(&deps, wanted, Instant::now()).await;
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].channel.as_str(), &found[0].thread_ts),
        ("C7", &Some(thread_ts))
    );
    let asked = &reads(&slack)[0];
    assert_eq!(asked.form()["query"], "from:<@U1>");
    assert_eq!(asked.header("authorization"), Some("Bearer xoxp-person"));
}

#[tokio::test]
async fn an_observer_hears_of_a_message_and_only_this_worker_may_call_it() {
    let engine = match support::engine::spawn().await {
        Ok(engine) => engine,
        Err(reason) => return support::engine::skip(&reason),
    };
    let new = said(30, "U1");
    let (slack, _) = slack(move |_| page(vec![new.clone(), said(31, "UBOT")])).await;
    let told = Arc::new(Mutex::new(Vec::<Value>::new()));

    let worker = engine.client("slack");
    let config = Arc::new(tokio::sync::RwLock::new(Arc::new(cfg(&slack))));
    let deps = Arc::new(slack::deps::Deps::with_secret_fetch(
        worker.clone(),
        config,
        standin::fetch(Arc::default()),
    ));
    slack::messages::register(&worker);
    tokio::spawn(slack::messages::poll::run(deps));

    let consumer = engine.client("consumer");
    consumer.register_function(
        "consumer::told",
        iii_sdk::RegisterFunction::new({
            let told = told.clone();
            move |event: Value| {
                told.lock().unwrap().push(event["output"].clone());
                Ok::<_, iii_sdk::errors::Error>(json!(null))
            }
        }),
    );
    consumer.observe(
        iii_sdk::Source::function("slack::on-message")
            .filters(json!({ "input.channel": { "$eq": "C1" }, "input.own": { "$eq": false } }))
            .capture([iii_sdk::Capture::Output]),
        "consumer::told",
    );
    support::engine::until("the observer is told", || !told.lock().unwrap().is_empty()).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let told = told.lock().unwrap().clone();
    assert_eq!(told.len(), 1, "once, and not the worker's own: {told:?}");
    assert_eq!(
        (&told[0]["channel"], &told[0]["user"]),
        (&json!("C1"), &json!("U1"))
    );
    assert!(!told[0].to_string().contains("made-up words"), "no text");

    let forged = engine
        .call(&consumer, "slack::on-message", told[0].clone())
        .await;
    assert!(forged.is_err(), "private: {forged:?}");
    worker.shutdown_async().await;
    consumer.shutdown_async().await;
}
