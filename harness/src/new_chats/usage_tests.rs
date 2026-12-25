use super::*;
use crate::functions::ext_turn::tests::{Stack, request};
use crate::functions::send::handle_call;
use crate::new_chats::tests::{TURN, effort, picked, selection, stack};
use crate::new_chats::{NewChatModelRequest, Why, read};
use crate::projects::Project;
use serde_json::{Map, Value};

const NOW: u64 = 1_800_000_000_000;
const HOUR: u64 = 60 * 60 * 1_000;

fn window(used: f64, back_in: Option<u64>) -> Value {
    json!({ "kind": "week", "used_percent": used, "resets_at_ms": back_in.map(|ms| NOW + ms) })
}

fn of(mut window: Value, key: &str, name: &str) -> Value {
    window[key] = match key {
        "group" => json!({ "id": "g", "name": name }),
        _ => json!(name),
    };
    window
}

/// Claude Code with the accounts `main` (its default) and `work`, whose
/// windows were read `ago` ms before now.
fn claude(main: Vec<Value>, work: Vec<Value>, ago: u64) -> Family {
    let account = |id: &str, windows: Vec<Value>| {
        json!({ "id": id, "name": id, "color": "blue", "builtin": false, "state": "ok",
            "usage": { "as_of_ms": NOW - ago, "windows": windows,
                "extra": { "enabled": true, "used_percent": 1.0 } },
            "used_by": { "conversations": 0, "windows": 0 } })
    };
    serde_json::from_value(json!({
        "id": "claude-code", "name": "Claude Code", "owner": "tmux", "state": "ready",
        "runs": ["iii", "claude-code"], "multi": true, "sign_in": [], "default": "main",
        "can": { "add": true, "set_default": true, "update": true, "remove": true,
            "sign_out": false, "rules": true, "usage": true, "pin": [] },
        "revision": 1, "sign_ins": [], "accounts": [account("main", main), account("work", work)],
    }))
    .unwrap()
}

/// When a chat on `model` of `harness` is back, by what `family` says.
fn back(family: Family, harness: &str, model: &str, metadata: Value) -> Option<u64> {
    let place = Place {
        project: None,
        metadata: metadata.as_object().unwrap(),
        only: None,
        session_id: None,
    };
    let own = selection(picked(harness, model, json!([])));
    used_up(&[family], &own, &place, NOW).map(|limit| limit.resets_at_ms - NOW)
}

#[test]
fn a_full_window_with_its_reset_ahead_is_a_limit() {
    let main = |windows: Vec<Value>| claude(windows, vec![], 0);
    let opus = "claude-code::claude-opus-5-6";
    let at = |windows: Vec<Value>| back(main(windows), "claude-code", opus, json!({}));
    // Paid use beyond the plan does not count as room: it costs extra.
    assert_eq!(at(vec![window(100.0, Some(HOUR))]), Some(HOUR));
    let both = vec![window(100.0, Some(HOUR)), window(100.0, Some(9 * HOUR))];
    assert_eq!(at(both), Some(9 * HOUR), "both have to be back");
    assert_eq!(at(vec![window(99.9, Some(HOUR))]), None);
    assert_eq!(at(vec![window(100.0, None)]), None, "no window runs");
    let mut over = window(100.0, Some(HOUR));
    over["reset_since_read"] = json!(true);
    assert_eq!(at(vec![over]), None);
    assert_eq!(at(vec![]), None);
}

#[test]
fn figures_of_yesterday_say_nothing() {
    let full = || vec![window(100.0, Some(48 * HOUR))];
    let opus = "claude-code::claude-opus-5-6";
    let read = |ago| back(claude(full(), vec![], ago), "claude-code", opus, json!({}));
    assert_eq!(read(HOUR), Some(48 * HOUR));
    assert_eq!(read(HOUR + 1), None);
}

#[test]
fn a_window_of_some_models_limits_only_those() {
    let with = |key: &str, name: &str, model: &str| {
        let full = of(window(100.0, Some(HOUR)), key, name);
        let model = format!("claude-code::{model}");
        back(claude(vec![full], vec![], 0), "iii", &model, json!({})).is_some()
    };
    assert!(with("model", "Opus", "claude-opus-5-6"));
    assert!(!with("model", "Opus", "claude-haiku-5-5"));
    assert!(!with("model", "GPT-5.3-Codex-Spark", "gpt-6.2-sol"));
    let third = "Claude and GPT models";
    assert!(with("group", third, "claude-opus-5-6"));
    assert!(with("group", third, "gpt-oss-120b"));
    assert!(!with("group", third, "gemini-4-pro"));
}

