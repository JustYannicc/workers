//! Calls of a foreign chat's agent over the isolated foreign-turn stack: the
//! chat `s1` runs in `acp-fake`, in the folder `/work`, and `mcp-server`
//! makes its calls.
use super::*;
use crate::chat_key::tests::{
    chat_with_key, connect_workers, context, digest, end_turn, listener, mcp,
};
use crate::chat_tools::store::{Row, Step};
use crate::functions::ext_turn::tests::{NO_REPLY, Stack, foreign_session, start, stop_req};
use crate::functions::ext_turn::{self, ExtTurnRecord};
use crate::functions::function_resolve;
use crate::hooks::{APPROVAL_GATE_ID, HookPoint};
use crate::types::turn::TurnStatus;

mod allowed;
mod copied;
mod named;
mod released;

const WATCH: &str = crate::filesystem_scope::FILESYSTEM_ACCESS_WATCH_ID;

fn answers(stack: &Stack, function: &str, answers: Value) {
    let answers = answers.as_array().unwrap().clone();
    let mut data = stack.data.lock().unwrap();
    data.answers.insert(function.into(), answers);
}

/// A stack with a gate that answers `decision` to every call.
async fn gated(decision: &str) -> Stack {
    let stack = Stack::with_approval_gate().await.with_fake_worker().await;
    answers(&stack, APPROVAL_GATE_ID, json!([{ "decision": decision }]));
    answers(&stack, "shell::exec", json!([{ "stdout": "ran" }]));
    stack
}

async fn ungated() -> Stack {
    let stack = Stack::new().await.with_fake_worker().await;
    answers(&stack, "shell::exec", json!([{ "stdout": "ran" }]));
    stack
}

fn request(call_id: &str, function_id: &str, arguments: Value) -> CallRequest {
    CallRequest {
        key_digest: Some(digest('a')),
        function_id: function_id.into(),
        namespace: None,
        arguments,
        description: "List the files".into(),
        call_id: call_id.into(),
        wait_ms: Some(5_000),
    }
}

async fn exec(stack: &Stack, call_id: &str, wait_ms: u64) -> Result<Answer, HarnessError> {
    let mut req = request(call_id, "shell::exec", json!({ "command": "ls" }));
    req.wait_ms = Some(wait_ms);
    call(&stack.deps, req, &mcp()).await
}

async fn ask_again(stack: &Stack, call_id: &str) -> Result<Answer, HarnessError> {
    let req = ResultRequest {
        key_digest: Some(digest('a')),
        call_id: call_id.into(),
        wait_ms: Some(5_000),
    };
    result(&stack.deps, req, &mcp()).await
}

/// What `approval::resolve` sends for a decision.
async fn decide(stack: &Stack, call_id: &str, turn: &str, allow: bool) -> bool {
    let mut req = json!({
        "session_id": "s1", "turn_id": turn, "function_call_id": call_id, "action": "execute",
    });
    if !allow {
        req["action"] = json!("deliver");
        req["is_error"] = json!(true);
        req["content"] = json!([{ "type": "text", "text": "The person said no." }]);
        req["details"] = json!({ "status": "denied", "denied_by": "user" });
    }
    let req = serde_json::from_value(req).unwrap();
    function_resolve::handle(&stack.deps, req)
        .await
        .unwrap()
        .resolved
}

fn ran(stack: &Stack) -> usize {
    stack.calls("shell::exec").len()
}

fn waiting(call_id: &str) -> Answer {
    Answer::Waiting {
        call_id: call_id.into(),
    }
}

fn is_done(answer: &Answer) -> bool {
    matches!(answer, Answer::Done { is_error: false, details, .. } if details["stdout"] == "ran")
}

/// It ran, and its answer is gone.
fn is_lost(answer: &Answer) -> bool {
    matches!(answer, Answer::Done { is_error: true, details, .. } if details["error"] == "answer_lost")
}

fn reason(answer: Answer) -> String {
    match answer {
        Answer::Denied { reason } => reason,
        other => panic!("not denied: {other:?}"),
    }
}

fn code<T: std::fmt::Debug>(result: Result<T, HarnessError>) -> String {
    result.unwrap_err().rejected_code().unwrap_or_default()
}

async fn step(stack: &Stack, call_id: &str) -> Step {
    let row: Option<Row> = store::get(&stack.deps, "s1", call_id).await.unwrap();
    row.unwrap().step
}

