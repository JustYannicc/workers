#![cfg(feature = "test-fixtures")]
//! A ready agent is asked for its lists again when somebody reads old ones.

mod support;

use acp_client::cache::ProbeStatus;
use acp_client::manager::ManagerOptions;
use serde_json::{Value, json};
use std::time::Duration;
use support::{boot_with_options, eventually, fast_run};

const MODELS: &str = "acp-fake::harness::models";

/// An agent with `models` that deletes the session a look opens, if `deletes`.
fn script(models: &[&str], deletes: bool) -> Value {
    let models: Vec<Value> = (models.iter())
        .map(|model| json!({ "value": model, "name": model }))
        .collect();
    let choice = json!({ "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": "big", "options": models });
    let session = json!({ "sessionId": "fake-1", "configOptions": [choice] });
    json!({ "delete": deletes, "answers": { "session/new": { "result": session } } })
}

/// Every look finds the lists old.
fn at_once() -> ManagerOptions {
    ManagerOptions {
        lists_fresh: Some(Duration::ZERO),
        ..support::options(fast_run(), None)
    }
}

// Prevents: a model the agent got since its probe showing only after a chat ran
// in it, and a failed look taking a working agent away.
#[tokio::test]
async fn what_the_agent_gets_meanwhile_shows_without_a_chat() {
    let s = boot_with_options(script(&["big"], true), json!({}), json!({}), at_once()).await;
    s.agent.rewrite(script(&["big", "novel"], true));
    let shows = || async {
        let models = s.host.invoke(MODELS, json!({})).await.unwrap();
        let rows = models["models"].as_array().unwrap();
        rows.iter().any(|row| row["id"] == "novel")
    };
    eventually("the new model shows", shows).await;

    // It fails now: what is known stays, and the agent stays ready.
    let broken = json!({ "error": { "code": -32603, "message": "broken" } });
    let broken = json!({ "delete": true, "answers": { "initialize": broken } });
    s.agent.rewrite(broken);
    let looks = s.log().len();
    assert!(shows().await);
    eventually("it was asked again", || async { s.log().len() > looks }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let cache = s.manager.cache("fake").await.unwrap();
    assert_eq!(cache.status, ProbeStatus::Ready);
    assert!(shows().await);
}

// Prevents: an empty session in the agent's history for every look.
#[tokio::test]
async fn an_agent_that_keeps_every_session_is_left_alone() {
    let s = boot_with_options(script(&["big"], false), json!({}), json!({}), at_once()).await;
    s.host.invoke(MODELS, json!({})).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(s.log().is_empty(), "{:?}", s.log());
}
