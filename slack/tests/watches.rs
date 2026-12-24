//! A chat that follows a channel, on a real engine, with stand-ins for Slack
//! and for the `state` worker. Skips without an engine (`support/engine.rs`).
//! Which messages count and when a watch ends is tested in `watches::rules`.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::{Capture, IIIClient, ObserverHandle, RegisterFunction, Source};
use serde_json::{Value, json};
use slack::WorkerConfig;
use slack::deps::Deps;
use slack::messages::poll::{slack_now, step};
use support::engine::{self, Engine};
use support::standin::{self, Response, StandIn};

type Shared<T> = Arc<Mutex<T>>;

/// `state::list`, `set` and `delete`, for one scope.
fn state(worker: &IIIClient) -> Shared<BTreeMap<String, Value>> {
    let store: Shared<BTreeMap<String, Value>> = Arc::default();
    let key = |request: &Value| request["key"].as_str().unwrap_or_default().to_string();
    let s = store.clone();
    worker.register_function(
        "state::list",
        RegisterFunction::new(move |_: Value| {
            Ok::<_, Error>(json!(s.lock().unwrap().values().collect::<Vec<_>>()))
        }),
    );
    let s = store.clone();
    worker.register_function(
        "state::set",
        RegisterFunction::new(move |request: Value| {
            s.lock()
                .unwrap()
                .insert(key(&request), request["value"].clone());
            Ok::<_, Error>(json!({}))
        }),
    );
    let s = store.clone();
    worker.register_function(
        "state::delete",
        RegisterFunction::new(move |request: Value| {
            s.lock().unwrap().remove(&key(&request));
            Ok::<_, Error>(json!({}))
        }),
    );
    store
}

/// Slack with one channel, `C1`, whose messages the test writes.
async fn slack(messages: Shared<Vec<Value>>) -> StandIn {
    standin::start(move |request| match request.path.as_str() {
        "/api/auth.test" => Response::json(
            json!({ "ok": true, "user_id": "UBOT", "url": "https://acme.slack.com/" }),
        ),
        "/api/conversations.info" => {
            Response::json(json!({ "ok": true, "channel": { "id": "C1", "name": "releases" } }))
        }
        _ => {
            let newest: Vec<Value> = messages.lock().unwrap().iter().rev().cloned().collect();
            Response::json(json!({ "ok": true, "messages": newest, "has_more": false }))
        }
    })
    .await
}

struct Try {
    engine: Engine,
    messages: Shared<Vec<Value>>,
    told: Shared<Vec<Value>>,
    chat: Arc<IIIClient>,
    config: WorkerConfig,
    /// The stand-ins live as long as the test.
    _slack: StandIn,
    _state: Arc<IIIClient>,
    stored: Shared<BTreeMap<String, Value>>,
    start: Instant,
    start_ms: i64,
    seconds: u64,
}

impl Try {
    async fn new() -> Option<Self> {
        let engine = match engine::spawn().await {
            Ok(engine) => engine,
            Err(reason) => {
                engine::skip(&reason);
                return None;
            }
        };
        let messages: Shared<Vec<Value>> = Arc::default();
        let slack = slack(messages.clone()).await;
        let state_worker = engine.client("state");
        let stored = state(&state_worker);
        let chat = engine.client("chat");
        let told: Shared<Vec<Value>> = Arc::default();
        let heard = told.clone();
        chat.register_function(
            "chat::told",
            RegisterFunction::new(move |event: Value| {
                heard.lock().unwrap().push(event["output"].clone());
                Ok::<_, Error>(json!(null))
            }),
        );
        Some(Self {
            config: WorkerConfig {
                bot_token: "xoxb-bot".into(),
                api_base_url: format!("{}/api", slack.origin),
                ..WorkerConfig::default()
            },
            engine,
            messages,
            told,
            chat,
            _slack: slack,
            _state: state_worker,
            stored,
            start: Instant::now(),
            start_ms: chrono::Utc::now().timestamp_millis(),
            seconds: 0,
        })
    }

    /// The slack worker, without its loop: the test moves the time itself.
    async fn worker(&self) -> Arc<Deps> {
        let iii = self.engine.client("slack");
        let config = Arc::new(tokio::sync::RwLock::new(Arc::new(self.config.clone())));
        let secrets = standin::fetch(Arc::default());
        let deps = Arc::new(Deps::with_secret_fetch(iii.clone(), config, secrets));
        slack::messages::register(&iii);
        slack::watches::register(&iii, &deps);
        // Answered after the registrations, so they are done.
        let listed = self.engine.call(&iii, "engine::workers::list", json!({}));
        listed.await.expect("the engine answers");
        deps
    }

    async fn observe(&self, deps: &Deps) -> ObserverHandle {
        let observer = self.chat.observe(
            Source::function("slack::message::on-event")
                .filters(json!({ "input.watch_id": { "$eq": "w1" } }))
                .capture([Capture::Output]),
            "chat::told",
        );
        observer.ready().await.expect("the observer is active");
        engine::until("the worker knows its observer", || {
            deps.iii.is_observed("slack::message::on-event")
        })
        .await;
        observer
    }