// Prevents: a held call that never runs once allowed, or runs once per click.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_call_runs_once_after_an_allow() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    assert_eq!(exec(&stack, "c1", 300).await.unwrap(), waiting("c1"));
    assert_eq!(ran(&stack), 0);
    let asked = &stack.calls(APPROVAL_GATE_ID)[0];
    assert_eq!(asked["session_id"], "s1");
    assert_eq!(asked["turn_id"], turn.as_str());
    assert_eq!(asked["call"]["id"], "c1");
    assert_eq!(asked["call"]["function_id"], "shell::exec");
    assert_eq!(asked["call"]["description"], "List the files");

    // Of another turn: no answer to this call.
    assert!(!decide(&stack, "c1", "t_other", true).await);
    let (first, second) = tokio::join!(
        decide(&stack, "c1", &turn, true),
        decide(&stack, "c1", &turn, true)
    );
    assert!(first ^ second, "one release takes the call");
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert!(!decide(&stack, "c1", &turn, true).await);
    assert!(is_done(&exec(&stack, "c1", 5_000).await.unwrap()));
    assert_eq!(ran(&stack), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_call_never_runs_after_a_deny() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "c1", 300).await.unwrap();
    assert!(decide(&stack, "c1", &turn, false).await);
    assert!(!decide(&stack, "c1", &turn, true).await);
    let denied = reason(ask_again(&stack, "c1").await.unwrap());
    assert_eq!(denied, "The person said no.");
    assert_eq!(ran(&stack), 0);
}

/// The same chat after its harness started again, with no gate bound.
async fn without_gate(stack: &Stack) -> Stack {
    let later = ungated().await;
    foreign_session(&later);
    connect_workers(&later);
    let state = stack.data.lock().unwrap().state.clone();
    later.data.lock().unwrap().state = state;
    later
}

// Prevents: a call nobody is asked about. An agent whose key was registered
// under the gate may have switched its own question off.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_registered_under_the_gate_calls_nothing_without_it() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "held", 300).await.unwrap();
    let later = without_gate(&stack).await;
    let refused = reason(exec(&later, "new", 5_000).await.unwrap());
    assert!(refused.contains("approval gate"), "{refused}");
    decide(&later, "held", &turn, true).await;
    reason(ask_again(&later, "held").await.unwrap());
    assert_eq!(ran(&later), 0);
}

// Prevents: a stack that never had a gate losing the functions.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_registered_without_a_gate_works_without_one() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    let later = without_gate(&stack).await;
    assert!(is_done(&exec(&later, "c1", 5_000).await.unwrap()));
    assert_eq!(ran(&later), 1);
}

// Prevents: a call that passes because the gate failed, or was not asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_answer_of_a_bound_gate_nothing_runs() {
    let stack = gated("deny").await;
    chat_with_key(&stack, &digest('a')).await;
    reason(exec(&stack, "denied", 5_000).await.unwrap());
    // No answer for it: the stack's engine then answers an error.
    stack.data.lock().unwrap().answers.remove(APPROVAL_GATE_ID);
    reason(exec(&stack, "failed", 5_000).await.unwrap());
    assert_eq!(stack.calls(APPROVAL_GATE_ID).len(), 2);
    assert_eq!(ran(&stack), 0);

    answers(
        &stack,
        APPROVAL_GATE_ID,
        json!([{ "decision": "continue" }]),
    );
    assert!(is_done(&exec(&stack, "allowed", 5_000).await.unwrap()));
    assert_eq!(ran(&stack), 1);
}

// Prevents: a client's retry running the function again, at the same time,
// later, or in the chat's next turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_call_id_runs_once() {
    let stack = ungated().await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let (a, b) = tokio::join!(exec(&stack, "c1", 5_000), exec(&stack, "c1", 5_000));
    assert!(is_done(&a.unwrap()) && is_done(&b.unwrap()));
    assert!(is_done(&exec(&stack, "c1", 5_000).await.unwrap()));

    let other = request("c1", "shell::exec", json!({ "command": "rm" }));
    let other = call(&stack.deps, other, &mcp()).await;
    assert_eq!(code(other), "tools.call_id_taken");

    end_turn(&stack, &turn).await;
    start(&stack, "again").await;
    let later = exec(&stack, "c1", 5_000).await.unwrap();
    assert!(is_lost(&later), "{later:?}");
    assert_eq!(ran(&stack), 1);
}

