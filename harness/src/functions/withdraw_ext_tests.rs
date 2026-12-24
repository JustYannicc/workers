//! A message taken back for good ([`super::super::withdraw`]) in a session
//! another harness runs. There a message can reach the agent before it stands
//! in the transcript.
use super::*;
use crate::functions::withdraw;

const ID: &str = "e_idem_k1";
const TURN: &str = "acp-fake::harness::turn";
const STEER: &str = "cc-steer::harness::steer";

async fn write(stack: &Stack, key: &str) -> Result<SendResponse, HarnessError> {
    let req = request(json!({
        "session_id": "s1", "message": "the plums", "idempotency_key": key,
        "written": { "text": "the plums", "attachments": [] },
        "options": { "hold_on_restart": true },
    }));
    crate::functions::send::handle_call(&stack.deps, req).await
}

async fn try_take(stack: &Stack) -> Result<Value, HarnessError> {
    let req = json!({ "session_id": "s1", "entry_id": ID, "taker": "laptop" });
    let req = serde_json::from_value(req).unwrap();
    let answer = withdraw::handle(&stack.deps, req).await?;
    Ok(serde_json::to_value(answer).unwrap())
}

/// Not sure in time is an error, and the client asks again.
async fn take(stack: &Stack) -> Value {
    for _ in 0..10 {
        if let Ok(answer) = try_take(stack).await {
            return answer;
        }
    }
    panic!("no answer");
}

async fn queued(stack: &Stack) -> Vec<QueuedMessage> {
    let rows = crate::state::list_queued(&stack.deps.iii, "s1", 1000);
    rows.await.unwrap()
}

async fn end(stack: &Stack) {
    let turn_id = stack.record("s1").await.turn_id;
    let done = json!({ "session_id": "s1", "turn_id": turn_id, "kind": "completed" });
    let done = serde_json::from_value(done).unwrap();
    assert!(report(&stack.deps, done).await.unwrap().ok);
}

/// The messages the agent was given through `function`.
fn given(stack: &Stack, function: &str) -> Vec<String> {
    let id = |call: &Value| call["user_entry_id"].as_str().unwrap().to_string();
    stack.calls(function).iter().map(id).collect()
}

fn is_in_chat(stack: &Stack) -> bool {
    stack.appended("s1").iter().any(|e| e["entry_id"] == ID)
}

fn assert_refused(sent: Result<SendResponse, HarnessError>) {
    let refused = sent.unwrap_err();
    assert_eq!(
        refused.rejected_code().as_deref(),
        Some("message_withdrawn"),
        "{refused}"
    );
}

/// `acp-fake` answers "running", and takes nothing in before it is done.
async fn running() -> Stack {
    let stack = Stack::new().await.with_fake_worker().await;
    foreign_session(&stack);
    write(&stack, "k0").await.unwrap();
    stack
}

// Prevents: the end of a turn starting one with a message the person took
// back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_message_is_taken_back_and_never_given_to_the_agent() {
    let stack = running().await;
    write(&stack, "k1").await.unwrap();

    let answer = take(&stack).await;

    assert_eq!(answer["state"], "withdrawn");
    assert_eq!(answer["written"]["text"], "the plums");
    assert_eq!(take(&stack).await, answer);
    end(&stack).await;
    assert_eq!(given(&stack, TURN), ["e_idem_k0"]);
    assert_refused(write(&stack, "k1").await);
    assert_eq!(given(&stack, TURN), ["e_idem_k0"]);
    assert!(!is_in_chat(&stack));
}

// Prevents: a late message starting a turn, or waiting for the next one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_nobody_has_seen_is_refused_when_it_comes_late() {
    for is_running in [true, false] {
        let stack = running().await;
        if !is_running {
            end(&stack).await;
        }

        assert_eq!(take(&stack).await["state"], "never_seen", "{is_running}");

        assert_refused(write(&stack, "k1").await);
        assert_eq!(given(&stack, TURN), ["e_idem_k0"], "{is_running}");
        assert!(queued(&stack).await.is_empty(), "{is_running}");
        assert!(!is_in_chat(&stack), "{is_running}");
    }
}

