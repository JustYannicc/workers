#![cfg(feature = "test-fixtures")]
//! iii's functions as MCP tools for the fake ACP agent: the server its
//! session is opened with, the chat's key, and what the agent is told.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use acp_client::chat_tools::Note;
use acp_client::handoff::Omitted;
use acp_client::runtime::RunTimings;
use acp_client::turn::{
    NOTE_HEAD, NOTE_TAIL, NOTE_TAIL_BEFORE_CONTEXT, iii_cli_note, iii_cli_system_prompt,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::{Started, boot_with, eventually, fast_run, path_folder};

const ENGINE: Option<&str> = Some("ws://127.0.0.1:49999");
const URL: &str = "http://127.0.0.1:49210/mcp";
const ENDPOINT: &str = "mcp-server::chat::endpoint";
const REGISTER: &str = "harness::chat-key::register";
const REVOKE: &str = "harness::chat-key::revoke";

/// An agent that takes HTTP servers, with `extra` over the rest of its script.
fn script(extra: Value) -> Value {
    let said =
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "ok"}});
    let mut script = json!({"mcp_http": true, "prompts": [{"updates": [said]}]});
    for (key, value) in extra.as_object().unwrap() {
        script[key] = value.clone();
    }
    script
}

/// The endpoint is there and the harness takes keys. `iii` is on the agent's
/// PATH, so without the tools it gets the note on the shell; the folder it is
/// in goes with the second value.
async fn started(extra: Value, top: Value) -> (Started, tempfile::TempDir) {
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}});
    let run = RunTimings {
        idle: Some(Duration::from_millis(1500)),
        ..fast_run()
    };
    let s = boot_with(script(extra), entry, top, run, ENGINE).await;
    s.host.answer(ENDPOINT, json!({"url": URL}));
    s.host.answer(REGISTER, json!({"ok": true}));
    (s, path)
}

async fn turn(s: &Started, turn: &str) -> Value {
    s.turn("s1", turn, json!({})).await.unwrap();
    s.completed("s1", turn).await
}

async fn idle_stopped(s: &Started) {
    eventually("the idle stop", || async {
        s.manager.list().await.agents[0].live_sessions == 0
    })
    .await;
}

fn logged(s: &Started, method: &str) -> Vec<Value> {
    let frames = s.log().into_iter().filter(|f| f["method"] == method);
    frames.map(|f| f["params"].clone()).collect()
}

fn sent(s: &Started, function: &str) -> Vec<Value> {
    let calls = s.host.calls().into_iter().filter(|(f, _)| f == function);
    calls.map(|(_, payload)| payload).collect()
}

/// The key in the only server of `params`.
fn key(params: &Value) -> String {
    let bearer = params["mcpServers"][0]["headers"][0]["value"].as_str();
    bearer.unwrap().strip_prefix("Bearer ").unwrap().to_string()
}

fn digest(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

fn idle() -> Duration {
    fast_run().turn_idle.unwrap()
}

#[tokio::test]
async fn the_agent_session_is_opened_with_the_tools_and_a_key_of_its_own() {
    let (s, _path) = started(json!({}), json!({})).await;
    assert_eq!(turn(&s, "t1").await["status"], "completed");
    let new = &logged(&s, "session/new")[0];
    let first = key(new);
    assert_eq!(
        new["mcpServers"],
        json!([{"type": "http", "name": "iii-chat", "url": URL,
            "headers": [{"name": "Authorization", "value": format!("Bearer {first}")}]}])
    );
    let note = json!({"type": "text", "text": told("s1", true).first()});
    assert_eq!(logged(&s, "session/prompt")[0]["prompt"][0], note);

    // The process is still up: the same key.
    turn(&s, "t2").await;
    assert_eq!(
        sent(&s, REGISTER),
        [json!({"session_id": "s1", "digest": digest(&first)})]
    );

    // Reopened in a new process: a new one.
    idle_stopped(&s).await;
    turn(&s, "t3").await;
    let second = key(&logged(&s, "session/resume")[0]);
    assert_ne!(first, second);
    assert_eq!(sent(&s, REGISTER)[1]["digest"], digest(&second));
    assert!(sent(&s, REVOKE).is_empty());

    // Nothing else has it: no call, no argument, no environment.
    let calls = format!("{:?}{:?}", s.host.calls(), s.agent.envs());
    assert!(!calls.contains("iii_chat_"), "{calls}");
}

/// What an agent with the tools is told; its shell has `iii` when `shell`.
fn told(id: &str, shell: bool) -> Note<'_> {
    Note {
        session_id: id,
        turn_idle: idle(),
        shell,
    }
}