// Prevents: a call without a proof, with two, or after its turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_needs_one_proof_and_a_running_turn() {
    let stack = ungated().await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let shell = listener(context("s1", &digest('a')));
    let both = request("c1", "shell::exec", json!({}));
    assert_eq!(
        code(call(&stack.deps, both.clone(), &shell).await),
        "chat_key.refused"
    );
    let mut none = both.clone();
    none.key_digest = None;
    assert_eq!(
        code(call(&stack.deps, none.clone(), &mcp()).await),
        "chat_key.refused"
    );
    assert_eq!(ran(&stack), 0);
    let done = call(&stack.deps, none, &shell).await.unwrap();
    assert!(is_done(&done));

    end_turn(&stack, &turn).await;
    assert_eq!(code(exec(&stack, "c2", 5_000).await), "chat_key.no_turn");
    assert_eq!(code(ask_again(&stack, "c1").await), "chat_key.no_turn");
    assert_eq!(ran(&stack), 1);
}

// Prevents: a chat named in the input, which any caller could write.
#[test]
fn no_input_names_a_chat_or_a_context() {
    let req: CallRequest = serde_json::from_value(json!({
        "function_id": "f", "arguments": {}, "description": "d", "call_id": "c",
        "session_id": "s1", "context": context("s1", &digest('a')),
        "caller": { "context": context("s1", &digest('a')) },
    }))
    .unwrap();
    assert!(req.key_digest.is_none());
    assert!(Caller::current().context.is_none());
}

// Prevents: an agent answering its own approval, making a key, or driving
// another agent's turn, with a policy that allows everything.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_controls_are_closed_before_the_gate_is_asked() {
    let stack = gated("continue").await;
    chat_with_key(&stack, &digest('a')).await;
    let closed = [
        "approval::resolve",
        "approval::set-mode",
        crate::chat_key::REGISTER_ID,
        crate::chat_key::CHECK_ID,
        CALL_ID,
        RESULT_ID,
        "acp-fake::harness::turn",
        "claude-code::harness::answer",
        crate::functions::ext_turn::REPORT_ID,
        crate::functions::ext_turn::ASK_OPEN_ID,
        crate::functions::FUNCTION_RESOLVE_ID,
        crate::functions::FUNCTION_CALL_ID,
        "harness::on-turn-completed",
        "harness::filesystem::grant",
        "harness::stop",
        "harness::a-later-one",
        // iii's own agent's, each with what to do instead.
        crate::functions::SPAWN_ID,
        crate::functions::ASK_ID,
        crate::ask_store::WITHDRAW_ID,
        crate::todo::TODO_ID,
        crate::agent_extend::EXTEND_ID,
    ];
    for (at, id) in closed.into_iter().enumerate() {
        let before = stack.calls(id).len();
        for namespace in [None, Some("elsewhere".to_string())] {
            let call_id = format!("c{at}-{}", namespace.is_some());
            let mut req = request(&call_id, id, json!({}));
            req.namespace = namespace;
            let answer = call(&stack.deps, req, &mcp()).await.unwrap();
            assert!(matches!(answer, Answer::Denied { .. }), "{id}: {answer:?}");
        }
        assert_eq!(stack.calls(id).len(), before, "{id} was called");
    }
    let to_itself = json!({ "session_id": "s1", "message": "go on" });
    let to_itself = request("send", "harness::send", to_itself);
    reason(call(&stack.deps, to_itself, &mcp()).await.unwrap());
    let validator = json!({ "function_id": crate::hooks::ON_POST_TURN_FN });
    let validator = request("validator", "harness::observe", validator);
    reason(call(&stack.deps, validator, &mcp()).await.unwrap());
    assert!(stack.calls(APPROVAL_GATE_ID).is_empty());
}

// Prevents: a call allowed after the person stopped the turn, and a Stop
// that waits for the call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stopped_turn_withdraws_its_waiting_calls() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let request = exec(&stack, "c1", 20_000);
    let stop = async {
        while !matches!(
            store::get(&stack.deps, "s1", "c1").await.unwrap(),
            Some(Row {
                step: Step::Held { .. },
                ..
            })
        ) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        ext_turn::stop(&stack.deps, &stop_req(None)).await.unwrap()
    };
    let both = async { tokio::join!(request, stop) };
    let (answer, _) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the stop ends the wait");
    assert!(reason(answer.unwrap()).contains("did not run"));
    assert!(!decide(&stack, "c1", &turn, true).await);
    assert_eq!(ran(&stack), 0);
}

