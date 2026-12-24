//! A message taken back for good ([`super::super::withdraw`]) in iii's own
//! loop. The answers are read as a client gets them, over the wire.
use super::*;
use crate::functions::withdraw;
use crate::state::{IDEM_SCOPE, QUEUE_SCOPE, QueuedMessage, list_queued};

const ID: &str = "e_idem_k1";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What the queue has: the message with its file read into it.
const EXPANDED: &str = "<file>plan</file> the plums";

/// The person's client sends, and says what they wrote.
async fn write(stack: &Stack, key: &str) -> Result<SendResponse, HarnessError> {
    let req = json!({
        "session_id": "s", "message": EXPANDED, "idempotency_key": key,
        "written": { "text": "the plums", "attachments": [
            { "id": "f1", "name": "plan.txt", "offset": 4 },
            { "name": "lost.txt" },
        ] },
        "options": { "hold_on_restart": true },
    });
    handle_call(&stack.deps, serde_json::from_value(req).unwrap()).await
}

async fn withdraw(deps: &Deps, req: Value) -> Result<Value, HarnessError> {
    let answer = withdraw::handle(deps, serde_json::from_value(req).unwrap()).await?;
    Ok(serde_json::to_value(answer).unwrap())
}

/// Take `id` back, as the client `taker`.
async fn take(stack: &Stack, id: &str, taker: &str) -> Value {
    let req = json!({ "session_id": "s", "entry_id": id, "taker": taker });
    withdraw(&stack.deps, req).await.unwrap()
}

async fn states(stack: &Stack, ids: &[&str]) -> Vec<Value> {
    let req = json!({ "session_id": "s", "entry_ids": ids });
    let answer = withdraw::states(&stack.deps, serde_json::from_value(req).unwrap());
    let answer = serde_json::to_value(answer.await.unwrap()).unwrap();
    answer["messages"].as_array().unwrap().clone()
}

async fn rows(stack: &Stack) -> Vec<QueuedMessage> {
    list_queued(&stack.deps.iii, "s", 1000).await.unwrap()
}

async fn queued(stack: &Stack) -> Vec<String> {
    rows(stack).await.into_iter().map(|r| r.entry_id).collect()
}

fn transcript(stack: &Stack) -> Vec<String> {
    let data = stack.data.lock().unwrap();
    let entries = data.messages.get("s").cloned().unwrap_or_default();
    let id = |entry: Value| entry["entry_id"].as_str().unwrap().to_string();
    entries.into_iter().map(id).collect()
}

/// What the store still has of messages, in `scopes`.
fn stored(stack: &Stack, scopes: &[&str]) -> String {
    let data = stack.data.lock().unwrap();
    let kept = data
        .state
        .iter()
        .filter(|((s, _), _)| scopes.contains(&&**s));
    kept.map(|(key, value)| format!("{key:?} {value}\n"))
        .collect()
}

/// Two messages wait behind a turn that runs.
async fn waiting() -> Stack {
    let stack = Stack::new().await;
    stack.reset("s", TurnStatus::Running).await;
    write(&stack, "k1").await.unwrap();
    write(&stack, "k2").await.unwrap();
    stack
}

/// A new process has the store and the transcript, and nothing else.
async fn restarted(stack: Stack) -> Stack {
    let next = Stack::new().await;
    {
        let old = stack.data.lock().unwrap();
        let mut new = next.data.lock().unwrap();
        new.state = old.state.clone();
        new.messages = old.messages.clone();
    }
    next
}

fn assert_as_written(answer: &Value) {
    let written = &answer["written"];
    assert_eq!(written["text"], "the plums", "{answer}");
    let files = &written["attachments"];
    assert_eq!(files[0]["id"], "f1", "{answer}");
    assert_eq!(files[0]["offset"], 4, "{answer}");
    // One that never got an id can still be named as missing.
    assert_eq!(files[1]["name"], "lost.txt", "{answer}");
    assert!(files[1]["id"].is_null(), "{answer}");
}

