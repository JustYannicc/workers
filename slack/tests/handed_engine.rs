//! A file that was handed on, through a real engine: the worker is its own process,
//! started with `--files-from`, storage is another worker, and who calls and for which
//! chat is what the engine says. Slack is a local stand-in. Without an engine the test
//! skips (`support/engine.rs`).

mod support;

use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient, RegisterFunction, register_worker};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::time::sleep;

use slack::WorkerConfig;
use slack::functions::files::UPLOAD_ID;
use support::engine::{Engine, call, engine_or_skip, named};
use support::standin::{self, Response, StandIn};

const PLAN: &[u8] = b"%PDF-1.7 the plan";

fn hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The worker's process, for as long as the test runs.
struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn slack() -> StandIn {
    standin::start(|request| {
        let host = request.header("host").unwrap_or_default();
        Response::json(match request.path.trim_start_matches("/api/") {
            "auth.test" => json!({ "ok": true, "team": "Acme", "team_id": "T1", "user": "ada",
                "user_id": "U0" }),
            "conversations.info" => json!({ "ok": true, "channel": { "id": "C1",
                "name": "general", "is_channel": true, "is_private": false } }),
            "files.getUploadURLExternal" => json!({ "ok": true, "file_id": "F1",
                "upload_url": format!("http://{host}/upload") }),
            _ => json!({ "ok": true }),
        })
    })
    .await
}

/// Storage with one file, of the chat `s-1`. It counts what is deleted.
fn storage(engine: &Engine, deleted: &Arc<Mutex<usize>>) -> IIIClient {
    let storage = register_worker(&engine.url, named("storage"));
    let note = json!({ "v": 1, "chat": hex(b"s-1"), "filename": "plan.pdf", "mime": "x/y",
        "size": PLAN.len(), "sha256": hex(PLAN), "source": "screenshot",
        "page": "example.com/pricing", "at": "2026-12-26T13:05:09.120Z" });
    let head = json!({ "metadata": { "outgoing": URL_SAFE_NO_PAD.encode(note.to_string()) } });
    let body = json!({ "body_base64": STANDARD.encode(PLAN) });
    let deleted = deleted.clone();
    storage.register_function(
        "storage::headObject",
        RegisterFunction::new(move |_: Value| Ok::<_, Error>(head.clone())),
    );
    storage.register_function(
        "storage::getObject",
        RegisterFunction::new(move |_: Value| Ok::<_, Error>(body.clone())),
    );
    storage.register_function(
        "storage::deleteObject",
        RegisterFunction::new(move |_: Value| {
            *deleted.lock().unwrap() += 1;
            Ok::<_, Error>(json!({ "deleted": true }))
        }),
    );
    storage
}

async fn worker_on(engine: &Engine, caller: &IIIClient, slack: &StandIn) -> Worker {
    let seed = json!({
        "id": "slack",
        "name": "Slack",
        "description": "Slack test config",
        "schema": WorkerConfig::json_schema(),
        "initial_value": { "user_token": "xoxp-ada", "api_base_url": format!("{}/api", slack.origin) },
    });
    let seeded = call(caller, "configuration::ensure", seed).await;
    seeded.expect("seed the configuration");
    let mut worker = Command::new(env!("CARGO_BIN_EXE_slack"));
    for token in [
        "SLACK_BOT_TOKEN",
        "SLACK_USER_TOKEN",
        "SLACK_APP_TOKEN",
        "SLACK_SIGNING_SECRET",
    ] {
        worker.env_remove(token);
    }
    let worker = worker
        .args(["--only-described", "--files-from", "outgoing", "--url"])
        .arg(&engine.url)
        .env(slack::config::ALLOW_LOOPBACK_ENV, "1")
        .env("III_TELEMETRY_ENABLED", "false")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the worker");
    let mut worker = Worker(worker);
    let deadline = Instant::now() + Duration::from_secs(15);
    for id in [
        format!("{UPLOAD_ID}::describe"),
        "storage::deleteObject".into(),
    ] {
        let about = json!({ "function_id": id });
        while call(caller, "engine::functions::info", about.clone())
            .await
            .is_err()
        {
            let ended = worker.0.try_wait().expect("the worker's state");
            assert!(ended.is_none(), "the worker ended: {ended:?}");
            assert!(Instant::now() < deadline, "{id} isn't there");
            sleep(Duration::from_millis(100)).await;
        }
    }
    worker
}

/// A call of the upload, made by `by` for the chat `session`.
async fn send(by: &IIIClient, upload: &Value, session: Option<&str>) -> Result<Value, String> {
    let request = CallRequest {
        function_id: UPLOAD_ID.into(),
        payload: upload.clone(),
        action: None,
        timeout_ms: Some(10_000),
    };
    let metadata = session.map(|session| json!({ "__harness_session": session }));
    let sent = by
        .call(request.metadata(metadata.unwrap_or(Value::Null)))
        .await;
    sent.map_err(|error| error.to_string())
}

#[tokio::test]
async fn the_engine_says_which_chat_sends_a_file() {
    let Some(engine) = engine_or_skip().await else {
        return;
    };
    let standin = slack().await;
    let deleted = Arc::default();
    let storage = storage(&engine, &deleted);
    let harness = register_worker(&engine.url, named("harness"));
    let other = register_worker(&engine.url, named("other-worker"));
    let gate = register_worker(&engine.url, named(slack::said::GATE));
    let _worker = worker_on(&engine, &harness, &standin).await;

    let file = json!({ "key": format!("chats/{}/0b9f7f0e-3f0c-4a55-9d3e-1c1d2f3a4b5c", hex(b"s-1")),
        "sha256": hex(PLAN), "size": PLAN.len() });
    let upload = json!({ "filename": "plan.pdf", "file": file, "channel_id": "C1" });
    let describer = format!("{UPLOAD_ID}::describe");
    let said = call(&gate, &describer, json!({ "arguments": upload })).await;
    let line = said.unwrap()["summary"].as_str().unwrap().to_string();
    let file = r#"the file "plan.pdf" (a PDF, 17 bytes, a picture of "example.com/pricing", 2026-12-26 13:05 UTC, not shown here)"#;
    assert!(line.contains(file), "{line}");
    for refused in [
        send(&harness, &upload, Some("s-2")).await,
        send(&harness, &upload, None).await,
        send(&other, &upload, Some("s-1")).await,
    ] {
        let error = refused.unwrap_err();
        assert!(error.contains("belongs to another chat"), "{error}");
    }
    let is_upload = |request: &standin::Request| request.path == "/upload";
    assert!(!standin.requests().iter().any(is_upload));
    assert_eq!(*deleted.lock().unwrap(), 0);

    send(&harness, &upload, Some("s-1")).await.unwrap();
    let requests = standin.requests();
    let sent = requests.iter().find(|request| is_upload(request)).unwrap();
    assert!(sent.body.windows(PLAN.len()).any(|part| part == PLAN));
    assert_eq!(*deleted.lock().unwrap(), 1);
    for client in [&harness, &other, &gate, &storage] {
        client.shutdown_async().await;
    }
}
