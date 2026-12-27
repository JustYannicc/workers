//! Which functions say that a person must allow each call an agent makes
//! (`metadata.needs_human`), read from the registrations the engine receives.

#[path = "../../judge-typesafe/tests/support/fake_engine.rs"]
mod fake_engine;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, RwLock};

use iii_kanban::config::KanbanConfig;
use iii_kanban::functions::{Ctx, register_functions};
use iii_kanban::store::BoardStore;
use iii_sdk::{CallRequest, InitOptions, register_worker};
use serde_json::{Value, json};

const NEEDS_HUMAN: &[&str] = &["kanban::question::answer"];

const NEEDS_NO_HUMAN: &[&str] = &[
    "kanban::agent::list",
    "kanban::config::info",
    "kanban::milestone::get",
    "kanban::milestone::list",
    "kanban::project::list",
    "kanban::release::list",
    "kanban::ticket::lookup",
];

const NOT_MARKED: &[&str] = &[
    "kanban::activity::list",
    "kanban::board::get",
    "kanban::comment::create",
    "kanban::comment::list",
    "kanban::label::convert",
    "kanban::mention::get",
    "kanban::mention::milestone::get",
    "kanban::mention::milestone::search",
    "kanban::mention::project::get",
    "kanban::mention::project::search",
    "kanban::mention::search",
    "kanban::milestone::complete",
    "kanban::milestone::create",
    "kanban::milestone::delete",
    "kanban::milestone::reopen",
    "kanban::milestone::update",
    "kanban::overview::get",
    "kanban::project::agents",
    "kanban::project::archive",
    "kanban::project::create",
    "kanban::project::restore",
    "kanban::project::update",
    "kanban::question::list",
    "kanban::question::record",
    "kanban::release::create",
    "kanban::release::delete",
    "kanban::release::reopen",
    "kanban::release::ship",
    "kanban::release::update",
    "kanban::sessions::links",
    "kanban::ticket::create",
    "kanban::ticket::criterion",
    "kanban::ticket::delete",
    "kanban::ticket::get",
    "kanban::ticket::links",
    "kanban::ticket::list",
    "kanban::ticket::move",
    "kanban::ticket::plan",
    "kanban::ticket::restore",
    "kanban::ticket::update",
];

#[tokio::test]
async fn every_function_carries_exactly_its_mark() {
    let registered: Arc<Mutex<BTreeMap<String, Value>>> = Arc::default();
    let log = registered.clone();
    let engine = fake_engine::start(move |message| match message["type"].as_str() {
        Some("registerfunction") => {
            log.lock().unwrap().insert(
                message["id"].as_str().unwrap().to_string(),
                message["metadata"]["needs_human"].clone(),
            );
            Vec::new()
        }
        Some("invokefunction") if message["invocation_id"].is_string() => {
            vec![json!({ "type": "invocationresult",
                "invocation_id": message["invocation_id"],
                "function_id": message["function_id"], "result": null })]
        }
        _ => Vec::new(),
    })
    .await;
    let iii = Arc::new(register_worker(&engine.url, InitOptions::default()));
    let config = Arc::new(RwLock::new(KanbanConfig::default()));
    register_functions(&Arc::new(Ctx {
        iii: iii.clone(),
        store: BoardStore::new(config.clone()),
        config,
        dispatch: Default::default(),
        working: Default::default(),
    }));
    // Sent after the registrations, so its answer means all of them arrived.
    iii.call(CallRequest {
        function_id: "test::registered".into(),
        payload: Value::Null,
        action: None,
        timeout_ms: Some(10_000),
    })
    .await
    .unwrap();

    let expected: BTreeMap<String, Value> = [
        (NEEDS_HUMAN, json!(true)),
        (NEEDS_NO_HUMAN, json!(false)),
        (NOT_MARKED, Value::Null),
    ]
    .into_iter()
    .flat_map(|(ids, mark)| ids.iter().map(move |id| (id.to_string(), mark.clone())))
    .collect();
    assert_eq!(*registered.lock().unwrap(), expected);
    iii.shutdown_async().await;
}