fn assert_no_words(answer: &Value) {
    assert!(answer["written"].is_null(), "{answer}");
    assert!(answer["text"].is_null(), "{answer}");
}

/// The late send: refused by name, and nothing of it anywhere.
async fn assert_refused(stack: &Stack, key: &str) {
    let refused = write(stack, key).await.unwrap_err();
    assert_eq!(
        refused.rejected_code().as_deref(),
        Some("message_withdrawn"),
        "{refused}"
    );
    let id = format!("e_idem_{key}");
    assert!(!queued(stack).await.contains(&id));
    assert!(!transcript(stack).contains(&id));
}

// Prevents: a message the person took back being sent after all, or coming
// back with what the client had read into it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_message_is_taken_back_as_it_was_written() {
    let stack = waiting().await;

    let answer = take(&stack, ID, "laptop").await;

    assert_eq!(answer["state"], "withdrawn");
    assert_as_written(&answer);
    assert_eq!(queued(&stack).await, ["e_idem_k2"]);
    assert_eq!(stack.drain("s").await, 1);
    assert_eq!(transcript(&stack), ["e_idem_k2"]);
}

// Prevents: a message reported as not sent arriving late, whether a turn runs
// or not. An idle chat must not start one either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_nobody_has_seen_is_refused_when_it_comes_late() {
    for status in [TurnStatus::Running, TurnStatus::Completed] {
        let stack = Stack::new().await;
        stack.reset("s", status).await;

        let answer = take(&stack, ID, "laptop").await;

        assert_eq!(answer["state"], "never_seen", "{status:?}");
        assert_no_words(&answer);
        assert_refused(&stack, "k1").await;
        let turn = crate::state::get_turn(&stack.deps.iii, "s", 1000).await;
        assert_eq!(turn.unwrap().unwrap().turn_id, "t-s", "{status:?}");
        // The same client hears the same, another one that it is taken.
        assert_eq!(take(&stack, ID, "laptop").await["state"], "never_seen");
        let other = take(&stack, ID, "phone").await;
        assert_eq!(other["state"], "taken_by_another");
        assert_eq!(states(&stack, &[ID]).await[0]["state"], "withdrawn");
        // Any other message goes its way.
        write(&stack, "k2").await.unwrap();
    }
}

// Prevents: "sent" for a message that is nowhere: its key is known from the
// first time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_taken_back_is_not_answered_as_sent_before() {
    let stack = waiting().await;
    take(&stack, ID, "laptop").await;

    assert_refused(&stack, "k1").await;

    assert_eq!(queued(&stack).await, ["e_idem_k2"]);
}

// Prevents: "Send again" doing nothing. It is the same words under a new key,
// whether they were taken out of the queue or never arrived.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_words_under_a_new_key_are_a_new_message() {
    let stack = waiting().await;
    take(&stack, ID, "laptop").await;
    take(&stack, "e_idem_k3", "laptop").await;

    for (old, new) in [("k1", "k4"), ("k3", "k5")] {
        assert_refused(&stack, old).await;
        let sent = write(&stack, new).await.unwrap();
        assert_eq!(sent.queued, Some(true), "{new}");
        assert_eq!(sent.deduplicated, None, "{new}");
        assert_refused(&stack, old).await;
    }

    assert_eq!(stack.drain("s").await, 3);
    assert_eq!(transcript(&stack), ["e_idem_k2", "e_idem_k4", "e_idem_k5"]);
}

/// `answer` is true of what became of the message.
async fn assert_true(stack: &Stack, sent: &Result<SendResponse, HarnessError>, answer: &Value) {
    stack.drain("s").await;
    let is_there = transcript(stack).iter().any(|id| id == ID);
    match answer["state"].as_str().unwrap() {
        "in_chat" => assert!(is_there && sent.is_ok(), "{answer} {sent:?}"),
        "withdrawn" => assert!(!is_there, "{answer} {sent:?}"),
        "never_seen" => assert!(!is_there && sent.is_err(), "{answer} {sent:?}"),
        _ => panic!("{answer} {sent:?}"),
    }
    assert!(queued(stack).await.is_empty(), "{answer} {sent:?}");
}

