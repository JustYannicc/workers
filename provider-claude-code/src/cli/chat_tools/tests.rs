use std::path::Path;
use std::sync::{Arc, Mutex};

use iii_chat_tools::{ENDPOINT, REGISTER, REVOKE};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;
use crate::cli::settings::tests::{again, end, in_a_worktree, read, say, worker_on};
use crate::cli::worker::tests_support::{calls, record_calls, reply};

const ENGINE: Option<&str> = Some("ws://127.0.0.1:2");
const URL: &str = "http://127.0.0.1:49210/mcp";

/// The endpoint is there, and the harness takes keys, answering `register`.
fn with_tools(w: &Worker, register: Value) {
    reply(w, ENDPOINT, |_| json!({ "url": URL }));
    reply(w, REGISTER, move |_| register.clone());
}

fn without_tools(w: &Worker) {
    reply(
        w,
        ENDPOINT,
        |_| json!({ "__error": "function_not_found: none" }),
    );
}

fn sent(w: &Worker, function: &str) -> Vec<Value> {
    let calls = calls(w).into_iter().filter(|(f, _)| f == function);
    calls.map(|(_, payload)| payload).collect()
}

fn json_of(file: std::path::PathBuf) -> Value {
    serde_json::from_str(&read(file)).unwrap()
}

/// The key in the conversation's file.
fn key(w: &Worker, id: &str) -> String {
    let file = json_of(w.config.conversation_mcp_file(id));
    let bearer = &file["mcpServers"]["iii-chat"]["headers"]["Authorization"];
    bearer
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .into()
}

fn digest(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

fn allowed(w: &Worker, id: &str) -> Value {
    json_of(w.config.conversation_settings_file(id))["permissions"]["allow"].clone()
}

/// How Claude Code was started, a line for each start (the note has more).
fn starts(root: &Path) -> Vec<String> {
    let calls = read(root.join("out/calls"));
    let starts = calls.lines().filter(|l| l.starts_with("--bg"));
    starts.map(str::to_string).collect()
}

fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    (root, path)
}

