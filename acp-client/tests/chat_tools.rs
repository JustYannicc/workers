#![cfg(all(feature = "test-fixtures", target_os = "linux"))]
//! iii's functions as MCP tools for the fake ACP agent: the address its session
//! is opened with, which processes get in there, a stop, and what the agent is
//! told.

mod support;

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use acp_client::chat_tools::Note;
use acp_client::runtime::RunTimings;
use acp_client::turn::{iii_cli_note, iii_cli_system_prompt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::{Started, boot_with, eventually, fast_run, path_folder};

const ENGINE: Option<&str> = Some("ws://127.0.0.1:49999");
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

/// The chats' endpoint: answers every request, and keeps the key of each.
fn endpoint() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let keys = Arc::new(Mutex::new(Vec::new()));
    let kept = keys.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut got = Vec::new();
            let mut some = [0u8; 4096];
            while !String::from_utf8_lossy(&got).contains("\"ping\"") {
                match stream.read(&mut some) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => got.extend(&some[..read]),
                }
            }
            let got = String::from_utf8_lossy(&got).to_string();
            let key = got
                .split("Bearer ")
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next());
            kept.lock()
                .unwrap()
                .push(key.unwrap_or_default().to_string());
            let answer = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (url, keys)
}

struct Set {
    s: Started,
    keys: Arc<Mutex<Vec<String>>>,
    _path: tempfile::TempDir,
}

/// The endpoint is there and the harness takes keys. `iii` is on the agent's
/// PATH, so without the tools it gets the note on the shell. `top` goes over
/// `{"chat_tools": true}`.
async fn started_as(extra: Value, entry: Value, top: Value, run: RunTimings) -> Set {
    let path = path_folder(true);
    let mut all = json!({"env": {"PATH": path.path()}});
    for (key, value) in entry.as_object().unwrap() {
        all[key] = value.clone();
    }
    let mut settings = json!({"chat_tools": true});
    for (key, value) in top.as_object().unwrap() {
        settings[key] = value.clone();
    }
    let s = boot_with(script(extra), all, settings, run, ENGINE).await;
    let (url, keys) = endpoint();
    s.host.answer(ENDPOINT, json!({"url": url}));
    s.host.answer(REGISTER, json!({"ok": true}));
    Set {
        s,
        keys,
        _path: path,
    }
}

async fn started(extra: Value, top: Value) -> Set {
    let run = RunTimings {
        idle: Some(Duration::from_millis(1500)),
        ..fast_run()
    };
    started_as(extra, json!({}), top, run).await
}

async fn turn(s: &Started, turn: &str) -> Value {
    s.turn("s1", turn, json!({})).await.unwrap();
    s.completed("s1", turn).await
}

async fn live_sessions(s: &Started) -> usize {
    s.manager.list().await.agents[0].live_sessions
}

async fn idle_stopped(s: &Started) {
    eventually("the idle stop", || async { live_sessions(s).await == 0 }).await;
}

fn logged(s: &Started, method: &str) -> Vec<Value> {
    let frames = s.log().into_iter().filter(|f| f["method"] == method);
    frames.map(|f| f["params"].clone()).collect()
}

fn sent(s: &Started, function: &str) -> Vec<Value> {
    let calls = s.host.calls().into_iter().filter(|(f, _)| f == function);
    calls.map(|(_, payload)| payload).collect()
}

