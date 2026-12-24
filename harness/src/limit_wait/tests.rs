//! Chats at a usage limit over the isolated SDK transport of
//! `ext_turn_tests.rs`: a harness of its own that can run a failed answer
//! again, and iii's loop. The rules are in `decide_tests.rs`, the loop is in
//! `run_tests.rs`.
use super::*;
use crate::deps::Deps;
use crate::functions::ext_turn::report;
use crate::functions::ext_turn::tests::{Stack, report_req, start, stop_req};
use crate::types::message::AgentMessage;
use crate::types::turn::{TurnFailure, TurnFailureDetails, TurnRecord, TurnStatus};
use serde_json::json;

pub(super) const TURN: &str = "agent::harness::turn";
pub(super) const HOUR: i64 = 3_600_000;

pub(super) async fn set_carry_on(deps: &Deps, carry_on: bool) {
    let mut cfg = (*deps.cfg().await).clone();
    cfg.limits.carry_on = carry_on;
    *deps.config.write().await = Arc::new(cfg);
}

fn describe(stack: &Stack, capabilities: Value) {
    let mut data = stack.data.lock().unwrap();
    data.harness = json!("agent");
    data.describe.insert(
        "agent".into(),
        json!({ "id": "agent", "name": "Agent", "worker": "agent-worker", "state": "ready",
            "capabilities": capabilities }),
    );
}

/// Sessions that run in another harness, the setting on.
pub(super) async fn agent() -> Stack {
    let stack = Stack::new()
        .await
        .with_registry(&["agent::harness::describe", TURN])
        .await;
    describe(
        &stack,
        json!({ "stop": true, "retry": true, "compact": true }),
    );
    set_carry_on(&stack.deps, true).await;
    stack
}

pub(super) async fn end(stack: &Stack, session_id: &str, turn_id: &str, how: Value) {
    let mut body = json!({ "session_id": session_id, "turn_id": turn_id, "kind": "completed" });
    let how = how.as_object().unwrap().clone();
    body.as_object_mut().unwrap().extend(how);
    assert!(report(&stack.deps, report_req(body)).await.unwrap().ok);
}

pub(super) fn at_limit(resets_at_ms: i64) -> Value {
    json!({ "status": "failed", "reason": "usage limit",
        "failure": { "code": "llm.usage_limit", "retryable": false,
            "details": { "usage_limit": true, "window": "five_hour",
                "resets_at_ms": resets_at_ms } } })
}

/// `s1` sent a message whose answer hit the limit, back in an hour: its turn.
pub(super) async fn hit(stack: &Stack) -> String {
    let turn = start(stack, "hello").await;
    end(stack, "s1", &turn, at_limit(AgentMessage::now_ms() + HOUR)).await;
    turn
}

pub(super) async fn stored(stack: &Stack, session_id: &str) -> Option<Wait> {
    store::get(&stack.deps, session_id).await.unwrap()
}

pub(super) async fn state(stack: &Stack) -> Option<WaitState> {
    stored(stack, "s1").await.map(|wait| wait.shown.state)
}

/// The time the chat waits for was `ago` ms ago.
pub(super) async fn came(stack: &Stack, session_id: &str, ago: i64) {
    let due = AgentMessage::now_ms() - ago;
    store::update(&stack.deps, session_id, |wait| {
        let mut wait = wait.cloned().unwrap();
        wait.shown.due_at_ms = Some(due);
        wait.shown.last_tried_at_ms = None;
        Ok(Some(wait))
    })
    .await
    .unwrap();
}

pub(super) fn limit_failure(resets_at_ms: Option<u64>) -> TurnFailure {
    TurnFailure {
        code: crate::accounts::USAGE_LIMIT_CODE.into(),
        retryable: false,
        details: Some(TurnFailureDetails {
            usage_limit: true,
            window: Some("week".into()),
            resets_at_ms,
            account: None,
        }),
    }
}