// Prevents: "taken back" for a message that passed the check just before and
// is written right after.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn taking_back_what_is_being_written_answers_what_became_of_it() {
    // An idle chat writes it to the transcript, a running turn queues it.
    for (status, during) in [
        (TurnStatus::Completed, "session::append"),
        (TurnStatus::Running, "state::set"),
    ] {
        let stack = Stack::new().await;
        stack.reset("s", status).await;
        let (deps, runtime) = (stack.deps.clone(), tokio::runtime::Handle::current());
        let (tell, told) = tokio::sync::oneshot::channel();
        let takes: Meanwhile = Box::new(move |_| {
            let _ = tell.send(runtime.spawn(async move {
                let req = json!({ "session_id": "s", "entry_id": ID, "taker": "laptop" });
                withdraw(&deps, req).await
            }));
        });
        stack.data.lock().unwrap().meanwhile = Some((during, takes));

        let sent = write(&stack, "k1").await;

        // Not called: the sender goes with it, and this fails at once.
        stack.data.lock().unwrap().meanwhile = None;
        let answer = told.await.expect("the send writes").await.unwrap();
        // "Not sure yet" is an answer too; then the client asks again.
        let answer = match answer {
            Ok(answer) => answer,
            Err(_) => take(&stack, ID, "laptop").await,
        };
        assert_true(&stack, &sent, &answer).await;
    }
}

// The same with either of the two first, wherever they meet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_and_a_withdraw_at_once_agree() {
    for round in 0..40 {
        let status = [TurnStatus::Completed, TurnStatus::Running][round % 2];
        let stack = Stack::new().await;
        stack.reset("s", status).await;
        let req = json!({ "session_id": "s", "entry_id": ID, "taker": "laptop" });
        let pause = std::time::Duration::from_micros(150 * (round as u64 / 2));

        let (sent, answer) = tokio::join!(write(&stack, "k1"), async {
            tokio::time::sleep(pause).await;
            withdraw(&stack.deps, req).await
        });

        let answer = match answer {
            Ok(answer) => answer,
            Err(_) => take(&stack, ID, "laptop").await,
        };
        assert_true(&stack, &sent, &answer).await;
    }
}

// Prevents: words lost with the answer, and two devices that both put the
// message into their box.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn asked_again_it_answers_the_one_who_took_it_and_nobody_else() {
    let stack = waiting().await;
    let first = take(&stack, ID, "laptop").await;

    assert_eq!(take(&stack, ID, "laptop").await, first);

    let unnamed = json!({ "session_id": "s", "entry_id": ID });
    for other in [
        take(&stack, ID, "phone").await,
        withdraw(&stack.deps, unnamed).await.unwrap(),
    ] {
        assert_eq!(other["state"], "taken_by_another");
        assert_no_words(&other);
    }
    // Without a name nobody can tell the second call from another client.
    let unnamed = |id: &str| json!({ "session_id": "s", "entry_id": id });
    let second = withdraw(&stack.deps, unnamed("e_idem_k2")).await.unwrap();
    assert_eq!(second["state"], "withdrawn");
    let again = withdraw(&stack.deps, unnamed("e_idem_k2")).await.unwrap();
    assert_eq!(again["state"], "taken_by_another");
}

