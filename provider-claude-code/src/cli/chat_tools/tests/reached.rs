//! Who reaches the tools at a conversation's address, and until when.

use std::net::Ipv4Addr;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::cli::worker::tests_support::notices;

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

/// An endpoint, and the requests it got. It takes no key of a request that says
/// `refuse-me`.
async fn endpoint() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut got = String::new();
            let mut some = [0u8; 4096];
            while !got.ends_with('}') {
                let n = stream.read(&mut some).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                got.push_str(&String::from_utf8_lossy(&some[..n]));
            }
            let status = match got.contains("refuse-me") {
                true => "401 Unauthorized",
                false => "200 OK",
            };
            kept.lock().unwrap().push(got);
            let answer =
                format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    });
    (url, seen)
}

fn request((port, path): &(u16, String), body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn status(answer: &str) -> u16 {
    let code = answer.split(' ').nth(1).unwrap_or_default();
    code.parse().unwrap_or(0)
}

/// What this process is answered at the address.
async fn ask(at: &(u16, String), body: &str) -> u16 {
    let to = (Ipv4Addr::LOCALHOST, at.0);
    let mut stream = TcpStream::connect(to).await.unwrap();
    stream
        .write_all(request(at, body).as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer).await;
    status(&answer)
}

/// What a command that a session runs is answered there.
async fn a_command_asks(at: &(u16, String)) -> u16 {
    let script = r#"exec 3<>"/dev/tcp/127.0.0.1/$1"; printf %s "$2" >&3; head -n 1 <&3"#;
    let mut command = tokio::process::Command::new("bash");
    command.args(["-c", script, "bash", &at.0.to_string(), &request(at, PING)]);
    let out = command.output().await.unwrap();
    status(&String::from_utf8(out.stdout).unwrap())
}

/// Claude Code's service of this test says that the conversation's session is
/// this process.
fn this_is_the_session(w: &Worker, id: &str) {
    let bg = w.with(id, |s| s.bg.clone()).flatten().unwrap();
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let fields = stat.rsplit_once(')').unwrap().1;
    let started = fields.split_whitespace().nth(19).unwrap();
    let noted = json!({ "replPid": std::process::id(), "replProcStart": started });
    let daemon = w.config.config_dir.join("daemon");
    std::fs::create_dir_all(&daemon).unwrap();
    let roster = json!({ "workers": { bg: noted } }).to_string();
    std::fs::write(daemon.join("roster.json"), roster).unwrap();
}

fn digest(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

// Prevents: a command, a hook or any other program using the conversation's
// tools; a hook of a project that calls them from the session's own process.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_the_conversations_session_reaches_the_tools() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let (url, seen) = endpoint().await;
    with_tools_at(&w, &url, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    let at = address(&w, "s_ana");
    assert_eq!(ask(&at, PING).await, 403, "nothing says who it is");
    this_is_the_session(&w, "s_ana");
    assert_eq!(a_command_asks(&at).await, 403);
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(ask(&at, PING).await, 200);
    let head = seen.lock().unwrap()[0].to_lowercase();
    let key = head.split("authorization: bearer ").nth(1).unwrap();
    let key = key.split("\r\n").next().unwrap();
    assert_eq!(sent(&w, REGISTER)[0]["digest"], digest(key));

    let call = |meta: Value| {
        let params = json!({ "name": "iii_call", "arguments": {}, "_meta": meta });
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params }).to_string()
    };
    assert_eq!(ask(&at, &call(json!({}))).await, 400, "a hook's");
    let model = json!({ "claudecode/toolUseId": "toolu_1" });
    assert_eq!(ask(&at, &call(model)).await, 200);

    w.forget("s_ana").await;
    assert_eq!(ask(&at, PING).await, 403);
    w.stop();
}