// Prevents: a session that lost its tools after an hour without use, or a
// restart of the worker; the key where others can read it; one that outlives
// its conversation.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_start_has_a_key_of_its_own_until_the_conversation_goes() {
    use std::os::unix::fs::PermissionsExt;
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    with_tools(&w, json!({ "ok": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    let file = w.config.conversation_mcp_file("s_ana");
    let first = key(&w, "s_ana");
    assert_eq!(
        json_of(file.clone()),
        json!({ "mcpServers": { "iii-chat": {
            "type": "http", "url": URL, "headers": { "Authorization": format!("Bearer {first}") },
        }}})
    );
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(
        sent(&w, REGISTER),
        [json!({ "session_id": "s_ana", "digest": digest(&first) })]
    );
    assert!(starts(&root)[0].contains(&format!("{FLAG} {}", file.display())));
    let told = read(root.join("out/calls"));
    assert!(
        told.contains("`iii_search` finds them") && !told.contains("printenv"),
        "{told}"
    );

    // It runs: no new key, whatever restarts around it.
    say(&w, &root, "s_ana", "two", "opus").await;
    let w = again(&w).await;
    with_tools(&w, json!({ "ok": true }));
    say(&w, &root, "s_ana", "three", "opus").await;
    assert_eq!(starts(&root).len(), 1);
    assert_eq!(
        (key(&w, "s_ana"), sent(&w, REGISTER).len()),
        (first.clone(), 0)
    );

    // It ended by itself: as it was, on the same file.
    end(&w, &root, "s_ana");
    say(&w, &root, "s_ana", "four", "opus").await;
    assert_eq!(
        starts(&root)[1],
        "--bg --resume 00000001-0000-4000-8000-000000000000"
    );
    let second = key(&w, "s_ana");
    assert_ne!(first, second);
    assert_eq!(sent(&w, REGISTER)[0]["digest"], digest(&second));

    w.forget("s_ana").await;
    assert!(sent(&w, REVOKE).is_empty(), "the harness ends it");
    assert!(!file.exists());
    let seen = format!("{told}{}{:?}", read(root.join("out/calls")), calls(&w));
    assert!(!seen.contains("iii_chat_"), "{seen}");
    w.stop();
}

// Prevents: a session that cannot start again because the endpoint is gone,
// or one that keeps a key the worker gave up.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_the_endpoint_claude_code_starts_as_before() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    without_tools(&w);
    say(&w, &root, "s_ana", "one", "opus").await;
    assert!(!starts(&root)[0].contains(FLAG));
    assert!(!w.config.conversation_mcp_file("s_ana").exists());

    with_tools(&w, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_leo", "two", "opus").await;
    key(&w, "s_leo");
    end(&w, &root, "s_leo");
    without_tools(&w);
    say(&w, &root, "s_leo", "three", "opus").await;
    assert_eq!(
        starts(&root)[2],
        "--bg --resume 00000002-0000-4000-8000-000000000000"
    );
    let file = json_of(w.config.conversation_mcp_file("s_leo"));
    assert_eq!(file, json!({ "mcpServers": {} }));
    assert_eq!(allowed(&w, "s_leo"), Value::Null);
    w.stop();
}

// Prevents: a session from before the tools stopped for them, or continued
// as a copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_from_before_gets_the_tools_at_its_next_start() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    without_tools(&w);
    for (id, text) in [("s_ana", "one"), ("s_leo", "two")] {
        say(&w, &root, id, text, "opus").await;
    }
    with_tools(&w, json!({ "ok": true }));
    say(&w, &root, "s_ana", "three", "opus").await;
    assert_eq!(starts(&root).len(), 2, "a running session goes on");
    end(&w, &root, "s_ana");
    say(&w, &root, "s_ana", "four", "opus").await;
    assert!(starts(&root)[2].starts_with("--bg --resume 00000001-"));
    assert!(starts(&root)[2].contains(FLAG));
    assert_eq!(
        w.with("s_ana", |s| s.bg.clone()).flatten().unwrap(),
        "00000001"
    );

    // One its daemon must not forget goes on without, and has no key.
    in_a_worktree(&root, "00000002");
    end(&w, &root, "s_leo");
    say(&w, &root, "s_leo", "five", "opus").await;
    assert!(!starts(&root)[3].contains(FLAG));
    assert_eq!(sent(&w, REVOKE), [json!({ "session_id": "s_leo" })]);
    w.stop();
}

// Prevents: a person asked twice for one call, or never.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_code_leaves_the_question_only_to_a_bound_gate() {
    let none: &[&str] = &[];
    // One of the person's own servers could have the same name.
    let theirs: &[&str] = &["--mcp-config=/m.json"];
    let gated = json!({ "ok": true, "gated": true });
    for (register, args, allow) in [
        (gated.clone(), none, json!(["mcp__iii-chat"])),
        (json!({ "ok": true, "gated": false }), none, Value::Null),
        (json!({ "ok": true }), none, Value::Null),
        (gated, theirs, Value::Null),
    ] {
        let (_root, root) = folder();
        let w = worker_on(&root, ENGINE, args);
        with_tools(&w, register);
        say(&w, &root, "s_ana", "one", "opus").await;
        assert_eq!(allowed(&w, "s_ana"), allow, "{args:?}");
        w.stop();
    }
}

#[tokio::test]
async fn a_sub_agents_settings_never_allow_the_tools() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let mut s = crate::cli::sess::Sess::new("s_sub", "/w/acme-web");
    s.delegated = true;
    w.world().sessions.insert("s_sub".into(), s);
    w.write_conversation_settings("s_sub", None, true).unwrap();
    let settings = json_of(w.config.conversation_settings_file("s_sub"));
    assert_eq!(
        settings["permissions"],
        json!({ "disableBypassPermissionsMode": "disable" })
    );
}