// Prevents: "stopped" on screen and a start underneath, and a setting that
// brings back what the person stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_ends_the_wait_and_the_setting_does_not_bring_it_back() {
    let stack = agent().await;
    let turn = hit(&stack).await;
    crate::functions::stop::handle(&stack.deps, stop_req(Some("another")))
        .await
        .unwrap();
    assert_eq!(state(&stack).await, Some(WaitState::Waiting));
    crate::functions::stop::handle(&stack.deps, stop_req(None))
        .await
        .unwrap();
    assert_eq!(state(&stack).await, Some(WaitState::Off));
    let refused = starting(&stack.deps, "s1", Trier::Harness).await;
    assert!(refused.is_err(), "the loop's start loses to the press");
    setting_changed(&stack.deps, true).await;
    assert_eq!(state(&stack).await, Some(WaitState::Off));

    // The person can still ask for it, and then the setting has no say.
    let asked = CarryOnRequest {
        session_id: "s1".into(),
        turn_id: turn,
    };
    let wait = carry_on(&stack.deps, asked).await.unwrap();
    assert_eq!((wait.state, wait.by), (WaitState::Waiting, AskedBy::Person));
    assert_eq!(wait.due_at_ms, wait.resets_at_ms);
    setting_changed(&stack.deps, false).await;
    assert_eq!(state(&stack).await, Some(WaitState::Waiting));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_setting_reaches_the_chats_that_stand_at_a_limit() {
    let stack = agent().await;
    set_carry_on(&stack.deps, false).await;
    hit(&stack).await;
    assert_eq!(state(&stack).await, Some(WaitState::Off));
    setting_changed(&stack.deps, true).await;
    assert_eq!(state(&stack).await, Some(WaitState::Waiting));
    setting_changed(&stack.deps, false).await;
    assert_eq!(state(&stack).await, Some(WaitState::Off));
    // One whose limit is back already does not start by it.
    store::update(&stack.deps, "s1", |wait| {
        let mut wait = wait.cloned().unwrap();
        wait.shown.resets_at_ms = Some(AgentMessage::now_ms() - 1);
        Ok(Some(wait))
    })
    .await
    .unwrap();
    setting_changed(&stack.deps, true).await;
    assert_eq!(state(&stack).await, Some(WaitState::Off));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_functions_answer_what_the_chat_does() {
    let stack = agent().await;
    let dont = || {
        let session_id = "s1".to_string();
        dont_wait(&stack.deps, DontWaitRequest { session_id })
    };
    let carry = |turn_id: &str| {
        let (session_id, turn_id) = ("s1".to_string(), turn_id.to_string());
        let request = CarryOnRequest {
            session_id,
            turn_id,
        };
        carry_on(&stack.deps, request)
    };
    let code = |error: crate::error::HarnessError| error.rejected_code().unwrap();
    assert_eq!(dont().await.unwrap(), None);
    assert_eq!(code(carry("t").await.unwrap_err()), "limit_changed");

    let turn = hit(&stack).await;
    let off = dont().await.unwrap();
    assert_eq!(off.as_ref().unwrap().state, WaitState::Off);
    assert_eq!(dont().await.unwrap(), off, "safe to repeat");
    let listed = list(&stack.deps, LimitsListRequest::default())
        .await
        .unwrap();
    assert_eq!(listed.waits, [off.unwrap()]);
    let other = LimitsListRequest {
        session_id: Some("s2".into()),
    };
    assert!(list(&stack.deps, other).await.unwrap().waits.is_empty());

    assert_eq!(code(carry("old").await.unwrap_err()), "limit_changed");
    carry(&turn).await.unwrap();
    store::update(&stack.deps, "s1", |wait| {
        let mut wait = wait.cloned().unwrap();
        wait.shown.resets_at_ms = Some(AgentMessage::now_ms() - 1);
        Ok(Some(wait))
    })
    .await
    .unwrap();
    assert_eq!(code(carry(&turn).await.unwrap_err()), "limit_is_back");
}

// Prevents: a promise a harness can't keep.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_harness_without_retry_only_says_when_the_limit_is_back() {
    let stack = agent().await;
    describe(&stack, json!({ "stop": true }));
    let turn_id = hit(&stack).await;
    let wait = stored(&stack, "s1").await.unwrap().shown;
    assert_eq!((wait.state, wait.can_carry_on), (WaitState::Off, false));
    let asked = CarryOnRequest {
        session_id: "s1".into(),
        turn_id,
    };
    let refused = carry_on(&stack.deps, asked).await.unwrap_err();
    assert_eq!(
        refused.rejected_code().as_deref(),
        Some("unsupported_by_harness")
    );
}

// Prevents: a `/compact` that hits the limit, and then runs again for hours.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compaction_at_the_limit_waits_for_nothing() {
    let stack = agent().await;
    let turn = start(&stack, "/compact").await;
    let resets = AgentMessage::now_ms() + HOUR;
    end(&stack, "s1", &turn, at_limit(resets)).await;
    assert_eq!(state(&stack).await, None);

    // One in a chat that already waits for an answer leaves it waiting.
    hit(&stack).await;
    let before = stored(&stack, "s1").await.unwrap().shown;
    let turn = start(&stack, "/compact").await;
    end(&stack, "s1", &turn, at_limit(resets + HOUR)).await;
    let after = stored(&stack, "s1").await.unwrap().shown;
    assert_eq!(
        (after.state, after.due_at_ms),
        (before.state, before.due_at_ms)
    );
    assert_eq!((after.turn_id, after.trying), (turn, None));
}

pub(super) fn failed_at_limit(session_id: &str, turn_id: &str) -> TurnRecord {
    let mut record = crate::types::turn::tests::record();
    record.session_id = session_id.into();
    record.turn_id = turn_id.into();
    record.status = TurnStatus::Failed;
    record.updated_at = AgentMessage::now_ms() + 1;
    record.exchange_finished = true;
    let resets_at_ms = u64::try_from(AgentMessage::now_ms() + HOUR).ok();
    record.failure = Some(limit_failure(resets_at_ms));
    record
}

pub(super) async fn put_turn(stack: &Stack, record: &TurnRecord) {
    crate::state::put_turn(&stack.deps.iii, record, 1000)
        .await
        .unwrap();
}

// Prevents: a parent told at every refused try that its sub-agent failed, or
// never told that it no longer waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_chat_above_hears_once_when_the_sub_agent_no_longer_waits() {
    let stack = agent().await;
    let link = crate::types::turn::ParentLink {
        session_id: "s1".into(),
        turn_id: "e_spawn_1".into(),
        function_call_id: "c1".into(),
    };
    crate::child_report::add_report(&stack.deps, &link, None, "c1", "Reader")
        .await
        .unwrap();
    let mut child = failed_at_limit("c1", "t_c1");
    child.display_parent_session_id = Some("s1".into());
    put_turn(&stack, &child).await;
    turn_ended(&stack.deps, &child).await;

    let id = crate::ids::child_report_binding_id("e_spawn_1", "c1");
    let held = crate::child_report::catch_up(&stack.deps, &id)
        .await
        .unwrap();
    assert!(!held.delivered, "{held:?}");
    assert!(stack.calls(TURN).is_empty());

    let session_id = "c1".to_string();
    dont_wait(&stack.deps, DontWaitRequest { session_id })
        .await
        .unwrap();
    let told = crate::child_report::catch_up(&stack.deps, &id)
        .await
        .unwrap();
    assert!(told.delivered, "{told:?}");
    assert!(
        crate::child_report::catch_up(&stack.deps, &id)
            .await
            .is_none()
    );
}