// Prevents: "Send again" doing nothing, with a turn that runs and without.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_words_under_a_new_key_are_a_new_message() {
    for is_running in [true, false] {
        let stack = running().await;
        write(&stack, "k1").await.unwrap();
        take(&stack).await;
        if !is_running {
            end(&stack).await;
        }

        assert_refused(write(&stack, "k1").await);
        write(&stack, "k2").await.unwrap();

        if is_running {
            end(&stack).await;
        }
        assert_eq!(given(&stack, TURN), ["e_idem_k0", "e_idem_k2"]);
        assert!(!is_in_chat(&stack), "{is_running}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_agent_was_given_is_not_taken_back() {
    let stack = running().await;
    write(&stack, "k1").await.unwrap();
    end(&stack).await;
    assert_eq!(given(&stack, TURN), ["e_idem_k0", ID]);

    let answer = take(&stack).await;

    assert_eq!(answer["state"], "in_chat");
    assert!(answer["written"].is_null(), "{answer}");
    assert!(is_in_chat(&stack));
}

// Prevents: a repeat of what waits undoing an edit or sending what is paused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repeat_of_what_waits_changes_nothing() {
    for is_noted in [true, false] {
        let stack = running().await;
        write(&stack, "k1").await.unwrap();
        write(&stack, "k2").await.unwrap();
        crate::held_queue::hold_session(&stack.deps, "s1", stack.deps.cancels.tick(None))
            .await
            .unwrap();
        let edit = json!({ "session_id": "s1", "entry_id": ID, "message": "the pears" });
        let edit = serde_json::from_value(edit).unwrap();
        let edited = crate::functions::send::edit_queued(&stack.deps, edit).await;
        assert!(edited.unwrap().updated);
        if !is_noted {
            let key = (crate::state::IDEM_SCOPE.to_string(), "k1".to_string());
            stack.data.lock().unwrap().state.remove(&key).unwrap();
        }
        let before = serde_json::to_value(queued(&stack).await).unwrap();

        let again = write(&stack, "k1").await.unwrap();

        assert_eq!(again.deduplicated, Some(true), "{is_noted}");
        let after = serde_json::to_value(queued(&stack).await).unwrap();
        assert_eq!(after, before, "{is_noted}");
    }
}

/// `answer` is true of what became of the message, and of what the agent got
/// through `function`.
async fn assert_true(
    stack: &Stack,
    function: &str,
    sent: &Result<SendResponse, HarnessError>,
    answer: &Value,
) {
    let is_given = given(stack, function).iter().any(|id| id == ID);
    match answer["state"].as_str().unwrap() {
        "in_chat" => assert!(is_in_chat(stack) && sent.is_ok(), "{answer} {sent:?}"),
        "withdrawn" => assert!(!is_in_chat(stack) && !is_given, "{answer} {sent:?}"),
        "never_seen" => assert!(
            !is_in_chat(stack) && !is_given && sent.is_err(),
            "{answer} {sent:?}"
        ),
        _ => panic!("{answer} {sent:?}"),
    }
    assert!(queued(stack).await.is_empty(), "{answer} {sent:?}");
}

// Prevents: "taken back" for a message the agent is reading: one that starts a
// turn, and one that is steered into the turn that runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_and_a_withdraw_at_once_agree() {
    for round in 0..40 {
        let is_steered = round % 2 == 0;
        let (stack, function) = if is_steered {
            let stack = steer::steering_harness().await;
            write(&stack, "k0").await.unwrap();
            (stack, STEER)
        } else {
            let stack = running().await;
            end(&stack).await;
            (stack, TURN)
        };
        let pause = Duration::from_micros(150 * (round / 2));

        let (sent, answer) = tokio::join!(write(&stack, "k1"), async {
            tokio::time::sleep(pause).await;
            try_take(&stack).await
        });

        let answer = match answer {
            Ok(answer) => answer,
            Err(_) => take(&stack).await,
        };
        assert_true(&stack, function, &sent, &answer).await;
    }
}

// Prevents: a guess while the agent is being given the message and has not
// answered: it must not be "never seen", nor in the chat already.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn while_the_agent_is_being_given_it_nobody_guesses() {
    let stack = steer::steering_harness().await;
    write(&stack, "k0").await.unwrap();
    stack.data.lock().unwrap().steer = json!("hang");

    let (sent, answer) = tokio::join!(write(&stack, "k1"), async {
        let is_given = async {
            while stack.calls(STEER).is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let is_given = tokio::time::timeout(Duration::from_secs(5), is_given);
        is_given.await.expect("the agent is given it");
        try_take(&stack).await
    });

    // The agent never answered, so the send went to the queue. Taken back from
    // there, or an error before.
    assert_eq!(sent.unwrap().queued, Some(true));
    if let Ok(answer) = answer {
        assert_eq!(answer["state"], "withdrawn");
    }
    assert_eq!(take(&stack).await["state"], "withdrawn");
    assert!(queued(&stack).await.is_empty());
    assert!(!is_in_chat(&stack));
}
