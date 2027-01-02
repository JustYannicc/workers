//! With `own_only_minutes`, asked of the registered functions: an agent gets only
//! the emulator its own chat opened, and none that became a person's.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use android::emulators::Emulators;
use android::functions::{catalog, register_all};
use iii_sdk::{IIIClient, InitOptions, register_worker};
use serde_json::{Value, json};
use tokio::sync::mpsc;

#[path = "support/engine.rs"]
mod support;
use support::engine;
#[allow(dead_code)]
#[path = "support/sdk.rs"]
mod sdk;
use sdk::Sdk;

const PHONE: &str = "Pixel_7";
const NOBODY: &str = "  Accounts: 0\n";

struct World {
    sdk: Sdk,
    emulators: Arc<Emulators>,
    iii: Arc<IIIClient>,
    wire: mpsc::UnboundedSender<Value>,
    captured: mpsc::UnboundedReceiver<Value>,
    calls: u32,
}

impl World {
    /// Two devices that are off, and nobody's. `minutes`: `own_only_minutes`.
    async fn new(minutes: u32) -> Self {
        let sdk = Sdk::new();
        sdk.android_comes_up();
        sdk.write("accounts", NOBODY);
        sdk.write("android-id", "3f1c9a77d2e4b650");
        let (address, wire, mut captured) = engine().await;
        let iii = Arc::new(register_worker(&address, InitOptions::default()));
        let emulators = sdk.over(&iii);
        let mut config = (**emulators.config.load()).clone();
        config.own_only_minutes = minutes;
        // What this is about is not who was first.
        config.chat_hold_minutes = 0;
        emulators.config.store(Arc::new(config));
        register_all(&iii, &emulators);
        tokio::spawn(emulators.clone().watch_loop());
        let mut coming: Vec<&str> = catalog().iter().map(|function| function.id).collect();
        while !coming.is_empty() {
            let registered = tokio::time::timeout(Duration::from_secs(20), captured.recv())
                .await
                .unwrap_or_else(|_| panic!("never registered: {coming:?}"))
                .unwrap();
            coming.retain(|id| registered["id"] != *id);
        }
        Self {
            sdk,
            emulators,
            iii,
            wire,
            captured,
            calls: 0,
        }
    }

    /// What `who` is answered: nothing, or the error. `who` is a session, or nobody
    /// for a person. The session `helper` was started from `a`, and nobody knows
    /// `stranger`.
    async fn call(&mut self, who: Option<&str>, id: &str, more: Value) -> String {
        self.calls += 1;
        let invocation = format!("00000000-0000-4000-8000-{:012}", self.calls);
        let mut data = json!({
            "udid": PHONE, "kind": "tap", "phase": "down", "x": 1, "y": 1, "button": "home",
            "text": "x", "keys": ["enter"], "bundle_id": "com.example.app",
            "url": "https://example.com", "ref": "e1", "name": format!("{PHONE}/screenshot-1.png"),
        });
        let fields = data.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        let mut message = json!({
            "type": "invokefunction", "invocation_id": invocation, "function_id": id, "data": data,
        });
        if let Some(session) = who {
            message["baggage"] = json!(format!("iii.session.id={session}"));
        }
        self.wire.send(message).unwrap();
        let (wire, captured) = (&self.wire, &mut self.captured);
        let answered = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let frame = captured.recv().await.unwrap();
                if frame["type"] == "invokefunction" && frame["function_id"] == "session::get" {
                    let session = match frame["data"]["session_id"].as_str() {
                        Some("helper") => {
                            json!({ "meta": { "metadata": { "parent_session_id": "a" } } })
                        }
                        Some("a" | "b") => json!({ "meta": { "metadata": {} } }),
                        _ => Value::Null,
                    };
                    let answer = json!({
                        "type": "invocationresult", "invocation_id": frame["invocation_id"],
                        "function_id": "session::get", "result": session,
                    });
                    wire.send(answer).unwrap();
                }
                if frame["type"] == "invocationresult" && frame["invocation_id"] == invocation {
                    break match &frame["error"] {
                        Value::Null => String::new(),
                        error => error.to_string(),
                    };
                }
            }
        });
        answered
            .await
            .unwrap_or_else(|_| panic!("{id} did not answer"))
    }

    async fn is_fine(&mut self, who: Option<&str>, id: &str) {
        let error = self.call(who, id, json!({})).await;
        assert!(error.is_empty(), "{id} by {who:?}: {error}");
    }

    async fn is_refused(&mut self, who: &str, id: &str, why: &str) {
        let error = self.call(Some(who), id, json!({})).await;
        assert!(error.contains(why), "{id} by {who}: {error:?}");
    }

    async fn end(self) {
        self.iii.shutdown_async().await;
        drop(self.sdk);
    }
}