    async fn no_observer(&self, deps: &Deps, observer: ObserverHandle) {
        observer.dispose().await.expect("the observer goes");
        engine::until("the worker knows it is gone", || {
            !deps.iii.is_observed("slack::message::on-event")
        })
        .await;
    }

    fn write(&self, after: u32, user: &str) {
        let start: i64 = slack_now().split('.').next().unwrap().parse().unwrap();
        let ts = format!("{}.000100", start + i64::from(after));
        let message = json!({ "user": user, "ts": ts, "text": "made-up words" });
        self.messages.lock().unwrap().push(message);
    }

    /// `seconds` go by, a step of the worker's loop in each.
    async fn pass(&mut self, deps: &Deps, seconds: u64) {
        for _ in 0..seconds {
            self.seconds += 1;
            let now = self.start + Duration::from_secs(self.seconds);
            step(deps, now, self.start_ms + 1000 * self.seconds as i64).await;
        }
        // Deliveries come over the engine.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    /// For each event, who wrote the messages it lists.
    fn heard(&self) -> Vec<Vec<String>> {
        let told = self.told.lock().unwrap();
        let writers = |event: &Value| {
            let messages = event["messages"].as_array().unwrap().iter();
            messages
                .map(|m| m["user"].as_str().unwrap().to_string())
                .collect()
        };
        told.iter().map(writers).collect()
    }

    async fn call(&self, function: &str, extra: Value) -> Result<Value, Error> {
        let mut request = json!({ "watch_id": "w1" });
        let extra = extra.as_object().unwrap().clone();
        request.as_object_mut().unwrap().extend(extra);
        self.engine.call(&self.chat, function, request).await
    }
}

fn channel() -> Value {
    json!({ "link": "https://acme.slack.com/archives/C1", "expires_at": "2099-01-01T00:00:00Z" })
}

#[tokio::test]
async fn a_chat_hears_once_of_what_others_write_also_across_a_gap_and_a_restart() {
    let Some(mut t) = Try::new().await else {
        return;
    };
    let deps = t.worker().await;
    let observer = t.observe(&deps).await;
    let started = t.call("slack::message::watch", channel()).await.unwrap();
    assert_eq!(
        (&started["status"], &started["channel"]),
        (&json!("preparing"), &json!("C1"))
    );
    assert_eq!(started["snapshot"]["channel_name"], "releases");
    let again = t.call("slack::message::watch", channel()).await.unwrap();
    assert_eq!(
        again["expires_at"], started["expires_at"],
        "the running one"
    );
    let other = json!({ "channel": "C2", "expires_at": "2099-01-01T00:00:00Z" });
    assert!(t.call("slack::message::watch", other).await.is_err());

    let own = json!({ "watch_id": "w2", "user": "UBOT", "channel": "C1", "expires_at": "2099-01-01T00:00:00Z" });
    let own = t.call("slack::message::watch", own).await;
    assert!(own.unwrap_err().to_string().contains("own account"));

    t.write(1, "U1");
    t.write(2, "UBOT");
    t.write(3, "U2");
    t.pass(&deps, 30).await;
    assert_eq!(
        t.heard(),
        [["U1", "U2"]],
        "one event, without the worker's own"
    );
    assert!(
        !t.told.lock().unwrap()[0]
            .to_string()
            .contains("made-up words")
    );
    let stored = json!(*t.stored.lock().unwrap()).to_string();
    assert!(
        !stored.contains("made-up words"),
        "no text at rest: {stored}"
    );

    // The observer is gone while the agent works; two more people write.
    t.no_observer(&deps, observer).await;
    t.write(4, "U3");
    t.pass(&deps, 30).await;
    t.write(5, "U4");
    t.pass(&deps, 30).await;
    assert_eq!(t.heard().len(), 1);
    let status = t
        .call("slack::message::watch-status", json!({}))
        .await
        .unwrap();
    assert_eq!(status["health"]["held_messages"], 2, "{status}");
    let observer = t.observe(&deps).await;
    t.pass(&deps, 1).await;
    assert_eq!(t.heard()[1..], [["U3", "U4"]], "both, in one event");
    t.pass(&deps, 30).await;
    assert_eq!(t.heard().len(), 2);

    // The worker restarts, and somebody writes while it is away.
    deps.iii.shutdown_async().await;
    t.write(6, "U5");
    let deps = t.worker().await;
    engine::until("the observer is back", || {
        deps.iii.is_observed("slack::message::on-event")
    })
    .await;
    t.pass(&deps, 30).await;
    assert_eq!(t.heard()[2..], [["U5"]], "nothing twice, nothing lost");

    let stopped = t.call("slack::message::unwatch", json!({})).await.unwrap();
    assert_eq!(stopped["stopped_because"], "unwatched");
    t.write(7, "U6");
    t.pass(&deps, 30).await;
    assert_eq!(t.heard().len(), 3, "no last event either");
    drop(observer);
}