// Prevents: an engine address with a secret in it, which no session is told,
// taking the tools away; `iii_cli: false` leaving them there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tools_go_by_iii_cli_and_not_by_the_engines_address() {
    for (iii_cli, given) in [(true, true), (false, false)] {
        let (_root, root) = folder();
        let config = Config {
            engine_url: None,
            iii_cli,
            ..worker_on(&root, ENGINE, &[]).config.clone()
        };
        let w = Worker::new(iii_sdk::IIIClient::new("ws://127.0.0.1:9"), config);
        record_calls(&w);
        with_tools(&w, json!({ "ok": true }));
        say(&w, &root, "s_ana", "one", "opus").await;
        assert_eq!(starts(&root)[0].contains(FLAG), given);
        assert_eq!(sent(&w, REGISTER).len(), usize::from(given));
        let told = read(root.join("out/calls"));
        assert!(!told.contains("iii call"), "{told}");
        w.stop();
    }
}

/// How often Claude Code was asked whether it takes the server.
fn asked(root: &Path) -> usize {
    let calls = read(root.join("out/calls"));
    calls.lines().filter(|l| l.starts_with("-p ")).count()
}

// Prevents: no chat starting any more where an organization manages Claude
// Code's MCP servers: `--bg` doesn't say that the session ended at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_session_starts_with_a_server_claude_code_refuses() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    with_tools(&w, json!({ "ok": true, "gated": true }));
    say(&w, &root, "s_ana", "one", "opus").await;
    assert!(starts(&root)[0].contains(FLAG));
    let said =
        "--mcp-config is disabled by your organization's managed settings (disableSideloadFlags).";
    std::fs::write(root.join("out/managed"), said).unwrap();
    let before = asked(&root);

    // One that has the tools goes on as the same session, without.
    end(&w, &root, "s_ana");
    say(&w, &root, "s_ana", "two", "opus").await;
    assert!(starts(&root)[1].starts_with("--bg --resume 00000001-"));
    assert_eq!(
        w.with("s_ana", |s| s.bg.clone()).flatten().unwrap(),
        "00000001"
    );
    assert_eq!(
        w.with("s_ana", |s| s.launch.as_ref().unwrap().tools),
        Some(None)
    );
    let file = json_of(w.config.conversation_mcp_file("s_ana"));
    assert_eq!(file, json!({ "mcpServers": {} }));
    assert_eq!(allowed(&w, "s_ana"), Value::Null);
    assert!(!sent(&w, REVOKE).is_empty());

    // It is asked once: the next ones start without at once.
    let registered = sent(&w, REGISTER).len();
    say(&w, &root, "s_leo", "three", "opus").await;
    let after = starts(&root).split_off(1);
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(after.iter().all(|start| !start.contains(FLAG)), "{after:?}");
    assert_eq!(sent(&w, REGISTER).len(), registered);
    assert_eq!(asked(&root), before + 1);
    w.stop();
}

#[test]
fn a_refusal_is_known_by_claude_codes_words() {
    for said in [
        "--mcp-config is disabled by your organization's managed settings (disableSideloadFlags). Plugins",
        "You cannot dynamically configure MCP servers when an enterprise MCP config is present",
    ] {
        assert!(is_refusal(said), "{said}");
    }
    let ours = "No conversation found with session ID: 00000000-0000-4000-8000-000000000000";
    assert!(!is_refusal(ours) && !is_refusal(""));
}

/// A conversation whose last start had the tools, its key `gated`.
fn started_with(w: &Worker, id: &str, gated: bool) {
    let mut s = crate::cli::sess::Sess::new(id, "/w");
    let launch = json!({
        "version": 1, "hooks": true, "stream": true, "model": null, "effort": null,
        "own_settings": true, "tools": { "gated": gated },
    });
    s.launch = Some(serde_json::from_value(launch).unwrap());
    w.world().sessions.insert(id.into(), s);
}