// Prevents: a function that never answers holding the session lock, which a
// Stop, a steer and the turn's end all take.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_running_function_holds_no_session_lock() {
    let stack = ungated().await;
    answers(&stack, "shell::exec", json!([NO_REPLY]));
    let turn = chat_with_key(&stack, &digest('a')).await;
    assert_eq!(exec(&stack, "c1", 300).await.unwrap(), waiting("c1"));
    assert_eq!(step(&stack, "c1").await, Step::Running);
    assert!(stack.deps.locks.try_guard("s1").is_some());
    end_turn(&stack, &turn).await;
    assert_eq!(step(&stack, "c1").await, Step::Over { ran: true });
    let ended = stack.calls(crate::events::ON_TURN_COMPLETED_FN);
    assert_eq!(ended.last().unwrap()["turn_id"], turn.as_str());
}

/// The harness starts again on the same state.
fn restart(stack: &mut Stack) {
    stack.deps.chat_calls = Calls::default();
}

// Prevents: a restart losing a held call, or running one again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_keeps_a_held_call_and_repeats_none() {
    let mut stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "held", 300).await.unwrap();
    let held = store::get(&stack.deps, "s1", "held")
        .await
        .unwrap()
        .unwrap();
    for (id, at) in [
        ("running", Step::Running),
        ("checking", Step::Checking { ran: false }),
    ] {
        let row = Row {
            call_id: id.into(),
            ..held.at(at)
        };
        assert!(store::create(&stack.deps, &row).await.unwrap().is_none());
    }
    restart(&mut stack);

    assert!(is_lost(&ask_again(&stack, "running").await.unwrap()));
    reason(ask_again(&stack, "checking").await.unwrap());
    assert_eq!(ran(&stack), 0);
    assert!(decide(&stack, "held", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "held").await.unwrap()));
    assert!(!decide(&stack, "held", &turn, true).await);
    assert_eq!(ran(&stack), 1);

    exec(&stack, "late", 300).await.unwrap();
    // The turn ended while the harness was away.
    let live = stack.record("s1").await;
    let ended = ExtTurnRecord {
        status: TurnStatus::Completed,
        ..live.clone()
    };
    ext_turn::swap_record(&stack.deps, Some(&live), Some(&ended))
        .await
        .unwrap();
    restart(&mut stack);
    assert!(!decide(&stack, "late", &turn, true).await);
    assert_eq!(ran(&stack), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_over_the_harness_cap_is_capped() {
    let stack = ungated().await;
    answers(
        &stack,
        "shell::exec",
        json!([{ "stdout": "x".repeat(300_000) }]),
    );
    chat_with_key(&stack, &digest('a')).await;
    let Answer::Done { details, .. } = exec(&stack, "c1", 5_000).await.unwrap() else {
        panic!("it ran");
    };
    assert!(details["result_capped"].is_object(), "{details}");
}

// Prevents: a call that asked for a folder it may not reach staying stuck:
// the hold after the function is released with the folder the person gave.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hold_after_the_function_runs_it_again_once_allowed() {
    let stack = Stack::with_hooks(&[
        (HookPoint::PreCall, APPROVAL_GATE_ID),
        (HookPoint::PostCall, WATCH),
    ])
    .await
    .with_fake_worker()
    .await;
    answers(
        &stack,
        APPROVAL_GATE_ID,
        json!([{ "decision": "continue" }]),
    );
    let watch = json!([{ "decision": "hold" }, { "decision": "continue" }]);
    answers(&stack, WATCH, watch);
    answers(
        &stack,
        "shell::exec",
        json!([{ "error": "outside" }, { "stdout": "ran" }]),
    );
    let turn = chat_with_key(&stack, &digest('a')).await;
    assert_eq!(exec(&stack, "c1", 500).await.unwrap(), waiting("c1"));
    assert!(matches!(
        step(&stack, "c1").await,
        Step::Held { ran: true, .. }
    ));
    assert!(decide(&stack, "c1", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert_eq!(ran(&stack), 2);
}
