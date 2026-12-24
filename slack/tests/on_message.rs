//! What an observer of `slack::on-message` hears, on a real engine and with a
//! stand-in for Slack on loopback. Skips without an engine binary (see
//! `support/engine.rs`).

mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use slack::WorkerConfig;
use slack::messages::poll::step;
use support::pages::{cfg, matches, now_ms, page, said, slack, ts, with_person};
use support::standin;

type Told = Arc<Mutex<Vec<Value>>>;

/// Observes `slack::on-message` with a function of its own, called `name`.
async fn listen(consumer: &iii_sdk::IIIClient, name: &str, filter: Value) -> Told {
    let told = Told::default();
    let list = told.clone();
    consumer.register_function(
        name,
        iii_sdk::RegisterFunction::new(move |event: Value| {
            list.lock().unwrap().push(event["output"].clone());
            Ok::<_, iii_sdk::errors::Error>(json!(null))
        }),
    );
    let source = iii_sdk::Source::function("slack::on-message")
        .filters(filter)
        .capture([iii_sdk::Capture::Output]);
    let observer = consumer.observe(source, name);
    observer.ready().await.expect("the observer is active");
    told
}

/// The engine, a slack worker whose loop the test runs itself, and a consumer
/// with one list of what it was told for each filter.
struct Observed {
    deps: Arc<slack::deps::Deps>,
    told: Vec<Told>,
    consumer: Arc<iii_sdk::IIIClient>,
    _engine: support::engine::Engine,
}

async fn observed(cfg: WorkerConfig, filters: Vec<Value>) -> Option<Observed> {
    let engine = match support::engine::spawn().await {
        Ok(engine) => engine,
        Err(reason) => {
            support::engine::skip(&reason);
            return None;
        }
    };
    let worker = engine.client("slack");
    let config = Arc::new(tokio::sync::RwLock::new(Arc::new(cfg)));
    let deps = Arc::new(slack::deps::Deps::with_secret_fetch(
        worker.clone(),
        config,
        standin::fetch(Arc::default()),
    ));
    slack::messages::register(&worker, &deps);
    let consumer = engine.client("consumer");
    let mut told = Vec::new();
    for (n, filter) in filters.into_iter().enumerate() {
        let name = format!("consumer::told-{n}");
        told.push(listen(&consumer, &name, filter).await);
    }
    support::engine::until("the worker knows its observers", || {
        worker.observers("slack::on-message").len() == told.len()
    })
    .await;
    Some(Observed {
        deps,
        told,
        consumer,
        _engine: engine,
    })
}

#[tokio::test]
async fn what_arrives_between_observing_and_the_first_look_is_told() {
    let written: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (slack, _) = slack({
        let written = written.clone();
        move |_| page(written.lock().unwrap().clone())
    })
    .await;
    let filter = json!({ "input.channel": { "$eq": "C1" } });
    let Some(o) = observed(cfg(&slack), vec![filter]).await else {
        return;
    };
    written.lock().unwrap().push(said(1, "U1"));
    // The loop comes round late.
    tokio::time::sleep(Duration::from_secs(3)).await;
    step(&o.deps, Instant::now(), now_ms()).await;
    support::engine::until("the observer is told", || {
        o.told[0].lock().unwrap().len() == 1
    })
    .await;
}

#[tokio::test]
async fn an_observer_of_a_channel_that_is_read_already_hears_nothing_from_before_it() {
    let written: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (slack, _) = slack({
        let written = written.clone();
        move |_| page(written.lock().unwrap().clone())
    })
    .await;
    let filter = json!({ "input.channel": { "$eq": "C1" } });
    let Some(o) = observed(cfg(&slack), vec![filter.clone()]).await else {
        return;
    };
    let now = Instant::now();
    step(&o.deps, now, now_ms()).await;
    written.lock().unwrap().push(said(1, "U1"));
    tokio::time::sleep(Duration::from_secs(3)).await;
    let second = listen(&o.consumer, "consumer::second", filter).await;
    support::engine::until("the worker knows both", || {
        o.deps.iii.observers("slack::on-message").len() == 2
    })
    .await;
    written.lock().unwrap().push(said(1, "U2"));
    step(&o.deps, now + Duration::from_secs(20), now_ms()).await;
    support::engine::until("both are told", || {
        o.told[0].lock().unwrap().len() == 2 && !second.lock().unwrap().is_empty()
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let second = second.lock().unwrap();
    assert_eq!(second.len(), 1, "{second:?}");
    assert_eq!(second[0]["user"], "U2");
}

#[tokio::test]
async fn a_message_that_turns_out_to_be_for_the_person_reaches_each_observer_once() {
    // Only the search knows that the person takes part in the thread.
    // The engine may take a while to start, so the reply is well ahead.
    let (thread_ts, reply_ts) = (ts(-60), ts(30));
    let link = format!("https://acme.slack.com/archives/C1/p1?thread_ts={thread_ts}&cid=C1");
    let reply = json!({ "user": "U1", "ts": reply_ts, "thread_ts": thread_ts });
    let parent = json!({ "user": "U2", "ts": thread_ts, "thread_ts": thread_ts,
        "latest_reply": reply_ts, "reply_users": ["UME", "U1"] });
    let hit = json!({ "channel": { "id": "C1" }, "user": "U1", "ts": reply_ts, "permalink": link });
    let listed = Arc::new(Mutex::new(false));
    let (slack, _) = slack({
        let listed = listed.clone();
        move |request| match request.path.as_str() {
            "/api/search.messages" if *listed.lock().unwrap() => matches(vec![hit.clone()]),
            "/api/search.messages" => matches(vec![]),
            "/api/conversations.replies" => page(vec![parent.clone(), reply.clone()]),
            _ => page(vec![parent.clone()]),
        }
    })
    .await;
    let filters = vec![
        json!({ "input.channel": { "$eq": "C1" } }),
        json!({ "input.for_me": { "$eq": true } }),
    ];
    let Some(o) = observed(with_person(&slack), filters).await else {
        return;
    };
    let now = Instant::now();
    for seconds in [0, 1, 4] {
        step(&o.deps, now + Duration::from_secs(seconds), now_ms()).await;
    }
    support::engine::until("the channel's observer is told", || {
        o.told[0].lock().unwrap().len() == 1
    })
    .await;
    assert!(o.told[1].lock().unwrap().is_empty());
    *listed.lock().unwrap() = true;
    for seconds in [20, 40, 60, 80] {
        step(&o.deps, now + Duration::from_secs(seconds), now_ms()).await;
    }
    support::engine::until("the person's observer is told", || {
        o.told[1].lock().unwrap().len() == 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (channel, person) = (o.told[0].lock().unwrap(), o.told[1].lock().unwrap());
    assert_eq!((channel.len(), person.len()), (1, 1), "each once");
    assert_eq!(channel[0]["event_id"], person[0]["event_id"]);
    assert_eq!(person[0]["for_me"], true);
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
    slack::messages::register(&worker, &deps);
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