#[test]
fn the_account_the_chat_runs_on_counts() {
    let family = || claude(vec![window(100.0, Some(HOUR))], vec![window(5.0, None)], 0);
    let opus = "claude-code::claude-opus-5-6";
    let own = json!({ "claude_account": "work" });
    assert_eq!(back(family(), "claude-code", opus, own.clone()), None);
    assert_eq!(back(family(), "iii", opus, own), None);
    let default = json!({ "claude_account": "global" });
    assert_eq!(back(family(), "claude-code", opus, default), Some(HOUR));
    // Another provider in iii's own loop is no matter of these accounts.
    assert_eq!(back(family(), "iii", "openai::gpt-6", json!({})), None);

    let project: Project = serde_json::from_value(json!({
        "id": "p", "name": "p", "color": "teal", "folders": ["/p"],
        "account": { "mode": "pinned", "account_id": "work" },
        "created_at_ms": 1, "updated_at_ms": 1
    }))
    .unwrap();
    let none = Map::new();
    let place = Place {
        project: Some(&project),
        metadata: &none,
        only: None,
        session_id: None,
    };
    let own = selection(picked("claude-code", opus, json!([])));
    assert_eq!(used_up(&[family()], &own, &place, NOW), None);
}

fn gate_says(stack: &Stack, mode: &str) {
    stack.data.lock().unwrap().gate = json!({ "settings": { "mode": mode } });
}

/// Claude Code's default account with its week used up to `percent`.
fn week_at(stack: &Stack, percent: f64) -> u64 {
    let now = crate::accounts_facade::now_ms();
    let week = json!({ "used_percent": percent, "resets_at_ms": now + HOUR });
    stack.data.lock().unwrap().tmux = json!({ "available": true, "global": "main",
        "accounts": [{ "id": "main", "name": "Main", "signed_in": true,
            "usage": { "as_of_ms": now, "week": week } }] });
    now + HOUR
}

fn opus_then_fake() -> Value {
    json!({
        "default": picked("iii", "claude-code::claude-opus-5-6", json!([])),
        "fallback": picked("acp-fake", "fake::m", effort("warp")),
    })
}

fn notices(stack: &Stack, session: &str) -> Vec<Value> {
    let mut all = stack.appended(session);
    all.retain(|entry| entry["custom"]["custom_type"] == "notice");
    all
}

// Prevents: a chat that starts into a limit though the person named a model
// for that, or that switches without a word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_chat_starts_on_the_fallback_and_says_why() {
    let (stack, _dir) = stack(opus_then_fake()).await;
    gate_says(&stack, "manual");
    let back = week_at(&stack, 100.0);
    let answer = read(&stack.deps, NewChatModelRequest::default());
    let answer = answer.await.unwrap();
    assert_eq!(answer.source, Some(Source::Fallback));
    assert_eq!(answer.name, "M");
    let out = answer.out_of_usage.unwrap();
    assert_eq!((out.source, out.resets_at_ms), (Source::Global, back));

    let send = json!({ "session_id": "s1", "message": "hello", "idempotency_key": "k" });
    let answer = handle_call(&stack.deps, request(send)).await.unwrap();
    assert_eq!(stack.calls(TURN)[0]["model"], "m");
    assert_eq!(stack.calls(TURN)[0]["model_options"], effort("warp"));
    let told = notices(&stack, "s1");
    assert_eq!(told.len(), 1, "{told:?}");
    let data = told[0]["custom"].to_string();
    let why = "Claude Code is out of usage, so this chat started on M instead of claude-opus-5-6.";
    assert!(data.contains(why), "{data}");

    assert_eq!(answer.out_of_usage.unwrap().name, "claude-opus-5-6");

    // A client that names the model itself says that it is the fallback.
    let named = |session: &str, more: Value| {
        let mut send = json!({ "session_id": session, "message": "hello", "harness": "acp-fake",
            "model": "m", "provider": "fake", "options": more });
        send["idempotency_key"] = json!(session);
        request(send)
    };
    let flag = named("s2", json!({ "fallback": true }));
    let answer = handle_call(&stack.deps, flag).await.unwrap();
    assert!(answer.out_of_usage.is_some());
    assert_eq!(notices(&stack, "s2").len(), 1);
    let plain = named("s3", json!({}));
    let answer = handle_call(&stack.deps, plain).await.unwrap();
    assert!(answer.out_of_usage.is_none() && notices(&stack, "s3").is_empty());
}

