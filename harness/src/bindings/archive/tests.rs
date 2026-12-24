//! Over the isolated SDK transport of `ext_turn_tests.rs`: `s1` is a root
//! conversation, `sub` its sub-agent and `side` a side chat of the sub-agent.
use super::*;
use crate::bindings::{BindingTarget, Lifecycle, OwnerScope, SourceSpec};
use crate::functions::ext_turn::tests::Stack;
use crate::state::{BINDING_SCOPE, TURN_SCOPE};

mod held;
mod undo;

fn observer(id: &str, owner: &str) -> Binding {
    Binding {
        id: id.into(),
        observer_id: None,
        source: Some(SourceSpec {
            function_id: "cron::on-tick".into(),
            namespace: None,
            args: None,
            filters: None,
        }),
        owner: OwnerScope {
            session_id: owner.into(),
            root_session_id: None,
        },
        target: BindingTarget {
            function_id: crate::functions::SEND_ID.into(),
            payload: Some(json!({ "session_id": owner, "label": "every hour" })),
            event_into: None,
        },
        conditions: vec![],
        lifecycle: Lifecycle::default(),
        capability: None,
        dedup_key: None,
        fires: 0,
        claimed_at: None,
        created_at: 0,
    }
}

fn once(id: &str, owner: &str) -> Binding {
    let mut binding = observer(id, owner);
    binding.lifecycle.once = true;
    binding
}

/// The three sessions, archived long ago or not, each with a finished turn.
async fn stack(archived: bool) -> Stack {
    let stack = Stack::new().await;
    {
        let mut data = stack.data.lock().unwrap();
        for (id, metadata) in [
            ("s1", json!({})),
            ("sub", json!({ "parent_session_id": "s1" })),
            (
                "side",
                json!({ "parent_session_id": "", "side_chat_of": "sub" }),
            ),
        ] {
            data.sessions
                .insert(id.into(), json!({ "session_id": id, "metadata": metadata }));
        }
    }
    for id in ["s1", "sub", "side"] {
        put_turn(&stack, id, "completed");
    }
    if archived {
        set_archived(&stack, json!({ "archived_at": 5 }));
    }
    stack
}

fn set_archived(stack: &Stack, metadata: Value) {
    let mut data = stack.data.lock().unwrap();
    data.sessions.get_mut("s1").unwrap()["metadata"] = metadata;
}

/// Archived so long ago that `left_ms` of the undo time are left.
fn archive_with(stack: &Stack, left_ms: i64) {
    let at = AgentMessage::now_ms() - mark::UNDO_MS + left_ms;
    set_archived(stack, json!({ "archived_at": at }));
}

fn put_turn(stack: &Stack, session_id: &str, status: &str) {
    stack.data.lock().unwrap().state.insert(
        (TURN_SCOPE.into(), session_id.into()),
        json!({
            "session_id": session_id, "turn_id": "t_last", "status": status,
            "step": 1, "turn_count": 1, "depth": 0,
            "options": { "model": "fake", "max_turns": 16, "functions": { "allow": ["*"] } },
            "created_at": 1, "updated_at": 1
        }),
    );
}

fn store(stack: &Stack, binding: &Binding) {
    stack.data.lock().unwrap().state.insert(
        (BINDING_SCOPE.into(), binding.id.clone()),
        serde_json::to_value(binding).unwrap(),
    );
}

async fn stored(stack: &Stack) -> Vec<String> {
    let mut ids: Vec<String> = stack
        .deps
        .bindings()
        .await
        .list()
        .await
        .unwrap()
        .into_iter()
        .map(|binding| binding.id)
        .collect();
    ids.sort();
    ids
}

async fn deliver(stack: &Stack, binding: &str) -> DeliverResult {
    deliver_event(stack, binding, json!({ "tick": 1 })).await
}

async fn deliver_event(stack: &Stack, binding: &str, event: Value) -> DeliverResult {
    let metadata = Some(json!({ "__binding": binding }));
    observer_deliver::handle(&stack.deps, event, metadata, None)
        .await
        .unwrap()
}

fn turn(stack: &Stack, session_id: &str) -> Value {
    stack.data.lock().unwrap().state[&(TURN_SCOPE.to_string(), session_id.to_string())].clone()
}

/// The entry ids of the messages (not the records) appended to `session_id`.
fn messages(stack: &Stack, session_id: &str) -> Vec<String> {
    stack
        .appended(session_id)
        .iter()
        .filter(|entry| !entry["message"].is_null())
        .map(|entry| entry["entry_id"].as_str().unwrap().to_string())
        .collect()
}

fn recorded(stack: &Stack, session_id: &str, entry_id: &str) -> bool {
    stack
        .appended(session_id)
        .iter()
        .any(|entry| entry["entry_id"] == entry_id)
}

