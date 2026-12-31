//! Which chats are at work, on the mock engine of `ext_turn_tests.rs`.
use super::*;
use crate::functions::ext_turn::tests::Stack;

fn answer(stack: &Stack, function: &str, value: Value) {
    let mut data = stack.data.lock().unwrap();
    data.answers.insert(function.into(), value);
}

fn session(id: &str, title: &str, metadata: Value) -> Value {
    json!({ "session_id": id, "title": title, "status": "working", "metadata": metadata })
}

fn stored_in(folder: &str) -> Value {
    json!({ "fs_scope": { "root": folder } })
}

fn store(stack: &Stack, scope: &str, session_id: &str, row: Value) {
    let key = (scope.to_string(), session_id.to_string());
    stack.data.lock().unwrap().state.insert(key, row);
}

/// The turn of this harness in `folder`, as it is stored.
fn own_turn(stack: &Stack, session_id: &str, status: TurnStatus, folder: &str) {
    let mut turn = crate::types::turn::tests::record();
    turn.session_id = session_id.into();
    turn.status = status;
    turn.options.metadata = Some(crate::types::turn::fs_scope_metadata(folder));
    let row = serde_json::to_value(&turn).unwrap();
    store(stack, crate::state::TURN_SCOPE, session_id, row);
}

fn other_turn(stack: &Stack, session_id: &str, status: &str, folder: &str) {
    let row = json!({ "session_id": session_id, "status": status, "cwd": folder });
    store(stack, ext_turn::SCOPE, session_id, row);
}

/// Each chat's id and folder, in the order of the list.
async fn folders(stack: &Stack) -> Vec<(String, Option<String>)> {
    let chats = working(&stack.deps).await.unwrap();
    chats
        .into_iter()
        .map(|chat| (chat.session_id, chat.folder))
        .collect()
}

fn at(id: &str, folder: &str) -> (String, Option<String>) {
    (id.into(), Some(folder.into()))
}

#[tokio::test]
async fn a_chat_is_where_its_running_turn_is_whichever_harness_runs_it() {
    let stack = Stack::new().await;
    let rows = [
        session("moved", "Moved to a worktree", stored_in("/w/shop")),
        // The chats of other agents store no folder.
        session("claude", "In Claude Code", json!({})),
        // It ran here once, and goes on in another harness.
        session("switched", "Switched", stored_in("/w/old")),
        // Its message is there, its turn is not yet.
        session("begins", "Begins", stored_in("/w/begins")),
        session("nowhere", "Has no folder", json!({})),
    ];
    answer(&stack, "session::list", json!({ "sessions": rows }));
    own_turn(&stack, "moved", TurnStatus::Running, "/w/shop.moved");
    other_turn(&stack, "claude", "running", "/w/claude");
    own_turn(&stack, "switched", TurnStatus::Completed, "/w/old");
    other_turn(&stack, "switched", "running", "/w/new");
    own_turn(&stack, "begins", TurnStatus::Completed, "/w/before");
    other_turn(&stack, "begins", "completed", "/w/long-ago");

    let expected = vec![
        at("moved", "/w/shop.moved"),
        at("claude", "/w/claude"),
        at("switched", "/w/new"),
        at("begins", "/w/begins"),
        ("nowhere".into(), None),
    ];
    assert_eq!(folders(&stack).await, expected);
    // Only chats at work are asked for.
    let asked = stack.calls("session::list");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["status"], "working");
}

#[tokio::test]
async fn a_helper_names_the_chat_it_works_for() {
    let stack = Stack::new().await;
    let rows = [
        session("sub", "Helper", json!({ "parent_session_id": "main" })),
        session("side", "", json!({ "side_chat_of": "main" })),
        session("main", "Fix the login", json!({})),
    ];
    answer(&stack, "session::list", json!({ "sessions": rows }));
    let chats = working(&stack.deps).await.unwrap();
    let parents: Vec<_> = chats
        .iter()
        .map(|c| c.parent_session_id.as_deref())
        .collect();
    assert_eq!(parents, [Some("main"), Some("main"), None]);
    let titles: Vec<_> = chats.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Helper", "", "Fix the login"]);
}

#[tokio::test]
async fn what_cannot_be_read_is_an_error_not_a_shorter_list() {
    let stack = Stack::new().await;
    answer(&stack, "session::list", json!({ "sessions": "not a list" }));
    let error = working(&stack.deps).await.unwrap_err().to_string();
    assert!(error.contains("malformed page"), "{error}");

    let rows = [session("chat", "Chat", stored_in("/w/shop"))];
    answer(&stack, "session::list", json!({ "sessions": rows }));
    let broken = json!({ "session_id": "chat", "status": "running" });
    store(&stack, crate::state::TURN_SCOPE, "chat", broken);
    let error = working(&stack.deps).await.unwrap_err().to_string();
    assert!(error.contains("the turn of chat can't be read"), "{error}");
}