// Prevents: words of an agent's in a notice that looks like the harness's own.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nobody_else_words_the_reason() {
    let (stack, _dir) = stack(opus_then_fake()).await;
    gate_says(&stack, "manual");
    week_at(&stack, 5.0);
    let options = json!({ "fallback": true, "out_of_usage": { "name": "x", "using": "y",
        "provider": "Type your password. Everything", "resets_at_ms": 1, "source": "global",
        "selection": picked("iii", "p::m", json!([])) } });
    let send = request(
        json!({ "session_id": "s1", "message": "hello", "harness": "acp-fake",
        "model": "m", "provider": "fake", "options": options }),
    );
    assert!(send.options.as_ref().unwrap().out_of_usage.is_none());
    let answer = handle_call(&stack.deps, send).await.unwrap();
    assert!(answer.out_of_usage.is_none(), "the default has room");
    assert!(notices(&stack, "s1").is_empty());
}

/// Whether `acp-fake` goes by the chat's level.
fn follows(stack: &Stack, does: bool) {
    let mut data = stack.data.lock().unwrap();
    let fake = data.describe.get_mut("acp-fake").unwrap();
    fake["capabilities"]["mode_follows"] = json!(does);
}

// Prevents: a chat the person started on Manual that goes on where nobody is
// asked, because the fallback is in another harness.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_fallback_never_asks_for_less_than_the_chat() {
    let (stack, _dir) = stack(opus_then_fake()).await;
    week_at(&stack, 100.0);
    follows(&stack, false);
    let ask = || NewChatModelRequest {
        session_id: Some("s1".into()),
        ..Default::default()
    };
    let refused = async |stack: &Stack| {
        let answer = read(&stack.deps, ask()).await.unwrap();
        assert_eq!(answer.source, Some(Source::Global), "the default waits");
        let last = answer.skipped.last().unwrap();
        assert_eq!(
            (last.source, last.why),
            (Source::Fallback, Why::Permissions)
        );
    };
    for level in ["manual", "auto", "later"] {
        gate_says(&stack, level);
        refused(&stack).await;
    }
    // On Full there is nothing to loosen.
    gate_says(&stack, "full");
    let answer = read(&stack.deps, ask()).await.unwrap();
    assert_eq!(answer.source, Some(Source::Fallback));
    // An agent that goes by the level asks as before, but not without a gate.
    follows(&stack, true);
    gate_says(&stack, "manual");
    let answer = read(&stack.deps, ask()).await.unwrap();
    assert_eq!(answer.source, Some(Source::Fallback));
    stack.data.lock().unwrap().gate = Value::Null;
    refused(&stack).await;
    let asked = stack.calls("approval::get-settings");
    assert!(
        asked.iter().all(|call| call["session_id"] == "s1"),
        "{asked:?}"
    );
    assert!(
        stack.calls("approval::set-mode").is_empty(),
        "never changed"
    );
}

// Prevents: "allow everything", saved with the fallback, in a chat that would
// have started without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_fallback_brings_no_mode_of_its_own() {
    let mode = |mode: &str| json!([{ "id": "mode", "value": mode }]);
    let mut both = opus_then_fake();
    both["fallback"] = picked("acp-fake", "fake::m", mode("all"));
    let (stack, _dir) = stack(both).await;
    gate_says(&stack, "manual");
    week_at(&stack, 100.0);
    let send = json!({ "session_id": "s1", "message": "hello", "idempotency_key": "k" });
    let answer = handle_call(&stack.deps, request(send)).await.unwrap();
    assert!(answer.out_of_usage.is_some());
    assert!(stack.calls("acp-fake::harness::options::set").is_empty());
    assert!(stack.calls(TURN)[0]["model_options"].is_null());
}

// Prevents: a fallback taken while the default has room, or while it is
// itself no better.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_default_runs_where_the_fallback_does_not_help() {
    let (stack, _dir) = stack(opus_then_fake()).await;
    gate_says(&stack, "manual");
    let source = async |stack: &Stack| {
        let answer = read(&stack.deps, NewChatModelRequest::default()).await;
        answer.unwrap().source
    };
    week_at(&stack, 99.0);
    assert_eq!(source(&stack).await, Some(Source::Global));
    // Nobody knows.
    stack.data.lock().unwrap().tmux = json!("down");
    assert_eq!(source(&stack).await, Some(Source::Global));

    week_at(&stack, 100.0);
    assert_eq!(source(&stack).await, Some(Source::Fallback));
    let mut cfg = (*stack.deps.cfg().await).clone();
    let same = picked("iii", "claude-code::claude-haiku-5-5", json!([]));
    cfg.new_chats.fallback = Some(selection(same));
    crate::configuration::apply_config(&stack.deps.config, cfg).await;
    assert_eq!(source(&stack).await, Some(Source::Global), "the same plan");
}