const NOT_YOURS: &str = "didn't open this device";
const SIGNED_IN: &str = "signed in to an account";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_function_refuses_a_chat_that_did_not_open_the_device() {
    let mut w = World::new(60).await;
    w.is_fine(Some("a"), "android::open").await;
    // Only these say nothing of a screen and change nothing on a device, start one,
    // ask a person each time, or are refused to every chat anyway.
    let others = [
        "android::tenants::list",
        "android::devices::list",
        "android::storage",
        "android::media::list",
        "android::media::delete",
        "android::media::delete-left-over",
        "android::devices::boot",
        "android::open",
        "android::control",
        "android::watch",
    ];
    let mut asked = 0;
    for spec in catalog().iter().filter(|s| !others.contains(&s.id)) {
        w.is_refused("b", spec.id, NOT_YOURS).await;
        asked += 1;
    }
    assert!(asked >= 15, "{asked}");
    w.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_is_its_chats_until_it_is_shut_down_or_opened_by_another() {
    let mut w = World::new(60).await;
    w.is_refused("a", "android::key", NOT_YOURS).await;
    // A person's start gives it to no chat.
    w.is_fine(None, "android::devices::boot").await;
    w.is_refused("a", "android::key", NOT_YOURS).await;
    w.is_fine(Some("a"), "android::open").await;
    w.is_fine(Some("a"), "android::key").await;
    w.is_fine(Some("helper"), "android::key").await;
    w.is_fine(None, "android::key").await;
    for stranger in ["stranger", "code-runner"] {
        w.is_refused(stranger, "android::key", "couldn't be looked up")
            .await;
        w.is_refused(stranger, "android::open", "couldn't be looked up")
            .await;
    }
    // One chat at a time.
    w.is_fine(Some("b"), "android::devices::boot").await;
    w.is_fine(Some("b"), "android::key").await;
    w.is_refused("a", "android::key", NOT_YOURS).await;
    w.is_refused("a", "android::devices::shutdown", NOT_YOURS)
        .await;
    w.is_fine(Some("b"), "android::devices::shutdown").await;
    w.is_fine(None, "android::devices::boot").await;
    w.is_refused("b", "android::key", NOT_YOURS).await;
    // A worker that starts again knows of no chat.
    w.is_fine(Some("b"), "android::open").await;
    let again = w.sdk.over(&w.iii);
    again.adopt().await;
    let b = iii_device_control::Chat {
        id: "b".into(),
        name: None,
        certain: true,
    };
    let mut config = (**again.config.load()).clone();
    config.own_only_minutes = 60;
    again.config.store(Arc::new(config));
    let error = android::own::may_chat_use(&again, PHONE, &b).await;
    assert!(error.unwrap_err().contains(NOT_YOURS));
    w.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_somebody_signed_in_on_is_a_persons_until_it_is_wiped() {
    let mut w = World::new(60).await;
    w.is_fine(Some("a"), "android::open").await;
    w.is_fine(Some("a"), "android::key").await;
    w.sdk.write("accounts", "  Accounts: 0\n  Accounts: 1\n");
    for id in [
        "android::key",
        "android::screenshot",
        "android::media::read",
        "android::open",
    ] {
        w.is_refused("a", id, SIGNED_IN).await;
    }
    w.is_fine(None, "android::key").await;
    // The account is gone again, and what it left behind isn't.
    w.sdk.write("accounts", NOBODY);
    w.is_refused("a", "android::key", SIGNED_IN).await;
    w.is_refused("b", "android::open", SIGNED_IN).await;
    // Wiped: it is another device by its number.
    w.sdk.write("android-id", "90d2c4417be03fa5");
    w.is_fine(Some("b"), "android::open").await;
    w.is_fine(Some("b"), "android::key").await;
    // Android says nothing of accounts, or not which device it is.
    w.sdk.write("accounts", "");
    w.is_refused("b", "android::key", SIGNED_IN).await;
    w.sdk.write("accounts", NOBODY);
    w.sdk.write("android-id", "");
    w.is_refused("b", "android::key", SIGNED_IN).await;
    w.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_a_person_named_is_no_agents_also_without_the_rest() {
    let mut w = World::new(0).await;
    // Without the setting every chat uses each device, as before.
    w.is_fine(Some("a"), "android::open").await;
    w.is_fine(Some("b"), "android::key").await;
    w.sdk.write("accounts", "  Accounts: 1\n");
    w.is_fine(Some("b"), "android::key").await;
    let mut config = (**w.emulators.config.load()).clone();
    config.persons_devices = vec![PHONE.into()];
    w.emulators.config.store(Arc::new(config));
    for id in [
        "android::open",
        "android::key",
        "android::screenshot",
        "android::media::read",
    ] {
        w.is_refused("a", id, "a person's alone").await;
    }
    w.is_fine(None, "android::key").await;
    w.end().await;
}