async fn wait_for(what: &str, done: impl Fn() -> bool) {
    for _ in 0..3_000 {
        if done() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {what}");
}

// Prevents: a call already on its way when the conversation was archived, or
// an archive no event told of, starting a turn in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delivery_to_an_archived_conversation_ends_the_observer_and_starts_no_turn() {
    for owner in ["s1", "sub", "side"] {
        let stack = stack(true).await;
        store(&stack, &observer("sub_1", owner));

        let result = deliver(&stack, "sub_1").await;

        assert!(!result.delivered, "{owner}: {result:?}");
        assert_eq!(result.gate.as_deref(), Some("archived"), "{owner}");
        assert!(stored(&stack).await.is_empty(), "{owner}");
        wait_for("the message", || !messages(&stack, owner).is_empty()).await;
        assert_eq!(messages(&stack, owner), ["e_archived_sub_1"], "{owner}");
        assert!(recorded(&stack, owner, "e_obsarchived_sub_1"), "{owner}");
        assert_eq!(turn(&stack, owner)["turn_id"], "t_last", "{owner}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delivery_to_an_active_conversation_still_starts_its_turn() {
    let stack = stack(false).await;
    store(&stack, &observer("sub_1", "s1"));

    let result = deliver(&stack, "sub_1").await;

    assert!(result.delivered, "{result:?}");
    assert_eq!(stored(&stack).await, ["sub_1"]);
    assert_ne!(turn(&stack, "s1")["turn_id"], "t_last");
}

// Prevents: ending what the archived conversation does not observe to notify
// itself, or another conversation's observers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pass_ends_only_what_notifies_the_archived_conversation() {
    let stack = stack(true).await;
    let mut call = observer("call", "s1");
    call.target = BindingTarget::new("state::set");
    let mut elsewhere = observer("elsewhere", "s1");
    elsewhere.target.payload = Some(json!({ "session_id": "other" }));
    let mut claimed = once("claimed", "s1");
    claimed.fires = 1;
    let report = crate::child_report::tests::report_binding(
        "cr_report",
        "s1",
        "sub",
        crate::child_report::Mode::All,
    );
    let all = vec![
        observer("root", "s1"),
        observer("sub", "sub"),
        observer("side", "side"),
        call,
        elsewhere,
        claimed,
        report,
        observer("other", "other"),
    ];
    for binding in &all {
        store(&stack, binding);
    }

    let rest = end_archived(&stack.deps, all).await;

    let rest: Vec<&str> = rest.iter().map(|binding| binding.id.as_str()).collect();
    let kept = ["call", "elsewhere", "claimed", "cr_report", "other"];
    assert_eq!(rest, kept);
    let mut kept = kept.map(str::to_string);
    kept.sort();
    assert_eq!(stored(&stack).await, kept);
}

// Prevents: a second archive (or a second pass) telling the conversation again,
// and a conversation that is not told which of its observers go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_binding_pass_ends_them_once_and_tells_once() {
    let stack = stack(true).await;
    store(&stack, &observer("sub_1", "s1"));
    store(&stack, &observer("sub_2", "s1"));
    let mut call = observer("sub_3", "s1");
    call.target = BindingTarget::new("state::set");
    store(&stack, &call);

    crate::bindings::expiry::sweep(&stack.deps).await;
    crate::bindings::expiry::sweep(&stack.deps).await;

    assert_eq!(stored(&stack).await, ["sub_3"]);
    wait_for("the message", || !messages(&stack, "s1").is_empty()).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let told = messages(&stack, "s1");
    assert_eq!(told, ["e_archived_sub_1"], "one message for both");
    let entries = json!(stack.appended("s1")).to_string();
    assert!(
        entries.contains("calls `state::set` (id sub_3)"),
        "{entries}"
    );
}

// Prevents: an observer past its deadline (the harness was down) starting a
// turn with its expiry notice in a conversation archived meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_overdue_observer_of_an_archived_conversation_sends_no_expiry_notice() {
    let stack = stack(true).await;
    let mut overdue = once("sub_1", "s1");
    overdue.lifecycle.expires_at = Some(1);
    store(&stack, &overdue);

    crate::bindings::expiry::sweep(&stack.deps).await;

    wait_for("the message", || !messages(&stack, "s1").is_empty()).await;
    assert_eq!(messages(&stack, "s1"), ["e_archived_sub_1"]);
    assert_eq!(turn(&stack, "s1")["turn_id"], "t_last");
}

// Prevents: a conversation archived by mistake and brought back at once
// losing its observers to the late event.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversation_unarchived_before_the_pass_keeps_its_observers() {
    let stack = stack(true).await;
    store(&stack, &observer("sub_1", "s1"));
    set_archived(&stack, json!({}));

    on_session_archived(&stack.deps, SessionArchivedEvent::default())
        .await
        .unwrap();
    crate::bindings::expiry::sweep(&stack.deps).await;

    assert_eq!(stored(&stack).await, ["sub_1"]);
}

