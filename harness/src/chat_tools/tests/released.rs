//! The release of a held call, when something around it changed or failed.
use super::*;

/// The held call `c1` as another hook than the gate would have held it.
async fn held_by(stack: &Stack, by: &str) {
    let held = store::get(&stack.deps, "s1", "c1").await.unwrap().unwrap();
    let Step::Held { arguments, ran, .. } = held.step.clone() else {
        panic!("held");
    };
    let by = by.to_string();
    let by_other = held.at(Step::Held { by, arguments, ran });
    assert!(store::swap(&stack.deps, &held, &by_other).await.unwrap());
}

// Prevents: another hook's release running a call the gate was never asked
// about, once that hook is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_by_a_hook_that_is_gone_does_not_pass_the_gate() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "c1", 300).await.unwrap();
    held_by(&stack, "test::gone").await;
    decide(&stack, "c1", &turn, true).await;
    reason(ask_again(&stack, "c1").await.unwrap());
    assert_eq!(ran(&stack), 0);
}

// Prevents: the same while that hook is still there, but no longer checks
// this call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_by_a_hook_that_no_longer_matches_does_not_pass_the_gate() {
    let first = json!({
        "id": "first", "target": "test::first", "args": { "functions": ["web::*"], "priority": -1 },
    });
    let gate = json!({ "id": "gate", "target": APPROVAL_GATE_ID });
    let hooks = vec![(HookPoint::PreCall, first), (HookPoint::PreCall, gate)];
    let stack = Stack::with_observers(hooks).await.with_fake_worker().await;
    answers(&stack, APPROVAL_GATE_ID, json!([{ "decision": "hold" }]));
    answers(&stack, "shell::exec", json!([{ "stdout": "ran" }]));
    let turn = chat_with_key(&stack, &digest('a')).await;
    assert_eq!(exec(&stack, "c1", 300).await.unwrap(), waiting("c1"));
    held_by(&stack, "test::first").await;
    decide(&stack, "c1", &turn, true).await;
    let denied = reason(ask_again(&stack, "c1").await.unwrap());
    assert!(denied.contains("test::first"), "{denied}");
    assert_eq!(ran(&stack), 0);
}

// Prevents: a person's allow lost with the answer of the state worker, and a
// call that then waits until its turn ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allow_survives_a_lost_state_answer() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    // The write is made, its answer lost, and the row says so.
    exec(&stack, "c1", 300).await.unwrap();
    stack.data.lock().unwrap().lost_answers = 1;
    assert!(decide(&stack, "c1", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert_eq!(ran(&stack), 1);

    // The row can't be read either: the gate hears an error, asks the person
    // again, and the second allow counts.
    exec(&stack, "c2", 300).await.unwrap();
    stack.data.lock().unwrap().lost_answers = 2;
    let release = serde_json::from_value(json!({
        "session_id": "s1", "turn_id": turn, "function_call_id": "c2", "action": "execute",
    }));
    let failed = function_resolve::handle(&stack.deps, release.unwrap()).await;
    assert!(failed.is_err());
    assert!(decide(&stack, "c2", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "c2").await.unwrap()));
    assert_eq!(ran(&stack), 2);
}

async fn until_it_runs(stack: &Stack, call_id: &str) {
    loop {
        let row = store::get(&stack.deps, "s1", call_id).await.unwrap();
        if row.is_some_and(|row| row.step == Step::Running) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

// Prevents: a release that failed ending the next one's call, seconds later,
// while the function runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_release_leaves_the_next_one_alone() {
    let stack = gated("hold").await;
    answers(&stack, "shell::exec", json!([NO_REPLY]));
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "c1", 300).await.unwrap();
    // The write, the read after it, three tries to hold the call again, and
    // the first to answer it. The next one comes a second later.
    stack.data.lock().unwrap().state_down = 6;
    let release = serde_json::from_value(json!({
        "session_id": "s1", "turn_id": turn, "function_call_id": "c1", "action": "execute",
    }));
    let failed = function_resolve::handle(&stack.deps, release.unwrap()).await;
    assert!(failed.is_err());
    while stack.data.lock().unwrap().state_down > 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let finish = async {
        until_it_runs(&stack, "c1").await;
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        stack.answer_late("shell::exec", json!({ "stdout": "ran" }));
    };
    let (allowed, ()) = tokio::join!(decide(&stack, "c1", &turn, true), finish);
    assert!(allowed);
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert_eq!(ran(&stack), 1);
}

// Prevents: the answer of a function lost because the row could not say that
// it is there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_that_could_not_be_written_is_kept() {
    let stack = ungated().await;
    answers(&stack, "shell::exec", json!([NO_REPLY]));
    chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "c1", 0).await.unwrap();
    until_it_runs(&stack, "c1").await;
    // The write of the answer and the read after it.
    stack.data.lock().unwrap().state_down = 2;
    stack.answer_late("shell::exec", json!({ "stdout": "ran" }));
    while stack.data.lock().unwrap().state_down > 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert_eq!(ran(&stack), 1);
}

// Prevents: a new call that is written, but that nobody works on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_call_whose_write_was_lost_gets_an_answer() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    stack.data.lock().unwrap().lost_answers = 1;
    assert!(is_done(&exec(&stack, "c1", 5_000).await.unwrap()));
    stack.data.lock().unwrap().lost_answers = 2;
    exec(&stack, "c2", 5_000).await.unwrap_err();
    reason(exec(&stack, "c2", 5_000).await.unwrap());
    assert_eq!(ran(&stack), 1);
}

// Prevents: a held call that can never be released, as one of its numbers
// changed a little on its way through JSON.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_call_with_a_very_small_number_is_released() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let number = 8.839296715311733e-10_f64;
    let mut req = request(
        "c1",
        "shell::exec",
        json!({ "command": "ls", "wait": number }),
    );
    req.wait_ms = Some(300);
    let first = call(&stack.deps, req, &mcp()).await.unwrap();
    assert_eq!(first, waiting("c1"));
    assert!(decide(&stack, "c1", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    let sent = stack.calls("shell::exec")[0]["wait"].as_f64().unwrap();
    assert!((sent - number).abs() < 1e-20, "{sent}");
}