// Prevents: a message in the chat and in the box as well, also when its row
// is still in the queue because deleting it failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_stands_in_the_chat_is_not_taken_back() {
    let drained = waiting().await;
    drained.drain("s").await;
    let left_over = waiting().await;
    let row = rows(&left_over).await.remove(0);
    let session = left_over.deps.session().await;
    let written = session.append("s", &row.message, Some(ID), None, None);
    written.await.unwrap();

    for stack in [drained, left_over] {
        let before = transcript(&stack);

        let answer = take(&stack, ID, "laptop").await;

        assert_eq!(answer["state"], "in_chat");
        assert_no_words(&answer);
        assert_eq!(transcript(&stack), before);
        assert_eq!(states(&stack, &[ID]).await[0]["state"], "in_chat");
        // It was sent, so its repeat is one that was sent before.
        assert_eq!(write(&stack, "k1").await.unwrap().deduplicated, Some(true));
    }
}

// Prevents: a restart forgetting what was taken back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_outlives_a_restart() {
    let stack = waiting().await;
    let first = take(&stack, ID, "laptop").await;
    take(&stack, "e_idem_k3", "laptop").await;

    let stack = restarted(stack).await;

    assert_refused(&stack, "k1").await;
    assert_refused(&stack, "k3").await;
    assert_eq!(take(&stack, ID, "laptop").await, first);
}

// Prevents: words kept for ever, and a device that was offline for two days
// sending what another one took back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_a_day_the_words_go_and_the_mark_stays() {
    let stack = waiting().await;
    take(&stack, ID, "laptop").await;
    let now = AgentMessage::now_ms();

    withdraw::forget_words(&stack.deps, now + DAY_MS - 60_000)
        .await
        .unwrap();
    assert_as_written(&take(&stack, ID, "laptop").await);

    withdraw::forget_words(&stack.deps, now + DAY_MS + 60_000)
        .await
        .unwrap();
    let answer = take(&stack, ID, "laptop").await;
    assert_eq!(answer["state"], "withdrawn");
    assert_no_words(&answer);
    let kept = stored(&stack, &[IDEM_SCOPE, QUEUE_SCOPE, withdraw::SCOPE]);
    let of_it = |line: &&str| line.contains("k1");
    assert!(!kept.lines().filter(of_it).any(|l| l.contains("plums")));
    assert_refused(&stack, "k1").await;
    // What still waits keeps its words, however old it is.
    assert_as_written(&take(&stack, "e_idem_k2", "laptop").await);
}

// Prevents: a deleted chat leaving its words behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deleted_chat_takes_them_along() {
    use crate::functions::on_session_deleted::{SessionDeletedEvent, handle};
    let stack = waiting().await;
    take(&stack, ID, "laptop").await;
    stack.data.lock().unwrap().gone = true;

    let session_id = "s".into();
    handle(&stack.deps, SessionDeletedEvent { session_id })
        .await
        .unwrap();

    let kept = stored(&stack, &[IDEM_SCOPE, QUEUE_SCOPE, withdraw::SCOPE]);
    assert!(!kept.contains("plums"), "{kept}");
}

// Prevents: words the person removed for good being kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removed_for_good_it_keeps_no_words() {
    let stack = waiting().await;
    take(&stack, "e_idem_k2", "laptop").await;
    withdraw::forget_words(&stack.deps, AgentMessage::now_ms() + 2 * DAY_MS)
        .await
        .unwrap();
    let remove = json!({
        "session_id": "s", "entry_id": ID, "taker": "laptop", "discard": true,
    });

    for _ in 0..2 {
        let answer = withdraw(&stack.deps, remove.clone()).await.unwrap();

        assert_eq!(answer["state"], "withdrawn");
        assert_no_words(&answer);
    }

    let kept = stored(&stack, &[IDEM_SCOPE, QUEUE_SCOPE, withdraw::SCOPE]);
    assert!(!kept.contains("plums"), "{kept}");
    assert_refused(&stack, "k1").await;
}

async fn edit(stack: &Stack, text: &str) {
    let req = json!({ "session_id": "s", "entry_id": ID, "message": text });
    let edited = edit_queued(&stack.deps, serde_json::from_value(req).unwrap()).await;
    assert!(edited.unwrap().updated);
}

