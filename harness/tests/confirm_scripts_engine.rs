//! Who can say yes to a project's script, against a real engine
//! (`III_ENGINE_BIN`, or `iii` on PATH; skipped without one): the names the
//! engine puts on real calls are what `harness::projects::confirm-scripts`
//! goes by.

#[path = "support/engine.rs"]
mod engine;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::{isolated_engine, worker_options};
use harness::config::WorkerConfig;
use harness::deps::Deps;
use harness::events::TurnEvents;
use iii_sdk::{CallRequest, IIIClient, RegisterFunction, register_worker};
use serde_json::{Value, json};
use tokio::sync::RwLock;

const CONFIRM: &str = "harness::projects::confirm-scripts";

type Rows = Arc<Mutex<BTreeMap<(String, String), Value>>>;

/// The state worker's part in this, in memory.
fn answer(rows: &Rows, function: &str, data: &Value) -> Value {
    let scope = data["scope"].as_str().unwrap_or_default().to_string();
    let key = data["key"].as_str().unwrap_or_default().to_string();
    let mut rows = rows.lock().unwrap();
    match function {
        "harness::state::compare-and-set" => {
            let at = (scope, key);
            let current = rows.get(&at).cloned().unwrap_or_default();
            let swapped = current == data["expected"];
            if swapped {
                rows.insert(at, data["value"].clone());
            }
            json!({ "swapped": swapped, "current": current })
        }
        "state::claim-namespace" => json!({ "claimed": true }),
        "session::list" => json!({ "sessions": [] }),
        id if id.ends_with("::list") => rows
            .iter()
            .filter(|((of, _), _)| *of == scope)
            .map(|(_, row)| row.clone())
            .collect(),
        _ => rows.get(&(scope, key)).cloned().unwrap_or_default(),
    }
}

async fn connected(url: &str, name: &str) -> IIIClient {
    let client = register_worker(url, worker_options(name));
    let there = client.wait_until_registered(Duration::from_secs(10)).await;
    there.unwrap_or_else(|error| panic!("{name} did not connect: {error}"));
    client
}

async fn call(client: &IIIClient, function: &str, payload: Value) -> Result<Value, String> {
    let request = CallRequest {
        function_id: function.into(),
        payload,
        action: None,
        timeout_ms: Some(10_000),
    };
    client
        .call(request)
        .await
        .map_err(|error| error.to_string())
}

/// [`call`], once `function` is there: a worker that is connected need not have
/// all its functions at the engine yet.
async fn first_call(client: &IIIClient, function: &str, payload: Value) -> Result<Value, String> {
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let answer = call(client, function, payload.clone()).await;
        let missing = |error: &String| error.contains("function_not_found");
        if !answer.as_ref().is_err_and(missing) || tokio::time::Instant::now() > until {
            return answer;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// Prevents: a yes in the person's name from a program or the command line,
// should the engine name its callers in another way than the harness expects.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_engine_tells_a_page_from_a_program_and_the_command_line() {
    let Some(engine) = isolated_engine().await else {
        eprintln!("skipping: iii engine is not available");
        return;
    };
    let rows = Rows::default();
    let state = register_worker(&engine.url, worker_options("state"));
    for id in [
        "state::get",
        "state::list",
        "state::claim-namespace",
        "harness::state::get",
        "harness::state::list",
        "harness::state::compare-and-set",
        "session::list",
    ] {
        let rows = rows.clone();
        let handler = move |data: Value| Ok::<_, iii_sdk::Error>(answer(&rows, id, &data));
        state.register_function(id, RegisterFunction::new(handler));
    }
    let ready = state.wait_until_registered(Duration::from_secs(10)).await;
    ready.expect("the state functions are there");

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("projects.json");
    let iii = Arc::new(register_worker(&engine.url, worker_options("harness")));
    let cfg = WorkerConfig {
        projects_file_path: file.to_string_lossy().into(),
        session_timeout_ms: 5_000,
        ..WorkerConfig::default()
    };
    let deps = Arc::new(Deps::new(
        iii.clone(),
        Arc::new(RwLock::new(Arc::new(cfg))),
        harness::discovery::new_cell(),
        harness::skills::new_cell(),
        TurnEvents::register(&iii),
        harness::hooks::HookRegistry::register(&iii),
    ));
    harness::functions::register_all(&iii, &deps);
    let ready = iii.wait_until_registered(Duration::from_secs(10)).await;
    ready.expect("the harness is there");

    let page = connected(&engine.url, "browser:0a1b2c3d").await;
    let new = json!({ "name": "shop", "color": "teal", "folders": ["/w/shop"],
        "scripts": [{ "id": "setup", "name": "Setup", "command": "make" }] });
    let made = first_call(&page, "harness::projects::create", new).await;
    let made = made.unwrap();
    let yes = json!({ "project_id": made["project"]["id"],
        "scripts": [{ "id": "setup", "command": "make" }] });

    let program = connected(&engine.url, "some-worker").await;
    let refused = first_call(&program, CONFIRM, yes.clone()).await;
    let refused = refused.unwrap_err();
    assert!(refused.contains("person_only"), "{refused}");

    let binary = std::env::var_os("III_ENGINE_BIN").unwrap_or_else(|| "iii".into());
    let typed = tokio::process::Command::new(binary)
        .args(["call", CONFIRM, "--engine", &engine.url, "--json"])
        .arg(yes.to_string())
        .env("III_TELEMETRY_ENABLED", "false")
        .output()
        .await
        .unwrap();
    let said = [typed.stdout, typed.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    assert!(
        !typed.status.success() && said.contains("person_only"),
        "{said}"
    );
    assert!(rows.lock().unwrap().is_empty(), "nobody said yes yet");

    let kept = call(&page, CONFIRM, yes).await.unwrap();
    assert_eq!(kept["project"]["scripts"][0]["confirmed"], true, "{kept}");
    for client in [page, program, state] {
        client.shutdown_async().await;
    }
}