fn servers(s: &Started, method: &str) -> Vec<usize> {
    let count = |params: &Value| params["mcpServers"].as_array().unwrap().len();
    logged(s, method).iter().map(count).collect()
}

// Prevents: a chat that cannot start because its agent refuses iii's server.
#[tokio::test]
async fn an_agent_that_refuses_the_server_starts_without_it() {
    let (s, _path) = started(json!({}), json!({})).await;
    let refused = json!({"error": {"code": -32602, "message": "no such transport"}});
    let opened = json!({"result": {"sessionId": "fake-9"}});
    let answers = json!({"answers": {"session/new": [refused, opened]}});
    s.agent.rewrite(script(answers));
    assert_eq!(turn(&s, "t1").await["status"], "completed");
    assert_eq!(servers(&s, "session/new"), [1, 0]);
    assert_eq!(sent(&s, REVOKE), [json!({"session_id": "s1"})]);
    let note = json!({"type": "text", "text": iii_cli_note(idle())});
    assert_eq!(logged(&s, "session/prompt")[0]["prompt"][0], note);
}

// Prevents: a conversation the agent forgets because it refuses iii's server.
#[tokio::test]
async fn an_agent_that_refuses_the_server_keeps_its_session() {
    let (s, _path) = started(json!({"system_prompt": true}), json!({})).await;
    turn(&s, "t1").await;
    idle_stopped(&s).await;
    let refused = json!({"error": {"code": -32602, "message": "no such transport"}});
    let answers = json!({"session/resume": [refused, {"result": {}}]});
    s.agent
        .rewrite(script(json!({"system_prompt": true, "answers": answers})));
    assert_eq!(turn(&s, "t2").await["status"], "completed");
    assert_eq!(servers(&s, "session/resume"), [1, 0]);
    assert_eq!(logged(&s, "session/new").len(), 1);
    let resumed = &logged(&s, "session/resume")[1];
    assert_eq!(resumed["systemPrompt"], iii_cli_system_prompt(idle()));
    assert_eq!(sent(&s, REVOKE), [json!({"session_id": "s1"})]);
}

// Prevents: a slow agent waited for twice, or asked to load a session it is
// still loading, whose earlier messages would then be written again.
#[tokio::test]
async fn an_agent_that_is_slow_is_not_asked_again() {
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}});
    let run = RunTimings {
        idle: Some(Duration::from_millis(1500)),
        rpc: Duration::from_secs(2),
        resume: Duration::from_secs(1),
        ..fast_run()
    };
    let s = boot_with(script(json!({})), entry, json!({}), run, ENGINE).await;
    s.host.answer(ENDPOINT, json!({"url": URL}));
    s.host.answer(REGISTER, json!({"ok": true}));
    turn(&s, "t1").await;
    idle_stopped(&s).await;
    s.agent.rewrite(script(
        json!({"answers": {"session/resume": {"hang": true}}}),
    ));
    assert_eq!(turn(&s, "t2").await["status"], "completed");
    assert_eq!(servers(&s, "session/resume"), [1]);
    assert_eq!(servers(&s, "session/new"), [1, 1]);
    idle_stopped(&s).await;

    s.agent.rewrite(script(json!({"answers": {
        "session/resume": {"error": {"code": -32603, "message": "no such session"}},
        "session/new": {"hang": true},
    }})));
    assert_eq!(turn(&s, "t3").await["status"], "failed");
    assert_eq!(servers(&s, "session/new"), [1, 1, 1]);
}

