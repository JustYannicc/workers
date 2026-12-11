//! `email::on-new-mail` through an isolated real engine (`III_ENGINE_BIN`, on
//! an ephemeral 127.0.0.1 port; the test skips when it is not set): the
//! function is private with the `NewMailEvent` formats, the dispatcher calls
//! it only while it is observed and without waiting for targets, and iii
//! delivers each event to the observers whose filters on `input.account` and
//! `input.folder` match it. The listeners' marks go through `state::get` and
//! `state::set`, and a missing `state` worker leaves them unstored instead of
//! failing.

use std::collections::HashMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use email::events::Event;
use email::events::dispatcher::{Delivery, EngineDispatcher, EventDispatcher};
use email::events::new_mail::{self, NewMailEvent, ON_NEW_MAIL_FN};
use email::provider::imap::resume::{Mark, MarkStore, Place, STATE_SCOPE, StateMarks, Stored};
use iii_sdk::runtime::{IIIConnectionState, WorkerMetadata};
use iii_sdk::{
    CallRequest, Capture, IIIClient, InitOptions, RegisterFunction, Source, register_worker,
};
use serde_json::{Value, json};

const TARGET: &str = "support-bot::on-mail";

struct RealEngine {
    child: Child,
    url: String,
    _root: tempfile::TempDir,
}

