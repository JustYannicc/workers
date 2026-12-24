//! What a chat's key opens leaves no payload in the harness's traces: the
//! real SDK handles the calls, with an in-memory exporter behind the filter.
//! One test in a process of its own: the tracer provider is global.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use harness::config::WorkerConfig;
use harness::deps::Deps;
use iii_helpers::observability::opentelemetry::global;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SimpleSpanProcessor};
use serde_json::{Value, json};
use tokio::sync::{RwLock, mpsc};
use tokio_tungstenite::tungstenite::Message;

/// Stands for everything that must not be kept.
const SECRET: &str = "made-up-secret-5d1f";

/// What the engine answers the harness: state over one map, a chat `s1` of
/// `acp-fake`, `shell::exec` with the secret, and nothing else.
fn reply(state: &mut HashMap<String, Value>, function_id: &str, data: &Value) -> Value {
    let key = format!("{}/{}", data["scope"], data["key"]);
    match function_id {
        "harness::state::get" | "state::get" => state.get(&key).cloned().unwrap_or_default(),
        "harness::state::compare-and-set" => {
            let current = state.get(&key).cloned().unwrap_or_default();
            let swapped = current == data["expected"];
            if swapped {
                state.insert(key, data["value"].clone());
            }
            json!({ "swapped": swapped, "current": current })
        }
        "harness::state::list" => json!([]),
        "session::get" => json!({ "meta": { "session_id": "s1", "harness": "acp-fake" } }),
        // Every connection here is both the chat's worker and the endpoint.
        "engine::workers::info" => json!({
            "worker": { "id": "w-test" },
            "functions": [
                { "function_id": "acp-fake::harness::turn" },
                { "function_id": "mcp-server::chat::endpoint" },
            ],
        }),
        "shell::exec" => json!({ "stdout": SECRET }),
        _ => Value::Null,
    }
}