// Prevents: what the agent replays for the second try written into the chat.
#[tokio::test]
async fn a_load_tried_again_writes_no_earlier_message() {
    let (s, _path) = started(json!({}), json!({})).await;
    turn(&s, "t1").await;
    idle_stopped(&s).await;
    let caps = json!({"loadSession": true, "mcpCapabilities": {"http": true}});
    let old = json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "an old reply"}});
    s.agent.rewrite(script(json!({
        "answers": {
            "initialize": {"result": {"protocolVersion": 1, "agentCapabilities": caps}},
            "session/load": [
                {"error": {"code": -32602, "message": "no such transport"}},
                {"result": {}},
            ],
        },
        "before": {"session/load": [old]},
    })));
    assert_eq!(turn(&s, "t2").await["status"], "completed");
    assert_eq!(servers(&s, "session/load"), [1, 0]);
    let written = serde_json::to_string(&s.host.transcript("s1")).unwrap();
    assert!(!written.contains("an old reply"), "{written}");
}

// Prevents: a new agent session without the tools because the old one was
// gone, whatever it was opened with.
#[tokio::test]
async fn a_session_that_is_gone_is_followed_by_one_with_the_tools() {
    let (s, _path) = started(json!({}), json!({})).await;
    turn(&s, "t1").await;
    idle_stopped(&s).await;
    let gone = json!({"error": {"code": -32603, "message": "no such session"}});
    s.agent
        .rewrite(script(json!({"answers": {"session/resume": gone}})));
    assert_eq!(turn(&s, "t2").await["status"], "completed");
    assert_eq!(servers(&s, "session/resume"), [1, 0]);
    assert_eq!(servers(&s, "session/new"), [1, 1]);
    assert!(sent(&s, REVOKE).is_empty());
    let new = &logged(&s, "session/new")[1];
    assert_eq!(sent(&s, REGISTER)[1]["digest"], digest(&key(new)));
}

// Prevents: a switch to another harness that waits for itself: the harness
// holds the chat's lock while it waits for the release, and ends the key.
#[tokio::test]
async fn a_release_leaves_the_key_to_the_harness() {
    let (s, _path) = started(json!({}), json!({})).await;
    turn(&s, "t1").await;
    idle_stopped(&s).await;
    let payload = json!({"session_id": "s1"});
    let released = s.host.invoke("acp-fake::harness::release", payload);
    assert_eq!(released.await.unwrap()["status"], "released");
    assert!(sent(&s, REVOKE).is_empty());
}

// Prevents: an engine address with a secret in it, which no agent is told,
// taking the tools away.
#[tokio::test]
async fn an_address_that_is_not_told_leaves_the_tools() {
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}});
    let s = boot_with(script(json!({})), entry, json!({}), fast_run(), None).await;
    s.host.answer(ENDPOINT, json!({"url": URL}));
    s.host.answer(REGISTER, json!({"ok": true}));
    turn(&s, "t1").await;
    assert_eq!(servers(&s, "session/new"), [1]);
    let text = told("s1", false).first();
    assert!(!text.contains("iii call") && !text.contains("iii observe"));
    let prompt = &logged(&s, "session/prompt")[0]["prompt"];
    assert_eq!(prompt[0], json!({"type": "text", "text": text}));
}

#[tokio::test]
async fn acp_version_2_gets_the_same_server() {
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}, "protocol": 2});
    let script = json!({"mcp_http": true, "system_prompt": true, "protocol": 2});
    let s = boot_with(script, entry, json!({}), fast_run(), ENGINE).await;
    s.host.answer(ENDPOINT, json!({"url": URL}));
    s.host.answer(REGISTER, json!({"ok": true}));
    assert_eq!(turn(&s, "t1").await["status"], "completed");
    assert_eq!(logged(&s, "initialize")[0]["protocolVersion"], 2);
    let new = &logged(&s, "session/new")[0];
    assert_eq!(new["mcpServers"][0]["type"], "http");
    assert_eq!(sent(&s, REGISTER)[0]["digest"], digest(&key(new)));
    assert_eq!(new["systemPrompt"], told("s1", true).system_prompt());
}