// Prevents: a client that is not sure and sends again undoing an edit, moving
// the message to the end, or sending what is paused. Also when the harness
// died before it noted the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repeat_of_what_waits_changes_nothing() {
    for is_noted in [true, false] {
        let stack = waiting().await;
        crate::held_queue::hold_session(&stack.deps, "s", stack.deps.cancels.tick(None))
            .await
            .unwrap();
        edit(&stack, "the pears").await;
        if !is_noted {
            let key = (IDEM_SCOPE.to_string(), "k1".to_string());
            stack.data.lock().unwrap().state.remove(&key).unwrap();
        }
        let before = serde_json::to_value(rows(&stack).await).unwrap();

        let again = write(&stack, "k1").await.unwrap();

        assert_eq!(again.deduplicated, Some(true), "{is_noted}");
        let after = serde_json::to_value(rows(&stack).await).unwrap();
        assert_eq!(after, before, "{is_noted}");
    }
}

// Prevents: nobody knowing whether an edit was saved, when its answer is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_words_it_has_now_are_told_waiting_and_in_the_chat() {
    let stack = waiting().await;
    edit(&stack, "the pears").await;

    let waits = states(&stack, &[ID]).await.remove(0);
    stack.drain("s").await;
    let sent = states(&stack, &[ID]).await.remove(0);

    let of = |state: &str| json!({ "entry_id": ID, "state": state, "text": "the pears" });
    assert_eq!((waits, sent), (of("queued"), of("in_chat")));
}

// Prevents: the words from before the edit coming back into the box.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_message_is_taken_back_as_it_was_edited() {
    let stack = waiting().await;
    edit(&stack, "the pears").await;

    let answer = take(&stack, ID, "laptop").await;

    assert_eq!(answer["state"], "withdrawn");
    let words = answer.to_string();
    assert!(words.contains("the pears"), "{answer}");
    assert!(!words.contains("plums"), "{answer}");
}

// Prevents: a guess, or words that are gone, when the store fails in between.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_store_that_fails_in_between_loses_nothing() {
    for down in [
        "state::get",
        "harness::state::get",
        "state::list",
        "harness::state::list",
        "state::set",
        "harness::state::compare-and-set",
        "state::delete",
        "session::get-message",
    ] {
        let stack = waiting().await;
        stack.data.lock().unwrap().down = Some(down);
        let req = json!({ "session_id": "s", "entry_id": ID, "taker": "laptop" });
        let first = withdraw(&stack.deps, req).await;
        stack.data.lock().unwrap().down = None;

        // It may have worked without that call; then it says the same.
        let again = take(&stack, ID, "laptop").await;

        assert_eq!(again["state"], "withdrawn", "{down}");
        assert_as_written(&again);
        if let Ok(first) = first {
            assert_eq!(first, again, "{down}");
        }
        stack.drain("s").await;
        assert_eq!(transcript(&stack), ["e_idem_k2"], "{down}");
        assert_refused(&stack, "k1").await;
    }
}