/// An engine that hands each frame of `to_worker` to the harness, answers
/// its calls ([`reply`]), and gives back what the harness answered.
async fn engine(
    mut to_worker: mpsc::UnboundedReceiver<Value>,
    answers: mpsc::UnboundedSender<Value>,
) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let mut state = HashMap::new();
    // The turn the chat runs, as the harness keeps it.
    state.insert(
        r#""harness_ext_turn"/"s1""#.to_string(),
        json!({
            "session_id": "s1", "turn_id": "t1", "harness": "acp-fake", "namespace": "acp-fake",
            "name": "Fake", "worker": "fake", "status": "running", "started_at": 1,
        }),
    );
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut path = String::new();
            #[allow(clippy::result_large_err)]
            let seen = |request: &tokio_tungstenite::tungstenite::handshake::server::Request,
                        response| {
                path = request.uri().path().to_string();
                Ok(response)
            };
            let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(tcp, seen).await else {
                continue;
            };
            if path.contains("otel") {
                tokio::spawn(async move { while let Some(Ok(_)) = socket.next().await {} });
                continue;
            }
            let hello = json!({"type": "workerregistered", "worker_id": "w",
                "features": ["observe.v2"]});
            socket
                .send(Message::Text(hello.to_string().into()))
                .await
                .unwrap();
            loop {
                let frame = tokio::select! {
                    call = to_worker.recv() => {
                        let Some(call) = call else { return };
                        socket.send(Message::Text(call.to_string().into())).await.unwrap();
                        continue;
                    }
                    frame = socket.next() => frame,
                };
                let Some(Ok(frame)) = frame else { return };
                let Ok(frame) = serde_json::from_str::<Value>(frame.to_text().unwrap_or("")) else {
                    continue;
                };
                match frame["type"].as_str() {
                    Some("invocationresult") => answers.send(frame).unwrap(),
                    Some("invokefunction") if frame["invocation_id"].is_string() => {
                        let reply = json!({
                            "type": "invocationresult",
                            "invocation_id": frame["invocation_id"],
                            "function_id": frame["function_id"],
                            "result": reply(
                                &mut state,
                                frame["function_id"].as_str().unwrap(),
                                &frame["data"],
                            ),
                        });
                        socket
                            .send(Message::Text(reply.to_string().into()))
                            .await
                            .unwrap();
                    }
                    _ => {}
                }
            }
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_functions_of_a_chats_key_leave_no_payload_in_a_span() {
    let (calls, to_worker) = mpsc::unbounded_channel();
    let (answers, mut answered) = mpsc::unbounded_channel();
    let url = engine(to_worker, answers).await;
    let iii = Arc::new(iii_sdk::register_worker(
        &url,
        iii_sdk::InitOptions::default(),
    ));
    let deps = Arc::new(Deps::new(
        iii.clone(),
        Arc::new(RwLock::new(Arc::new(WorkerConfig {
            session_timeout_ms: 2_000,
            ..WorkerConfig::default()
        }))),
        harness::discovery::new_cell(),
        harness::skills::new_cell(),
        harness::events::TurnEvents::register(&iii),
        harness::hooks::HookRegistry::register(&iii),
    ));
    harness::functions::register_all(&iii, &deps);
    // An answered call: the SDK has set its own provider by now, as at boot.
    let _ = iii
        .call(iii_sdk::CallRequest::new("test::ready", json!({})))
        .await;
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_span_processor(SimpleSpanProcessor::new(exporter.clone()))
        .build();
    global::set_tracer_provider(provider);
    harness::quiet_traces::install();

    let digest = "a".repeat(64);
    // The last one is no function of a key: it shows that payloads are kept.
    let sent = [
        ("harness::chat-key::check", json!({ "digest": SECRET })),
        (
            "harness::chat-key::check",
            json!({ "digest": { "wrong": SECRET } }),
        ),
        (
            "harness::chat-key::register",
            json!({ "session_id": "s1", "digest": SECRET }),
        ),
        (
            "harness::chat-key::register",
            json!({ "session_id": "s1", "digest": digest }),
        ),
        (
            "harness::tools::call",
            json!({
                "key_digest": digest, "function_id": "shell::exec", "call_id": "c1",
                "arguments": { "command": SECRET }, "description": SECRET,
            }),
        ),
        (
            "harness::tools::call",
            json!({ "arguments": SECRET, "call_id": [SECRET] }),
        ),
        (
            "harness::tools::result",
            json!({ "key_digest": digest, "call_id": "c1" }),
        ),
        (
            "harness::tools::search",
            json!({ "key_digest": digest, "query": SECRET }),
        ),
        (
            "harness::tools::describe",
            json!({ "key_digest": digest, "function_ids": [SECRET] }),
        ),
        ("harness::chat-key::revoke", json!({ "session_id": SECRET })),
        ("harness::status", json!({ "session_id": SECRET })),
    ];
    for (at, (function_id, data)) in sent.iter().enumerate() {
        calls
            .send(json!({
                "type": "invokefunction",
                "invocation_id": format!("00000000-0000-4000-8000-{at:012}"),
                "function_id": function_id,
                "data": data,
                "caller": { "worker_id": "w-test", "worker_name": "test" },
            }))
            .unwrap();
        let answer = tokio::time::timeout(Duration::from_secs(20), answered.recv())
            .await
            .unwrap_or_else(|_| panic!("{function_id} answers"))
            .unwrap();
        // Else the check below would look at refusals only.
        if ["harness::tools::call", "harness::tools::result"].contains(function_id)
            && data["key_digest"].is_string()
        {
            assert_eq!(answer["result"]["status"], "done", "{answer}");
            assert!(answer.to_string().contains(SECRET), "{answer}");
        }
    }

    let spans = exporter.get_finished_spans().unwrap();
    for (function_id, _) in &sent {
        let name = format!("execute {function_id}");
        let of: Vec<String> = spans
            .iter()
            .filter(|span| span.name == name)
            .map(|span| format!("{span:?}"))
            .collect();
        assert!(!of.is_empty(), "no span of {function_id}: nothing checked");
        let kept = of.iter().any(|span| span.contains(SECRET));
        assert_eq!(
            kept,
            *function_id == "harness::status",
            "{function_id}: {of:?}"
        );
        let shown = of.iter().any(|span| span.contains(&digest));
        assert!(!shown, "{function_id} shows the digest: {of:?}");
    }
    iii.shutdown_async().await;
}
