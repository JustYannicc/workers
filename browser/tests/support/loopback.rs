//! A loopback engine for the real `browser` binary: a test says for whom each
//! call is made, which no client of a real engine can, and no engine of this
//! machine is touched.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use browser::chromium::{self, SearchEnv};
use browser::config::WorkerConfig;
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

type FromTest = tokio::sync::Mutex<mpsc::UnboundedReceiver<Value>>;

/// Longest wait for one answer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(60);

pub struct Engine {
    port: u16,
    to_worker: mpsc::UnboundedSender<Value>,
    answers: Mutex<HashMap<String, Value>>,
    pub registered: Mutex<Vec<String>>,
    /// The functions the worker called.
    pub asked: Mutex<Vec<String>>,
    calls: Mutex<u64>,
    /// The worker's configuration, as it registered it.
    config: Mutex<Value>,
    /// The worker's telemetry, as it sent it.
    pub telemetry: Mutex<Vec<u8>>,
}

/// The worker, ended with the test however that ends, and its Chromium with it.
pub struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        // SAFETY: plain libc call on the pid of a child this test spawned.
        unsafe {
            libc::kill(self.0.id() as i32, libc::SIGTERM);
        }
        for _ in 0..50 {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Engine {
    pub async fn start() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (to_worker, from_test) = mpsc::unbounded_channel();
        let engine = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            to_worker,
            answers: Mutex::default(),
            registered: Mutex::default(),
            asked: Mutex::default(),
            calls: Mutex::new(0),
            config: Mutex::default(),
            telemetry: Mutex::default(),
        });
        let serving = engine.clone();
        let from_test = Arc::new(tokio::sync::Mutex::new(from_test));
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(serving.clone().serve(tcp, from_test.clone()));
            }
        });
        engine
    }

    async fn serve(self: Arc<Self>, tcp: TcpStream, from_test: Arc<FromTest>) {
        let mut telemetry = false;
        #[allow(clippy::result_large_err)]
        let seen = |request: &Request, response: Response| {
            telemetry = request.uri().path().starts_with("/otel");
            Ok(response)
        };
        let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(tcp, seen).await else {
            return;
        };
        if telemetry {
            while let Some(Ok(message)) = ws.next().await {
                self.telemetry.lock().unwrap().extend(message.into_data());
            }
            return;
        }
        // One connection of the bus at a time; the next one goes on with it.
        let mut from_test = from_test.lock().await;
        let hello = json!({
            "type": "workerregistered",
            "worker_id": "browser-test",
            "features": ["observe.v1", "observe.v2"],
        });
        let _ = ws.send(Message::Text(hello.to_string().into())).await;
        loop {
            let inbound = tokio::select! {
                outbound = from_test.recv() => {
                    let Some(outbound) = outbound else { return };
                    let _ = ws.send(Message::Text(outbound.to_string().into())).await;
                    continue;
                }
                inbound = ws.next() => inbound,
            };
            let Some(Ok(message)) = inbound else { return };
            let frame: Value = match &message {
                Message::Text(text) => serde_json::from_str(text).unwrap_or_default(),
                Message::Binary(bytes) => serde_json::from_slice(bytes).unwrap_or_default(),
                _ => continue,
            };
            let said = |field: &str| frame[field].as_str().unwrap_or_default().to_string();
            match frame["type"].as_str() {
                Some("registerfunction") => self.registered.lock().unwrap().push(said("id")),
                Some("invocationresult") => {
                    let id = said("invocation_id");
                    self.answers.lock().unwrap().insert(id, frame);
                }
                Some("invokefunction") => {
                    let function_id = said("function_id");
                    self.asked.lock().unwrap().push(function_id.clone());
                    // The judge thinks for as long as a test lets it.
                    if !frame["invocation_id"].is_string() || function_id.starts_with("judge::") {
                        continue;
                    }
                    let result = match function_id.as_str() {
                        "configuration::ensure" => {
                            let first = frame["data"]["initial_value"].clone();
                            *self.config.lock().unwrap() = first;
                            json!({})
                        }
                        "configuration::get" => {
                            json!({ "value": *self.config.lock().unwrap() })
                        }
                        _ => json!({}),
                    };
                    let answer = json!({
                        "type": "invocationresult",
                        "invocation_id": frame["invocation_id"],
                        "function_id": function_id,
                        "result": result,
                    });
                    let _ = ws.send(Message::Text(answer.to_string().into())).await;
                }
                _ => {}
            }
        }
    }

    /// The real worker on this engine, everything it keeps under `folder`, with
    /// `config` (YAML under `browser:`) for what differs from the defaults. No
    /// Chromium on this machine is a failure: a test that didn't look at a page
    /// proved nothing.
    pub async fn worker(&self, folder: &Path, config: &str) -> Worker {
        std::fs::create_dir_all(folder).unwrap();
        let seed = folder.join("seed.yaml");
        std::fs::write(&seed, format!("browser:\n  headless: true\n{config}")).unwrap();
        let found = SearchEnv::current(&WorkerConfig::default());
        assert!(found.resolve().is_some(), "this test needs a Chromium");
        let log = std::fs::File::create(folder.join("worker.log")).unwrap();
        let worker = Command::new(env!("CARGO_BIN_EXE_browser"))
            .args(["--url", &format!("ws://127.0.0.1:{}", self.port)])
            .arg("--config")
            .arg(&seed)
            .env("RUST_LOG", "debug")
            // Asked to keep payloads: a test looks for them.
            .env("III_DISABLE_TRACE_PAYLOADS", "0")
            .env("III_COMPOSE_DIR", folder)
            .env("HOME", folder)
            .env(chromium::CACHE_DIR_ENV, chromium::cache_root())
            .envs(
                found
                    .playwright_dir
                    .map(|dir| ("PLAYWRIGHT_BROWSERS_PATH", dir)),
            )
            .envs(found.puppeteer_dir.map(|dir| ("PUPPETEER_CACHE_DIR", dir)))
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .expect("start the worker");
        let worker = Worker(worker);
        // The last thing the worker registers.
        self.until("the worker is ready", || {
            let registered = self.registered.lock().unwrap();
            registered.iter().any(|id| id == "browser::native-ui")
        })
        .await;
        worker
    }

    pub async fn until(&self, what: &str, check: impl Fn() -> bool) {
        let begun = tokio::time::Instant::now();
        while !check() {
            assert!(begun.elapsed() < ANSWERS_WITHIN, "waited in vain: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Calls the worker for whom `who` says (the call's `baggage`, its
    /// `metadata`): its answer, or the message it was refused with.
    pub async fn call(&self, who: &Value, function_id: &str, data: Value) -> Result<Value, String> {
        let id = {
            let mut calls = self.calls.lock().unwrap();
            *calls += 1;
            format!("00000000-0000-4000-8000-{:012}", *calls)
        };
        let mut call = json!({
            "type": "invokefunction",
            "invocation_id": id,
            "function_id": function_id,
            "data": data,
        });
        let more = who.as_object().expect("an object").clone();
        call.as_object_mut().unwrap().extend(more);
        self.to_worker.send(call).unwrap();
        self.until(function_id, || {
            self.answers.lock().unwrap().contains_key(&id)
        })
        .await;
        let answer = self.answers.lock().unwrap().remove(&id).unwrap();
        match answer["error"]["message"].as_str() {
            Some(refused) => Err(refused.to_string()),
            None => Ok(answer["result"].clone()),
        }
    }
}