// Prevents: the queue's text passed off as what the person wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_client_gets_the_text_the_queue_has() {
    let stack = Stack::new().await;
    stack.reset("s", TurnStatus::Running).await;
    handle_call(&stack.deps, request("s", EXPANDED, Some("k1"), None))
        .await
        .unwrap();

    let answer = take(&stack, ID, "laptop").await;

    assert_eq!(answer["state"], "withdrawn");
    assert!(answer["written"].is_null(), "{answer}");
    assert_eq!(answer["text"], EXPANDED);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_tells_the_place_of_each_in_the_order_asked() {
    let stack = waiting().await;
    stack.drain("s").await;
    for key in ["k3", "k4"] {
        write(&stack, key).await.unwrap();
    }
    take(&stack, "e_idem_k3", "laptop").await;
    let ids = ["e_idem_k9", "e_idem_k4", "e_idem_k3", "e_idem_k1"];
    let of = |answer: Vec<Value>| -> Vec<(String, String)> {
        let text = |value: &Value| value.as_str().unwrap().to_string();
        let row = |m: &Value| (text(&m["entry_id"]), text(&m["state"]));
        answer.iter().map(row).collect()
    };
    let expected = |states: [&str; 4]| -> Vec<(String, String)> {
        let pairs = ids.iter().zip(states);
        pairs
            .map(|(id, s)| (id.to_string(), s.to_string()))
            .collect()
    };

    assert_eq!(
        of(states(&stack, &ids).await),
        expected(["never_seen", "queued", "withdrawn", "in_chat"])
    );
    crate::held_queue::hold_session(&stack.deps, "s", stack.deps.cancels.tick(None))
        .await
        .unwrap();
    assert_eq!(
        of(states(&stack, &ids).await),
        expected(["never_seen", "held", "withdrawn", "in_chat"])
    );
    // Asking takes nothing back.
    write(&stack, "k9").await.unwrap();
}

// Prevents: a repeat answered as "sent before" for a message whose first try
// was queued behind a turn that had just ended, and that nobody would read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repeat_of_what_nobody_will_read_gets_it_an_answer() {
    let stack = waiting().await;
    stack.reset("s", TurnStatus::Completed).await;
    let key = (IDEM_SCOPE.to_string(), "k1".to_string());
    stack.data.lock().unwrap().state.remove(&key).unwrap();

    let again = write(&stack, "k1").await.unwrap();

    assert_eq!(again.deduplicated, None);
    assert_ne!(again.turn_id, "t-s");
    stack.drain("s").await;
    assert_eq!(transcript(&stack), [ID, "e_idem_k2"]);
}

// Prevents: removed words coming back from a row that could not be deleted
// when the message was taken back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removing_it_later_also_clears_what_a_failed_delete_left() {
    let stack = waiting().await;
    stack.data.lock().unwrap().down = Some("state::delete");
    take(&stack, ID, "laptop").await;
    stack.data.lock().unwrap().down = None;
    let remove = json!({
        "session_id": "s", "entry_id": ID, "taker": "laptop", "discard": true,
    });

    withdraw(&stack.deps, remove).await.unwrap();
    withdraw::forget_words(&stack.deps, AgentMessage::now_ms())
        .await
        .unwrap();

    let kept = stored(&stack, &[IDEM_SCOPE, QUEUE_SCOPE, withdraw::SCOPE]);
    let of_it = |line: &&str| line.contains("k1");
    assert!(!kept.lines().filter(of_it).any(|l| l.contains("plums")));
    assert_no_words(&take(&stack, ID, "laptop").await);
}

// Prevents: a row whose write lands after its send had failed being sent,
// although the client was told that the message never came.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_that_lands_after_the_answer_is_not_sent() {
    let stack = waiting().await;
    let row = rows(&stack).await.remove(0);
    crate::state::delete_queued(&stack.deps.iii, "s", &row.id, 1000)
        .await
        .unwrap();
    assert_eq!(take(&stack, ID, "laptop").await["state"], "never_seen");
    crate::state::enqueue_message(&stack.deps.iii, &row, 1000)
        .await
        .unwrap();

    stack.drain("s").await;

    assert_eq!(transcript(&stack), ["e_idem_k2"]);
    assert!(queued(&stack).await.is_empty());
}

// Prevents: a /compact that was taken back running when it comes late.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_taken_back_is_refused_too() {
    let stack = Stack::new().await;
    stack.reset("s", TurnStatus::Completed).await;
    take(&stack, ID, "laptop").await;

    let late = handle_call(&stack.deps, request("s", "/compact", Some("k1"), None));

    let refused = late.await.unwrap_err();
    assert_eq!(
        refused.rejected_code().as_deref(),
        Some("message_withdrawn"),
        "{refused}"
    );
}
