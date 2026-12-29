//! Recordings of a tab a person has, asked of the real `browser` binary with a
//! real Chromium and ffmpeg: their own is theirs, also afterwards, and an
//! agent's goes on once the tab is given back. What it shows meanwhile is in
//! `recording.rs`.

#![cfg(unix)]

use std::time::Duration;

use serde_json::{Value, json};

#[path = "support/held_tab.rs"]
mod held_tab;
#[path = "support/loopback.rs"]
mod loopback;
#[path = "support/required.rs"]
mod required;
use held_tab::{HELD, Tab, no_persons, person, turn};

async fn call(tab: &Tab, who: &Value, function: &str, data: Value) -> Result<Value, String> {
    let function_id = format!("browser::recording::{function}");
    tab.engine.call(who, &function_id, data).await
}

/// The ids `who` is told of, and the bytes they are said to take.
async fn listed(tab: &Tab, who: &Value) -> (Vec<Value>, u64) {
    let list = call(tab, who, "list", json!({})).await.expect("a list");
    let rows = list["recordings"].as_array().unwrap().iter();
    let ids = rows.map(|it| it["recording_id"].clone()).collect();
    (ids, list["total_bytes"].as_u64().unwrap())
}

/// Nobody but a person finds it, by any function.
async fn is_hidden(tab: &Tab, id: &Value, when: &str) {
    for who in no_persons() {
        assert_eq!(listed(tab, &who).await, (vec![], 0), "{when}");
        for function in ["get", "read", "keep", "delete"] {
            let refused = call(tab, &who, function, json!({ "recording_id": id })).await;
            let refused = refused.expect_err(when);
            assert!(refused.contains("no recording"), "{when}: {refused}");
        }
        let stop = json!({ "session_id": tab.id });
        let stopped = call(tab, &who, "stop", stop).await.expect("an answer");
        assert_eq!(stopped["ok"], false, "{when}: {stopped}");
        assert!(stopped.get("path").is_none(), "{when}: {stopped}");
    }
    assert!(listed(tab, &person()).await.0.contains(id), "{when}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recording_of_a_tab_a_person_has_stays_theirs() {
    if required::required(which::which("ffmpeg").ok(), "`ffmpeg` on PATH").is_none() {
        eprintln!("skipping: ffmpeg not available");
        return;
    }
    let tab = Tab::open("recording").await;
    let theirs = json!({ "holder": "desk" });
    let a_while = || tokio::time::sleep(Duration::from_millis(1_000));

    // Begun before they took the tab, and stopped after they gave it back.
    let begun = tab.ask(&person(), "recording::start", json!({})).await;
    let first = begun.expect("a recording")["recording_id"].clone();
    a_while().await;
    assert_eq!(tab.hold("desk", 60).await["yours"], true);
    let mut typed = theirs.clone();
    typed["action"] = json!("click");
    typed["x"] = json!(50);
    typed["y"] = json!(75);
    tab.ask(&person(), "act", typed).await.expect("theirs");
    a_while().await;
    assert!(tab.hold("desk", 0).await.is_null(), "given back");
    is_hidden(&tab, &first, "it runs").await;
    let stopped = tab.ask(&person(), "recording::stop", json!({})).await;
    let stopped = stopped.expect("a video");
    assert_eq!(stopped["recording"]["while_held"], true, "{stopped}");
    is_hidden(&tab, &first, "it is there").await;

    // Begun while they had it.
    assert_eq!(tab.hold("desk", 60).await["yours"], true);
    let begun = tab.ask(&person(), "recording::start", theirs.clone()).await;
    let second = begun.expect("a recording")["recording_id"].clone();
    a_while().await;
    let stopped = tab.ask(&person(), "recording::stop", theirs).await;
    assert_eq!(stopped.expect("a video")["ok"], true);
    assert!(tab.hold("desk", 0).await.is_null(), "given back");
    is_hidden(&tab, &second, "begun by who had it").await;

    // An agent's own: it goes on over a hold, which it can't end it in.
    let begun = tab.ask(&turn(), "recording::start", json!({})).await;
    let agents = begun.expect("the tab is free")["recording_id"].clone();
    assert_eq!(tab.hold("desk", 60).await["yours"], true);
    let refused = tab.ask(&turn(), "recording::stop", json!({})).await;
    assert!(refused.unwrap_err().contains(HELD));
    a_while().await;
    assert!(tab.hold("desk", 0).await.is_null(), "given back");
    a_while().await;
    let stopped = tab.ask(&turn(), "recording::stop", json!({})).await;
    let stopped = stopped.expect("its own");
    assert_eq!(stopped["ok"], true, "{stopped}");
    assert!(stopped["recording"].get("while_held").is_none());
    let size = stopped["recording"]["size_bytes"].as_u64().unwrap();
    assert_eq!(listed(&tab, &turn()).await, (vec![agents.clone()], size));

    // Their tab is gone.
    let deleted = json!({ "recording_id": agents });
    call(&tab, &turn(), "delete", deleted)
        .await
        .expect("its own");
    let closed = tab.ask(&person(), "sessions::stop", json!({})).await;
    closed.expect("closed");
    is_hidden(&tab, &second, "the tab is gone").await;
}