#[tokio::test]
async fn an_agent_that_takes_no_http_servers_starts_without() {
    let (s, _path) = started(json!({"mcp_http": false}), json!({})).await;
    assert_eq!(turn(&s, "t1").await["status"], "completed");
    assert_eq!(logged(&s, "session/new")[0]["mcpServers"], json!([]));
    assert!(sent(&s, ENDPOINT).is_empty());
    let note = json!({"type": "text", "text": iii_cli_note(idle())});
    assert_eq!(logged(&s, "session/prompt")[0]["prompt"][0], note);
}

#[tokio::test]
async fn an_endpoint_that_is_missing_or_refuses_changes_nothing() {
    let missing = || Err("function_not_found".to_string());
    for refuses in [ENDPOINT, REGISTER] {
        let (s, _path) = started(json!({}), json!({})).await;
        s.host.answer_with(refuses, move |_| missing());
        assert_eq!(turn(&s, "t1").await["status"], "completed", "{refuses}");
        assert_eq!(logged(&s, "session/new")[0]["mcpServers"], json!([]));
        let note = json!({"type": "text", "text": iii_cli_note(idle())});
        assert_eq!(logged(&s, "session/prompt")[0]["prompt"][0], note);
    }
}

#[tokio::test]
async fn iii_cli_off_gives_no_tools() {
    let (s, _path) = started(json!({}), json!({"iii_cli": false})).await;
    turn(&s, "t1").await;
    assert_eq!(logged(&s, "session/new")[0]["mcpServers"], json!([]));
    assert!(sent(&s, ENDPOINT).is_empty());
}

// Prevents: an agent told to use tools its reopened session has not.
#[tokio::test]
async fn a_system_prompt_follows_what_the_session_has() {
    let (s, _path) = started(json!({"system_prompt": true}), json!({})).await;
    turn(&s, "t1").await;
    let with = told("s1", true).system_prompt();
    assert_eq!(logged(&s, "session/new")[0]["systemPrompt"], with);
    idle_stopped(&s).await;
    s.host
        .answer_with(ENDPOINT, |_| Err("function_not_found".into()));
    turn(&s, "t2").await;
    let resumed = &logged(&s, "session/resume")[0];
    assert_eq!(resumed["systemPrompt"], iii_cli_system_prompt(idle()));
    assert_eq!(resumed["mcpServers"], json!([]));
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// Prevents: the key in the chat, the report or the log when an agent repeats
// what it was given.
#[tokio::test]
async fn an_agent_that_repeats_the_key_shows_it_nowhere() {
    let log = Log::default();
    let to = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || to.clone())
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    let key = format!("iii_chat_{}", "0a".repeat(32));
    let error = json!({"code": -32602, "message": format!("bad header Bearer {key}")});
    let extra = json!({
        "answers": {"session/new": [{"result": {"sessionId": "probe"}}]}, "stderr": [key],
    });
    let (s, _path) = started(extra, json!({})).await;
    s.agent.rewrite(script(
        json!({"answers": {"session/new": {"error": error}}, "stderr": [key]}),
    ));
    let report = turn(&s, "t1").await;
    assert_eq!(report["status"], "failed");
    let reason = report["reason"].as_str().unwrap();
    assert!(reason.contains("bad header Bearer iii_chat_…"), "{reason}");
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let seen = format!("{log}{:?}", s.host.calls());
    assert!(!seen.contains(&key), "{seen}");
}

#[test]
fn the_notes_are_shorter_and_can_be_taken_off_again() {
    let id = "s_0123456789abcdef0123456789abcdef";
    let note = told(id, true).first();
    assert!(
        note.len() * 3 < iii_cli_note(idle()).len() * 2,
        "{}",
        note.len()
    );
    assert!(note.starts_with(NOTE_HEAD) && note.ends_with(NOTE_TAIL));
    let omitted = Omitted {
        count: 7,
        from_entry_id: "e_a".into(),
        to_entry_id: "e_b".into(),
    };
    let before = told(id, true).before_context(Some(&omitted));
    assert!(before.ends_with(NOTE_TAIL_BEFORE_CONTEXT));
    assert!(before.contains("leaves out 7 items") && before.contains("`e_b`"));
    for note in [note, before] {
        let left = acp_client::history::strip_iii(&format!("{note}\nhi"));
        assert_eq!(left, "hi");
        assert!(!note.contains("$III_SESSION_ID"));
    }
}