// Prevents: a session store that is briefly away costing every conversation
// its observers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreadable_session_ends_nothing() {
    let stack = stack(true).await;
    let binding = observer("sub_1", "s1");
    store(&stack, &binding);
    stack.data.lock().unwrap().fail_session_get = true;

    let stopped = stops_delivery(&stack.deps, &binding, &json!({ "tick": 1 })).await;
    assert_eq!(stopped, None);
    assert_eq!(end_archived(&stack.deps, vec![binding]).await.len(), 1);
    assert_eq!(stored(&stack).await, ["sub_1"]);
}

// Prevents: a conversation that waited on its observer staying unfinished for
// good, and with it whoever waits for its end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_exchange_that_waited_on_the_observer_ends() {
    let stack = stack(true).await;
    store(&stack, &once("sub_1", "s1"));

    crate::bindings::expiry::sweep(&stack.deps).await;

    wait_for("the end of the exchange", || {
        turn(&stack, "s1")["exchange_finished"] == true
    })
    .await;
    assert_eq!(turn(&stack, "s1")["turn_id"], "t_last");
    assert_eq!(turn(&stack, "s1")["status"], "cancelled");
}

// Prevents: the message about the ended observers making a running turn go on
// for another model call, or start the next one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_running_turn_gets_the_record_only() {
    let stack = stack(true).await;
    put_turn(&stack, "s1", "running");

    report(&stack.deps, "s1", &[observer("sub_1", "s1")]).await;

    assert!(recorded(&stack, "s1", "e_obsarchived_sub_1"));
    assert!(messages(&stack, "s1").is_empty());
    let queued = crate::state::list_queued(&stack.deps.iii, "s1", 1000)
        .await
        .unwrap();
    assert!(queued.is_empty());
    assert_eq!(turn(&stack, "s1")["turn_id"], "t_last");
    assert_eq!(turn(&stack, "s1")["status"], "running");
}

// Prevents: a transcript that says an agent was told what it never reads.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_harnesss_conversation_gets_the_record_only() {
    let stack = stack(true).await;
    stack.data.lock().unwrap().sessions.get_mut("s1").unwrap()["harness"] = json!("acp-fake");

    report(&stack.deps, "s1", &[observer("sub_1", "s1")]).await;

    assert!(recorded(&stack, "s1", "e_obsarchived_sub_1"));
    assert!(messages(&stack, "s1").is_empty());
}

// Prevents: a notice about an observer starting a turn in the archived
// conversation, and one left out leaving what waited on the observer open.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_observer_notice_is_not_sent_to_an_archived_conversation() {
    for (archived, sent) in [(true, false), (false, true)] {
        let stack = stack(archived).await;
        inject_notice(
            &stack.deps,
            &once("sub_1", "s1"),
            AgentMessage::user_text("[notification] binding sub_1 was RETIRED"),
            "e_stalespawn_sub_1",
        )
        .await
        .unwrap();
        assert_eq!(messages(&stack, "s1").len(), usize::from(sent));
        assert_eq!(turn(&stack, "s1")["turn_id"] != "t_last", sent);
        assert_eq!(turn(&stack, "s1")["exchange_finished"] == true, archived);
    }
}

// Prevents: an agent told it observes, and its observer removed right after.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_archived_conversation_cannot_observe_to_notify_itself() {
    let stack = stack(true).await;
    let request = serde_json::from_value(json!({
        "session_id": "s1", "function_id": "state::on-changed",
    }))
    .unwrap();

    let error = crate::functions::observe::direct_observe(&stack.deps, request)
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("this conversation is archived"), "{error}");
    assert!(stored(&stack).await.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_numeric_mark_counts_and_a_cycle_ends_the_walk() {
    let stack = stack(false).await;
    for (mark, archived) in [
        (json!(1.5e12), true),
        (json!("yesterday"), false),
        (Value::Null, false),
    ] {
        set_archived(&stack, json!({ "archived_at": mark }));
        assert_eq!(is_archived(&stack.deps, "side").await, archived);
    }
    set_archived(&stack, json!({ "parent_session_id": "side" }));
    assert!(!is_archived(&stack.deps, "side").await);
}

#[test]
fn the_message_names_what_ended_and_that_it_does_not_come_back() {
    let mut unlabeled = observer("sub_2", "s1");
    unlabeled.target.payload = None;
    let text = ended_text(&[observer("sub_1", "s1"), unlabeled], &[]);
    assert!(
        text.starts_with("[notification] this conversation was archived"),
        "{text}"
    );
    assert!(
        text.contains("`cron::on-tick` (every hour), `cron::on-tick`."),
        "{text}"
    );
    assert!(
        text.contains("unarchiving does not bring them back"),
        "{text}"
    );
    assert!(!text.contains("go on"), "{text}");
}