impl RealEngine {
    /// `None` (the test skips) without `III_ENGINE_BIN`, except under
    /// `CI=true`, where CI installs the engine and a missing one must fail.
    async fn start() -> Option<Self> {
        let Some(binary) = std::env::var_os("III_ENGINE_BIN").map(PathBuf::from) else {
            assert!(
                std::env::var("CI").as_deref() != Ok("true"),
                "III_ENGINE_BIN is unset under CI=true: CI installs the engine for these tests"
            );
            return None;
        };
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("engine.yaml");
        std::fs::write(
            &config,
            format!(
                "workers:\n  - name: iii-worker-manager\n    config:\n      host: 127.0.0.1\n      port: {port}\n"
            ),
        )
        .unwrap();
        let child = Command::new(binary)
            .args(["--no-update-check", "--config"])
            .arg(&config)
            .current_dir(root.path())
            .env("III_TELEMETRY_ENABLED", "false")
            .env("OTEL_ENABLED", "false")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let engine = Self {
            child,
            url: format!("ws://127.0.0.1:{port}"),
            _root: root,
        };
        let probe = engine.client("engine-probe").await;
        tokio::time::timeout(Duration::from_secs(30), async {
            while call(&probe, "engine::functions::list", json!({}))
                .await
                .is_err()
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the engine answers");
        probe.shutdown_async().await;
        Some(engine)
    }

    async fn client(&self, name: &str) -> Arc<IIIClient> {
        let iii = register_worker(
            &self.url,
            InitOptions {
                metadata: Some(WorkerMetadata {
                    name: name.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        tokio::time::timeout(Duration::from_secs(30), async {
            while iii.get_connection_state() != IIIConnectionState::Connected {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("connected to the engine");
        Arc::new(iii)
    }
}

impl Drop for RealEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn call(iii: &IIIClient, function_id: &str, payload: Value) -> Result<Value, iii_sdk::Error> {
    iii.call(CallRequest {
        function_id: function_id.into(),
        payload,
        action: None,
        timeout_ms: Some(10_000),
    })
    .await
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"));
}

fn place(folder: &str) -> Place {
    Place {
        account: "support".into(),
        host: "imap.example.com".into(),
        port: 993,
        login: "help".into(),
        folder: folder.into(),
    }
}

fn mail(account: &str, folder: &str, uid: u32) -> Event {
    Event {
        account: account.into(),
        folder: folder.into(),
        uid,
        uid_validity: Some(7),
        message_id: Some(format!("<{uid}@mx.example.com>")),
        from: Some("alice@example.com".into()),
        subject: Some(format!("Ticket #{uid}")),
        snippet: Some("hello".into()),
        ts: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_new_mail_is_private_and_reaches_the_matching_observers() {
    let Some(engine) = RealEngine::start().await else {
        eprintln!("skipping: set III_ENGINE_BIN to run against a real engine");
        return;
    };
    let iii = engine.client("email").await;
    new_mail::register(&iii);
    let consumer = engine.client("support-bot").await;

    let row = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(row) = call(
                &consumer,
                "engine::functions::info",
                json!({ "function_id": ON_NEW_MAIL_FN }),
            )
            .await
            {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("email::on-new-mail is registered");
    assert_eq!(row["private"], true, "{row}");
    assert!(row.get("args_format").is_none(), "takes no args: {row}");
    assert_eq!(row["request_schema"]["title"], "NewMailEvent", "{row}");
    assert_eq!(row["response_schema"]["title"], "NewMailEvent", "{row}");
    let refused = call(
        &consumer,
        ON_NEW_MAIL_FN,
        serde_json::to_value(NewMailEvent::from(mail("support", "INBOX", 0))).unwrap(),
    )
    .await
    .unwrap_err();
    assert!(refused.to_string().contains("FORBIDDEN"), "{refused}");

    let dispatcher = EngineDispatcher::new(iii.clone());
    // Unobserved: the dispatch makes no call.
    assert!(!iii.is_observed(ON_NEW_MAIL_FN));
    assert_eq!(
        dispatcher.dispatch(mail("support", "INBOX", 1)).await,
        Delivery::Unobserved,
        "nothing observes: no call"
    );

    let received: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = received.clone();
    consumer.register_function(
        TARGET,
        RegisterFunction::new_async(move |event: Value| {
            let log = log.clone();
            async move {
                // capture [output]: the event is the envelope's `output`.
                log.lock().unwrap().push(event["output"].clone());
                // A slow target: the dispatch does not wait for it.
                tokio::time::sleep(Duration::from_secs(2)).await;
                Ok::<_, iii_sdk::Error>(Value::Null)
            }
        }),
    );
    let observer = consumer.observe(
        Source::function(ON_NEW_MAIL_FN)
            .filters(json!({
                "input.account": { "$eq": "support" },
                "input.folder": { "$eq": "INBOX" },
            }))
            .capture([Capture::Output]),
        TARGET,
    );
    tokio::time::timeout(Duration::from_secs(10), observer.ready())
        .await
        .expect("observer answered")
        .expect("email::on-new-mail accepts an observer without args");
    until("the email worker sees the observer", || {
        iii.is_observed(ON_NEW_MAIL_FN)
    })
    .await;

    let started = Instant::now();
    // Observed: each call goes out, and the observer's filters pick.
    for (account, folder, uid) in [
        ("sales", "INBOX", 2),
        ("support", "Archive", 3),
        ("support", "INBOX", 4),
    ] {
        assert_eq!(
            dispatcher.dispatch(mail(account, folder, uid)).await,
            Delivery::Sent
        );
    }
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the dispatch does not wait for targets"
    );
    until("the observer receives the matching event", || {
        !received.lock().unwrap().is_empty()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let events = received.lock().unwrap().clone();
    assert_eq!(
        events,
        vec![serde_json::to_value(NewMailEvent::from(mail("support", "INBOX", 4))).unwrap()]
    );

    observer.dispose().await.unwrap();
    until("the email worker sees the observer leave", || {
        !iii.is_observed(ON_NEW_MAIL_FN)
    })
    .await;
    assert_eq!(
        dispatcher.dispatch(mail("support", "INBOX", 5)).await,
        Delivery::Unobserved
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(received.lock().unwrap().len(), 1);

    consumer.shutdown_async().await;
    iii.shutdown_async().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn marks_are_kept_in_state_and_missing_state_is_not_fatal() {
    let Some(engine) = RealEngine::start().await else {
        eprintln!("skipping: set III_ENGINE_BIN to run against a real engine");
        return;
    };
    let iii = engine.client("email").await;
    let marks = StateMarks::new(iii.clone());
    let mark = Mark {
        uid_validity: 7,
        uid: 42,
    };

    // No `state` worker: unreadable, and saving does not fail. What this
    // process saved still answers for the folder.
    assert_eq!(marks.load(&place("INBOX")).await, Stored::Unreadable);
    marks.save(&place("INBOX"), mark).await;
    assert_eq!(marks.load(&place("INBOX")).await, Stored::Mark(mark));
    assert_eq!(marks.load(&place("Archive")).await, Stored::Unreadable);

    // A stand-in `state` worker with the stock `state::get` / `state::set`
    // contract: `{ scope, key[, value] }`, the raw value or null back.
    let state = engine.client("state").await;
    let store: Arc<Mutex<HashMap<(String, String), Value>>> = Arc::default();
    let kept = store.clone();
    state.register_function(
        "state::set",
        RegisterFunction::new_async(move |input: Value| {
            let kept = kept.clone();
            async move {
                let key = (
                    input["scope"].as_str().unwrap().to_string(),
                    input["key"].as_str().unwrap().to_string(),
                );
                kept.lock().unwrap().insert(key, input["value"].clone());
                Ok::<_, iii_sdk::Error>(Value::Null)
            }
        }),
    );
    let kept = store.clone();
    state.register_function(
        "state::get",
        RegisterFunction::new_async(move |input: Value| {
            let kept = kept.clone();
            async move {
                let key = (
                    input["scope"].as_str().unwrap().to_string(),
                    input["key"].as_str().unwrap().to_string(),
                );
                Ok::<_, iii_sdk::Error>(
                    kept.lock()
                        .unwrap()
                        .get(&key)
                        .cloned()
                        .unwrap_or(Value::Null),
                )
            }
        }),
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        while call(
            &iii,
            "state::get",
            json!({ "scope": "probe", "key": "probe" }),
        )
        .await
        .is_err()
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("the stand-in state worker answers");

    // A store with nothing in memory reads what `state` holds.
    let restarted = StateMarks::new(iii.clone());
    assert_eq!(
        restarted.load(&place("INBOX")).await,
        Stored::Nothing,
        "nothing stored yet"
    );
    let newer = Mark { uid: 43, ..mark };
    marks.save(&place("INBOX"), newer).await;
    assert_eq!(
        store
            .lock()
            .unwrap()
            .get(&(STATE_SCOPE.to_string(), place("INBOX").state_key())),
        Some(&json!({ "uid_validity": 7, "uid": 43 }))
    );
    assert_eq!(restarted.load(&place("INBOX")).await, Stored::Mark(newer));
    assert_eq!(
        restarted.load(&place("Archive")).await,
        Stored::Nothing,
        "one mark per folder"
    );
    let mut moved = place("INBOX");
    moved.login = "sales".into();
    assert_eq!(
        restarted.load(&moved).await,
        Stored::Nothing,
        "an account pointed at another mailbox does not read the old one's mark"
    );

    // A save `state` missed: the newer mark in memory wins.
    store.lock().unwrap().insert(
        (STATE_SCOPE.to_string(), place("INBOX").state_key()),
        json!(mark),
    );
    assert_eq!(marks.load(&place("INBOX")).await, Stored::Mark(newer));
    assert_eq!(restarted.load(&place("INBOX")).await, Stored::Mark(mark));

    // An older listener still running beside its replacement saves a lower
    // mark: neither memory nor `state` moves back.
    let behind = Mark { uid: 42, ..mark };
    let ahead = Mark { uid: 45, ..mark };
    let overlapping = StateMarks::new(iii.clone());
    overlapping.save(&place("Sent"), ahead).await;
    overlapping.save(&place("Sent"), behind).await;
    assert_eq!(
        store
            .lock()
            .unwrap()
            .get(&(STATE_SCOPE.to_string(), place("Sent").state_key())),
        Some(&json!(ahead))
    );
    assert_eq!(overlapping.load(&place("Sent")).await, Stored::Mark(ahead));

    // A value that is not a mark counts as nothing stored.
    store.lock().unwrap().insert(
        (STATE_SCOPE.to_string(), place("INBOX").state_key()),
        json!("garbage"),
    );
    assert_eq!(restarted.load(&place("INBOX")).await, Stored::Nothing);

    state.shutdown_async().await;
    iii.shutdown_async().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restarted_worker_knows_the_observers_before_it_catches_up() {
    let Some(engine) = RealEngine::start().await else {
        eprintln!("skipping: set III_ENGINE_BIN to run against a real engine");
        return;
    };
    // The observer is there before the email worker (re)starts.
    let consumer = engine.client("support-bot").await;
    consumer.register_function(
        TARGET,
        RegisterFunction::new_async(
            |_event: Value| async move { Ok::<_, iii_sdk::Error>(Value::Null) },
        ),
    );
    let observer = consumer.observe(
        Source::function(ON_NEW_MAIL_FN).capture([Capture::Output]),
        TARGET,
    );

    let iii = engine.client("email").await;
    let dispatcher = EngineDispatcher::new(iii.clone());
    new_mail::register(&iii);
    // The engine has not answered the registration yet, so a catch-up
    // announcing now would reach nobody.
    assert!(
        !iii.is_observed(ON_NEW_MAIL_FN),
        "the observers come with the registration's answer"
    );
    // What a start's catch-up waits for before it announces.
    tokio::time::timeout(Duration::from_secs(10), dispatcher.observers_known())
        .await
        .expect("the wait is bounded");
    assert_eq!(
        dispatcher.dispatch(mail("support", "INBOX", 1)).await,
        Delivery::Sent,
        "the catch-up reaches the observer that was already there"
    );
    tokio::time::timeout(Duration::from_secs(10), observer.ready())
        .await
        .expect("observer answered")
        .expect("observer accepted");

    consumer.shutdown_async().await;
    iii.shutdown_async().await;
}