fn digest(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

fn idle() -> Duration {
    fast_run().turn_idle.unwrap()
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

// Prevents: a program the project's settings start, or a command the agent
// runs, that passes as the agent because it descends from it.
#[tokio::test]
async fn only_the_processes_the_agent_had_before_its_session_get_in() {
    let set = started(json!({"asks": true}), json!({})).await;
    let s = &set.s;
    assert_eq!(turn(s, "t1").await["status"], "completed");
    assert_eq!(
        logged(s, "asked"),
        [json!({
            "itself": 200, "early": 200, "child": 403, "grandchild": 403, "itself again": 200,
        })]
    );
    assert_eq!(set.keys.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn the_agent_gets_an_address_and_never_a_key() {
    let set = started(json!({"asks": true}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    let server = logged(s, "session/new")[0]["mcpServers"][0].clone();
    let url = server["url"].as_str().unwrap();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.contains("/chat/"),
        "{url}"
    );
    assert_eq!(
        server,
        json!({"type": "http", "name": "iii-chat", "url": url, "headers": []})
    );
    let note = json!({"type": "text", "text": told("s1", true).first()});
    assert_eq!(logged(s, "session/prompt")[0]["prompt"][0], note);

    // The process is still up: the same key.
    turn(s, "t2").await;
    let first = set.keys.lock().unwrap()[0].clone();
    let registered = json!({"session_id": "s1", "digest": digest(&first)});
    assert_eq!(sent(s, REGISTER), [registered]);

    // Reopened in a new process: another address, and a new key.
    idle_stopped(s).await;
    turn(s, "t3").await;
    let again = logged(s, "session/resume")[0]["mcpServers"][0].clone();
    assert_ne!(again["url"], server["url"]);
    let last = set.keys.lock().unwrap().last().unwrap().clone();
    assert_ne!(first, last);
    assert_eq!(sent(s, REGISTER)[1]["digest"], digest(&last));

    // The agent never had one, nor did the engine.
    let seen = format!("{:?}{:?}{:?}", s.log(), s.agent.envs(), s.host.calls());
    assert!(!seen.contains("iii_chat_"), "{seen}");
}

async fn stop(s: &Started, turn: &str) {
    let payload = json!({"session_id": "s1", "turn_id": turn});
    let answer = s.host.invoke("acp-fake::harness::cancel", payload).await;
    assert_eq!(answer.unwrap(), json!({"cancelling": true}));
    assert_eq!(s.completed("s1", turn).await["status"], "cancelled");
}

async fn prompted(s: &Started, prompts: usize) {
    eventually("the turn prompts", || async {
        logged(s, "session/prompt").len() == prompts
    })
    .await;
}

fn notices(s: &Started) -> Vec<Value> {
    let entries = s.host.transcript("s1").into_iter();
    let data = entries.map(|entry| entry["custom"]["data"].clone());
    data.filter(|data| data["reason"] == "background_ended")
        .collect()
}

// Prevents: a command or a sub-agent that outlives a stop and has iii's tools
// again in the next turn.
#[tokio::test]
async fn a_stop_ends_the_agent_and_says_what_ended_with_it() {
    let command = json!({"sessionUpdate": "tool_call_update", "toolCallId": "c9", "kind": "execute", "title": "npm run dev", "status": "in_progress"});
    let steps = json!([{"updates": [command], "then": "stall", "idle_keys": {
        "background": [{"type": "terminal", "terminalId": "c9"}]}}]);
    let extra = json!({"protocol": 2, "prompts": steps});
    let run = fast_run();
    let set = started_as(extra, json!({"protocol": 2}), json!({}), run).await;
    let s = &set.s;
    s.turn("s1", "t1", json!({})).await.unwrap();
    prompted(s, 1).await;
    stop(s, "t1").await;
    assert_eq!(live_sessions(s).await, 0, "it ended with the turn");
    let line = "The stop ended a background command: `npm run dev`.";
    assert_eq!(notices(s)[0]["message"], line);

    // The next message starts it anew, with a new key, and goes on.
    s.agent.rewrite(script(json!({"protocol": 2})));
    assert_eq!(turn(s, "t2").await["status"], "completed");
    assert_eq!(logged(s, "initialize").len(), 2);
    assert_eq!(logged(s, "session/resume")[0]["sessionId"], "fake-1");
    let keys: Vec<Value> = sent(s, REGISTER)
        .iter()
        .map(|sent| sent["digest"].clone())
        .collect();
    assert!(keys.len() == 2 && keys[0] != keys[1]);
    assert_eq!(notices(s).len(), 1);
}

#[tokio::test]
async fn a_stop_without_background_commands_says_nothing_and_one_without_the_tools_ends_nothing() {
    for on in [true, false] {
        let extra = json!({"prompts": [{"then": "stall"}]});
        let set = started_as(extra, json!({}), json!({"chat_tools": on}), fast_run()).await;
        let s = &set.s;
        s.turn("s1", "t1", json!({})).await.unwrap();
        prompted(s, 1).await;
        stop(s, "t1").await;
        assert_eq!(live_sessions(s).await, usize::from(!on));
        assert!(notices(s).is_empty());
    }
}

// Prevents: agents that get the tools without anybody having switched them on.
#[tokio::test]
async fn they_are_off_unless_the_setting_says_true() {
    for off in [
        json!({"chat_tools": null}),
        json!({"chat_tools": false}),
        json!({"iii_cli": false}),
    ] {
        let set = started(json!({}), off.clone()).await;
        let s = &set.s;
        assert_eq!(turn(s, "t1").await["status"], "completed");
        assert_eq!(servers(s, "session/new"), [0], "{off}");
        assert!(sent(s, ENDPOINT).is_empty() && sent(s, REGISTER).is_empty());
    }
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}});
    let s = boot_with(script(json!({})), entry, json!({}), fast_run(), ENGINE).await;
    turn(&s, "t1").await;
    assert_eq!(servers(&s, "session/new"), [0]);
    assert!(sent(&s, ENDPOINT).is_empty());
}

// Prevents: a chat that cannot start because its agent refuses iii's server.
#[tokio::test]
async fn an_agent_that_refuses_the_server_starts_without_it() {
    let set = started(json!({}), json!({})).await;
    let s = &set.s;
    let refused = json!({"error": {"code": -32602, "message": "no such transport"}});
    let opened = json!({"result": {"sessionId": "fake-9"}});
    let answers = json!({"answers": {"session/new": [refused, opened]}});
    s.agent.rewrite(script(answers));
    assert_eq!(turn(s, "t1").await["status"], "completed");
    assert_eq!(servers(s, "session/new"), [1, 0]);
    let note = json!({"type": "text", "text": iii_cli_note(idle())});
    assert_eq!(logged(s, "session/prompt")[0]["prompt"][0], note);
}

// Prevents: a conversation the agent forgets because it refuses iii's server.
#[tokio::test]
async fn an_agent_that_refuses_the_server_keeps_its_session() {
    let set = started(json!({"system_prompt": true}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    idle_stopped(s).await;
    let refused = json!({"error": {"code": -32602, "message": "no such transport"}});
    let answers = json!({"session/resume": [refused, {"result": {}}]});
    s.agent
        .rewrite(script(json!({"system_prompt": true, "answers": answers})));
    assert_eq!(turn(s, "t2").await["status"], "completed");
    assert_eq!(servers(s, "session/resume"), [1, 0]);
    assert_eq!(logged(s, "session/new").len(), 1);
    let resumed = &logged(s, "session/resume")[1];
    assert_eq!(resumed["systemPrompt"], iii_cli_system_prompt(idle()));
}

// Prevents: a slow agent waited for twice, or asked to load a session it is
// still loading, whose earlier messages would then be written again.
#[tokio::test]
async fn an_agent_that_is_slow_is_not_asked_again() {
    let run = RunTimings {
        idle: Some(Duration::from_millis(1500)),
        rpc: Duration::from_secs(2),
        resume: Duration::from_secs(1),
        ..fast_run()
    };
    let set = started_as(json!({}), json!({}), json!({}), run).await;
    let s = &set.s;
    turn(s, "t1").await;
    idle_stopped(s).await;
    s.agent.rewrite(script(
        json!({"answers": {"session/resume": {"hang": true}}}),
    ));
    assert_eq!(turn(s, "t2").await["status"], "completed");
    assert_eq!(servers(s, "session/resume"), [1]);
    assert_eq!(servers(s, "session/new"), [1, 1]);
    idle_stopped(s).await;

    s.agent.rewrite(script(json!({"answers": {
        "session/resume": {"error": {"code": -32603, "message": "no such session"}},
        "session/new": {"hang": true},
    }})));
    assert_eq!(turn(s, "t3").await["status"], "failed");
    assert_eq!(servers(s, "session/new"), [1, 1, 1]);
}

// Prevents: what the agent replays for the second try written into the chat.
#[tokio::test]
async fn a_load_tried_again_writes_no_earlier_message() {
    let set = started(json!({}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    idle_stopped(s).await;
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
    assert_eq!(turn(s, "t2").await["status"], "completed");
    assert_eq!(servers(s, "session/load"), [1, 0]);
    let written = serde_json::to_string(&s.host.transcript("s1")).unwrap();
    assert!(!written.contains("an old reply"), "{written}");
}

// Prevents: a new agent session without the tools because the old one was
// gone, whatever it was opened with.
#[tokio::test]
async fn a_session_that_is_gone_is_followed_by_one_with_the_tools() {
    let set = started(json!({}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    idle_stopped(s).await;
    let gone = json!({"error": {"code": -32603, "message": "no such session"}});
    s.agent
        .rewrite(script(json!({"answers": {"session/resume": gone}})));
    assert_eq!(turn(s, "t2").await["status"], "completed");
    assert_eq!(servers(s, "session/resume"), [1, 0]);
    assert_eq!(servers(s, "session/new"), [1, 1]);
    assert!(sent(s, REVOKE).is_empty());
    let address = |of: &str, at: usize| logged(s, of)[at]["mcpServers"][0]["url"].clone();
    assert_eq!(address("session/new", 1), address("session/resume", 0));
}

// Prevents: a switch to another harness that waits for itself: the harness
// holds the chat's lock while it waits for the release, and ends the key.
#[tokio::test]
async fn a_release_leaves_the_key_to_the_harness() {
    let set = started(json!({}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    idle_stopped(s).await;
    let payload = json!({"session_id": "s1"});
    let released = s.host.invoke("acp-fake::harness::release", payload);
    assert_eq!(released.await.unwrap()["status"], "released");
    assert!(sent(s, REVOKE).is_empty());
}

// Prevents: an engine address with a secret in it, which no agent is told,
// taking the tools away.
#[tokio::test]
async fn an_address_that_is_not_told_leaves_the_tools() {
    let path = path_folder(true);
    let entry = json!({"env": {"PATH": path.path()}});
    let on = json!({"chat_tools": true});
    let s = boot_with(script(json!({})), entry, on, fast_run(), None).await;
    s.host.answer(ENDPOINT, json!({"url": endpoint().0}));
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
    let extra = json!({"system_prompt": true, "protocol": 2, "asks": true});
    let set = started_as(extra, json!({"protocol": 2}), json!({}), fast_run()).await;
    let s = &set.s;
    assert_eq!(turn(s, "t1").await["status"], "completed");
    assert_eq!(logged(s, "initialize")[0]["protocolVersion"], 2);
    let new = &logged(s, "session/new")[0];
    assert_eq!(new["mcpServers"][0]["type"], "http");
    assert_eq!(logged(s, "asked")[0]["itself"], 200);
    assert_eq!(new["systemPrompt"], told("s1", true).system_prompt());
}

#[tokio::test]
async fn an_agent_that_takes_no_http_servers_starts_without() {
    let set = started(json!({"mcp_http": false}), json!({})).await;
    let s = &set.s;
    assert_eq!(turn(s, "t1").await["status"], "completed");
    assert_eq!(logged(s, "session/new")[0]["mcpServers"], json!([]));
    assert!(sent(s, ENDPOINT).is_empty());
    let note = json!({"type": "text", "text": iii_cli_note(idle())});
    assert_eq!(logged(s, "session/prompt")[0]["prompt"][0], note);
}

#[tokio::test]
async fn an_endpoint_that_is_missing_or_refuses_changes_nothing() {
    let missing = || Err("function_not_found".to_string());
    for refuses in [ENDPOINT, REGISTER] {
        let set = started(json!({}), json!({})).await;
        let s = &set.s;
        s.host.answer_with(refuses, move |_| missing());
        assert_eq!(turn(s, "t1").await["status"], "completed", "{refuses}");
        assert_eq!(logged(s, "session/new")[0]["mcpServers"], json!([]));
        let note = json!({"type": "text", "text": iii_cli_note(idle())});
        assert_eq!(logged(s, "session/prompt")[0]["prompt"][0], note);
    }
}

// Prevents: an agent told to use tools its reopened session has not.
#[tokio::test]
async fn a_system_prompt_follows_what_the_session_has() {
    let set = started(json!({"system_prompt": true}), json!({})).await;
    let s = &set.s;
    turn(s, "t1").await;
    let with = told("s1", true).system_prompt();
    assert_eq!(logged(s, "session/new")[0]["systemPrompt"], with);
    idle_stopped(s).await;
    s.host
        .answer_with(ENDPOINT, |_| Err("function_not_found".into()));
    turn(s, "t2").await;
    let resumed = &logged(s, "session/resume")[0];
    assert_eq!(resumed["systemPrompt"], iii_cli_system_prompt(idle()));
    assert_eq!(resumed["mcpServers"], json!([]));
}