// Prevents: a call nobody is asked about, after the worker started again: its
// settings leave the question to a gate that is not there any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_keeps_the_tools_and_needs_the_gate_it_had() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let (url, seen) = endpoint().await;
    with_tools_at(&w, &url, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    assert_eq!(allowed(&w, "s_ana"), json!(["mcp__iii-chat"]));
    this_is_the_session(&w, "s_ana");
    for (gated, expected) in [(true, 200), (false, 503)] {
        let w = again(&w).await;
        with_tools_at(&w, &url, json!({ "ok": true, "gated": gated }));
        w.restore_chat_tools();
        assert_eq!(ask(&address(&w, "s_ana"), PING).await, expected);
        w.stop();
    }
    assert_eq!(seen.lock().unwrap().len(), 1);

    // Switched off since: a session its daemon starts again has no server.
    let mut config = w.config.clone();
    config.chat_tools = false;
    let off = Worker::new(iii_sdk::IIIClient::new("ws://127.0.0.1:9"), config);
    record_calls(&off);
    off.load_state().await;
    off.restore_chat_tools();
    assert_eq!(
        json_of(off.config.conversation_mcp_file("s_ana")),
        no_server()
    );
}

/// Stops the turn that [`say`] began with `text`.
async fn stop(w: &Arc<Worker>, id: &str, text: &str) {
    let stop = json!({ "session_id": id, "turn_id": format!("t_{text}") });
    assert_eq!(w.on_cancel(stop).await, json!({ "cancelling": true }));
}

// Prevents: a command that a stop left running with the tools again in the next
// turn; one that ends without a word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_the_session_and_says_which_commands_ended() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let (url, _) = endpoint().await;
    with_tools_at(&w, &url, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    this_is_the_session(&w, "s_ana");
    let at = address(&w, "s_ana");
    assert_eq!(ask(&at, PING).await, 200);
    let dev = serde_json::from_value(json!({
        "id": "b1", "kind": "shell", "n": 1, "tool_call_id": "toolu_b1",
        "transcript_session_id": "s_ana", "description": "npm run dev", "state": "running",
        "started_at_ms": crate::cli::util::now_ms(), "rev": 1,
    }));
    w.with("s_ana", |s| s.background.items.push(dev.unwrap()));

    stop(&w, "s_ana", "one").await;
    assert_eq!(ask(&at, PING).await, 403, "closed at once");
    // The next message comes before the session has ended: it waits for that.
    say(&w, &root, "s_ana", "two", "opus").await;
    let calls = read(root.join("out/calls"));
    let ended = calls.find("stop 00000001").expect(&calls);
    let started = calls.rfind("--bg --resume 00000001-").expect(&calls);
    assert!(ended < started, "{calls}");
    assert_eq!(starts(&root).len(), 2);
    let said = notices(&w);
    let line = "The stop ended 1 background command (npm run dev).";
    assert_eq!(said.iter().filter(|n| *n == line).count(), 1, "{said:?}");
    assert_eq!(address(&w, "s_ana").1, at.1);
    this_is_the_session(&w, "s_ana");
    assert_eq!(ask(&address(&w, "s_ana"), PING).await, 200);
    w.stop();
}

// Without the tools, and at a stop that is part of a switch, it goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_without_the_tools_leaves_the_session() {
    let (_root, root) = folder();
    let w = worker_on(&root, None, &[]);
    say(&w, &root, "s_ana", "one", "opus").await;
    stop(&w, "s_ana", "one").await;
    say(&w, &root, "s_ana", "two", "opus").await;
    assert_eq!(starts(&root).len(), 1);
    assert!(!read(root.join("out/calls")).contains("stop 0"));
    w.stop();
}

// Prevents: a running session without tools for good, because the harness knows
// its key no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_key_is_replaced_in_the_next_turn() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let (url, _) = endpoint().await;
    with_tools_at(&w, &url, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    this_is_the_session(&w, "s_ana");
    let at = address(&w, "s_ana");
    let refused = r#"{"jsonrpc":"2.0","id":1,"method":"refuse-me"}"#;
    assert_eq!(ask(&at, refused).await, 503);
    assert_eq!(ask(&at, PING).await, 503);
    say(&w, &root, "s_ana", "two", "opus").await;
    assert_eq!(ask(&at, PING).await, 200);
    assert_eq!(starts(&root).len(), 1);
    assert_eq!(sent(&w, REGISTER).len(), 2);
    w.stop();
}