// Prevents: a key of a start that was stopped or failed, still in the file and
// good once the endpoint is gone.
#[tokio::test]
async fn a_key_left_by_a_start_that_did_not_end_goes() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    let s = crate::cli::sess::Sess::new("s_ana", "/w");
    w.world().sessions.insert("s_ana".into(), s);
    with_tools(&w, json!({ "ok": true }));
    assert_eq!(
        w.give_chat_tools("s_ana", &w.config).await,
        Some(Given { gated: false })
    );
    key(&w, "s_ana");
    without_tools(&w);
    for _ in 0..2 {
        assert_eq!(w.give_chat_tools("s_ana", &w.config).await, None);
    }
    let file = json_of(w.config.conversation_mcp_file("s_ana"));
    assert_eq!(file, json!({ "mcpServers": {} }));
    assert_eq!(sent(&w, REVOKE), [json!({ "session_id": "s_ana" })]);
}

// Prevents: a call nobody is asked about: settings that allow the tools beside
// a new key that no gate decides about, when the start stops in between. Also
// when the start that wrote the rule left no record of itself.
#[tokio::test]
async fn a_new_key_does_not_inherit_the_rule_of_the_one_before() {
    for recorded in [true, false] {
        let (_root, root) = folder();
        let w = worker_on(&root, ENGINE, &[]);
        started_with(&w, "s_ana", true);
        w.write_conversation_settings("s_ana", None, true).unwrap();
        assert_eq!(allowed(&w, "s_ana"), json!(["mcp__iii-chat"]));
        if !recorded {
            w.with("s_ana", |s| s.launch = None);
        }
        with_tools(&w, json!({ "ok": true, "gated": false }));
        let ungated = Some(Given { gated: false });
        assert_eq!(w.give_chat_tools("s_ana", &w.config).await, ungated);
        assert_eq!(allowed(&w, "s_ana"), Value::Null);
        let kept = w.with("s_ana", |s| s.launch.as_ref().and_then(|l| l.tools));
        assert_eq!(kept, Some(ungated.filter(|_| recorded)));
    }
}

// Prevents: a key that nobody ends, in a file nobody removes.
#[tokio::test]
async fn a_conversation_deleted_while_it_starts_keeps_no_key() {
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    with_tools(&w, json!({ "ok": true }));
    assert_eq!(w.give_chat_tools("s_gone", &w.config).await, None);
    assert_eq!(sent(&w, REVOKE), [json!({ "session_id": "s_gone" })]);
    let file = json_of(w.config.conversation_mcp_file("s_gone"));
    assert_eq!(file, json!({ "mcpServers": {} }));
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

#[tokio::test]
async fn the_log_says_why_in_one_line_without_the_key() {
    let log = Log::default();
    let to = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || to.clone())
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    let (_root, root) = folder();
    let w = worker_on(&root, ENGINE, &[]);
    w.world()
        .sessions
        .insert("s_ana".into(), crate::cli::sess::Sess::new("s_ana", "/w"));
    with_tools(&w, json!({ "__error": "chat_key.not_owner: no" }));
    assert_eq!(w.give_chat_tools("s_ana", &w.config).await, None);
    // The file can't be written: a folder is there.
    with_tools(&w, json!({ "ok": true }));
    std::fs::create_dir_all(w.config.conversation_mcp_file("s_ana")).unwrap();
    assert_eq!(w.give_chat_tools("s_ana", &w.config).await, None);
    assert_eq!(sent(&w, REVOKE).len(), 1);
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let why = "Claude Code starts without iii's tools";
    assert_eq!(log.lines().filter(|l| l.contains(why)).count(), 1, "{log}");
    assert!(
        log.contains("chat_key.not_owner") && !log.contains("iii_chat_"),
        "{log}"
    );
}

#[test]
fn the_note_is_shorter_than_the_one_for_the_shell() {
    let id = "s_0123456789abcdef0123456789abcdef";
    assert!(note(id, true).len() < crate::cli::turns::III_NOTE.len());
    assert!(note(id, true).contains(id) && note(id, true).contains("iii call"));
    assert!(!note(id, false).contains("iii call"));
}
