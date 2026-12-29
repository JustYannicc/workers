//! Messages that wait for the end of the turn (`options.after_turn`), and "Send now"
//! ([`crate::functions::send_queued`]), in iii's own loop.
use super::*;
use crate::functions::hold_queued::{self, HoldQueuedRequest};
use crate::functions::send_queued::{self, SendQueuedRequest, Sent};
use crate::turn_loop::drain_queued;

async fn write_later(stack: &Stack, text: &str, key: &str) -> SendResponse {
    let mut req = request("s", text, Some(key), None);
    let options = req.options.as_mut().unwrap();
    options.hold_on_restart = true;
    options.after_turn = true;
    Box::pin(handle_call(&stack.deps, req)).await.unwrap()
}

/// A chat with a running turn and `keys` waiting for its end.
async fn later(keys: &[&str]) -> Stack {
    let stack = waiting(&[]).await;
    for key in keys {
        assert_eq!(
            write_later(&stack, key, key).await.queued,
            Some(true),
            "{key}"
        );
    }
    stack
}

async fn send_now(stack: &Stack, key: &str) -> Sent {
    let req = SendQueuedRequest {
        session_id: "s".into(),
        entry_id: format!("e_idem_{key}"),
    };
    Box::pin(send_queued::handle(&stack.deps, req))
        .await
        .unwrap()
        .sent
}

async fn stopped(stack: &Stack) {
    let stop = json!({ "session_id": "s" });
    let stop: StopAndHoldRequest = serde_json::from_value(stop).unwrap();
    assert!(stop_and_hold(&stack.deps, stop).await.unwrap().held);
    step(stack, after_a_stop::FIRST).await;
}

/// What the running turn reads at its next step.
async fn next_step(stack: &Stack) {
    let session = stack.deps.session().await;
    drain_queued(&stack.deps, &session, "s").await.unwrap();
}

// Prevents: a message the person wanted to wait joining the running turn, and two of them
// answered as one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_waits_for_the_end_and_gets_a_turn() {
    let stack = later(&["a", "b"]).await;

    next_step(&stack).await;
    assert_eq!(transcript(&stack), ["old"]);

    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack), ["old", "a"]);
    assert_eq!(queue(&stack).await, ["b"]);
    let first = turn(&stack).await;
    assert_eq!(first.status, TurnStatus::Running);

    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack), ["old", "a", "b"]);
    assert_ne!(turn(&stack).await.turn_id, first.turn_id);

    end_turn(&stack.deps, "s").await;
    assert_eq!(turn(&stack).await.status, TurnStatus::Completed);
}

// Prevents: a waiting message keeping one that joins, or a sub-agent's report, from the
// running turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_joins_the_turn_passes_it() {
    let stack = later(&["a"]).await;
    write(&stack, "joins", "now").await;

    next_step(&stack).await;

    assert_eq!(transcript(&stack), ["old", "now"]);
    assert_eq!(queue(&stack).await, ["a"]);
}

// Prevents: a message sent with another model answered by the one before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn its_turn_runs_on_the_model_it_was_sent_with() {
    let stack = later(&["a"]).await;
    let before = turn(&stack).await.options.model;
    let mut req = request("s", "b", Some("b"), None);
    req.model = Some("another".into());
    req.options.as_mut().unwrap().after_turn = true;
    Box::pin(handle_call(&stack.deps, req)).await.unwrap();

    end_turn(&stack.deps, "s").await;
    assert_eq!(turn(&stack).await.options.model, before);
    end_turn(&stack.deps, "s").await;
    assert_eq!(turn(&stack).await.options.model, "another");
}

// Prevents: a waiting message that starts by itself after a Stop, or that a Stop writes
// into the chat without an answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_holds_them_and_resume_goes_on_in_order() {
    let stack = later(&["a", "b"]).await;

    stopped(&stack).await;
    assert_eq!(queue(&stack).await, ["[a]", "[b]"]);
    assert!(after_a_stop::started(&stack).is_empty());

    resumed(&stack).await;
    assert_eq!(transcript(&stack).last().unwrap(), "a");
    assert_eq!(queue(&stack).await, ["b"]);
    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack).last().unwrap(), "b");
}

// Prevents: "Send now" that only moves the message, or takes the others along.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_now_joins_the_running_turn_alone() {
    let stack = later(&["a", "b"]).await;

    assert_eq!(send_now(&stack, "b").await, Sent::Joined);
    next_step(&stack).await;

    assert_eq!(transcript(&stack), ["old", "b"]);
    assert_eq!(queue(&stack).await, ["a"]);
    // A second click, or another tab.
    assert_eq!(send_now(&stack, "b").await, Sent::Gone);
    assert_eq!(transcript(&stack), ["old", "b"]);
}

// Prevents: "Send now" that settles an open question with words the person did not write.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_now_answers_a_question_only_with_what_the_person_wrote() {
    use crate::ask_store::{AskState, ListRequest, accept_with, list};
    for (own, state) in [(true, AskState::Answered), (false, AskState::Open)] {
        let stack = later(&["a"]).await;
        let rows = crate::state::list_queued(&stack.deps.iii, "s", 1000).await;
        let mut row = rows.unwrap().remove(0);
        if !own {
            row.written_at = None;
            row.after_turn = false;
            crate::state::enqueue_message(&stack.deps.iii, &row, 1000)
                .await
                .unwrap();
        }
        let card = serde_json::from_value(json!({ "questions": [{
            "header": "Tree", "question": "Which tree should go by the gate?",
            "options": [{ "label": "Pear" }, { "label": "Plum" }],
        }] }));
        accept_with(&stack.deps, "s", "t-s", "q1", &card.unwrap(), None)
            .await
            .unwrap();

        assert_eq!(send_now(&stack, "a").await, Sent::Joined, "own: {own}");

        let asked = list(&stack.deps, ListRequest::default()).await.unwrap();
        assert_eq!(asked.entries[0].state, state, "own: {own}");
    }
}

// Prevents: "Send now" in a stopped chat that sends the whole queue.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_now_starts_a_turn_and_the_others_stay_paused() {
    let stack = later(&["a", "b", "c"]).await;
    stopped(&stack).await;

    assert_eq!(send_now(&stack, "b").await, Sent::Started);

    assert_eq!(transcript(&stack).last().unwrap(), "b");
    assert_eq!(queue(&stack).await, ["[a]", "[c]"]);
    end_turn(&stack.deps, "s").await;
    assert_eq!(queue(&stack).await, ["[a]", "[c]"]);
    assert_eq!(turn(&stack).await.status, TurnStatus::Completed);
}

// Prevents: a message behind `/clear` read by the session before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_now_passes_a_clear() {
    let stack = later(&["a"]).await;
    write(&stack, "/clear", "clear").await;
    write_later(&stack, "b", "b").await;

    assert_eq!(send_now(&stack, "b").await, Sent::Joined);
    next_step(&stack).await;

    assert_eq!(transcript(&stack), ["old", "b"]);
    assert_eq!(queue(&stack).await, ["a", "clear"]);
}

/// The turn `turn_id` asks which way the builds should go.
async fn asks(stack: &Stack, turn_id: &str) {
    let req = json!({ "questions": [{ "header": "Builds", "question": "How?",
        "options": [{ "label": "Isolate" }, { "label": "Allow-list" }] }] });
    let req = serde_json::from_value(req).unwrap();
    crate::ask_store::accept(&stack.deps, "s", turn_id, "q", &req)
        .await
        .unwrap();
}

async fn open_questions(stack: &Stack) -> usize {
    crate::ask_store::open_count(&stack.deps, "s")
        .await
        .unwrap()
}

/// What is started in the background, awaited for up to two seconds.
async fn soon(stack: &Stack, last: &str) {
    for _ in 0..200 {
        if transcript(stack).last().is_some_and(|id| id == last) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("{last} was not started: {:?}", transcript(stack));
}

// Prevents: a waiting message that starts while a question is open, and so answers it, and
// one that nobody starts once the question is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_waits_on_while_a_question_is_open() {
    let stack = later(&["a"]).await;
    asks(&stack, after_a_stop::FIRST).await;

    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack), ["old"]);
    assert_eq!(queue(&stack).await, ["a"]);
    assert_eq!(turn(&stack).await.status, TurnStatus::Completed);

    let dismiss = json!({ "session_id": "s", "question_id": "q", "by": { "channel": "chat" } });
    let dismiss = serde_json::from_value(dismiss).unwrap();
    crate::ask_store::dismiss(&stack.deps, dismiss)
        .await
        .unwrap();
    soon(&stack, "a").await;
    // Its row goes right after it is written.
    for _ in 0..200 {
        if queue(&stack).await.is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("it still waits: {:?}", queue(&stack).await);
}

// Prevents: a question closed as answered by words that are only for later.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queueing_one_answers_no_open_question() {
    let stack = waiting(&[]).await;
    asks(&stack, "an earlier turn").await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let mut req = request("s", "later, do X", Some("a"), None);
    req.options.as_mut().unwrap().after_turn = true;

    let (response, settle) = Box::pin(send_and_settle(&stack.deps, req)).await.unwrap();
    assert_eq!(response.queued, Some(true));
    assert!(settle.is_none());
    assert_eq!(open_questions(&stack).await, 1);

    // One that joins the turn does answer it.
    let req = request("s", "Isolate them", Some("b"), None);
    let (_, settle) = Box::pin(send_and_settle(&stack.deps, req)).await.unwrap();
    settle.unwrap().await.unwrap();
    assert_eq!(open_questions(&stack).await, 0);
}

// Prevents: a waiting message that lets go of what holds the chat: its folder, and the
// functions it may not call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn its_turn_stays_held_to_the_folder() {
    let stack = waiting(&[]).await;
    let policy =
        |allow: &str| serde_json::from_value(json!({ "allow": [allow], "deny": [] })).map(Some);
    let mut held = turn(&stack).await;
    held.options.functions = policy("coder::read-file").unwrap();
    held.options.metadata =
        Some(json!({ "fs_scope": { "root": "/repo", "boundary": "workspace" } }));
    crate::state::put_turn(&stack.deps.iii, &held, 1000)
        .await
        .unwrap();
    let mut req = request("s", "a", Some("a"), None);
    let options = req.options.as_mut().unwrap();
    options.after_turn = true;
    options.functions = policy("*").unwrap();
    options.metadata = Some(json!({ "message_id": "a" }));
    Box::pin(handle_call(&stack.deps, req)).await.unwrap();

    end_turn(&stack.deps, "s").await;

    let next = turn(&stack).await;
    assert_ne!(next.turn_id, held.turn_id);
    assert!(next.options.keeps_to_folder());
    assert_eq!(next.options.filesystem_root(), Some("/repo"));
    assert_eq!(next.options.functions, held.options.functions);
}

// Prevents: a message that waited over a restart starting by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_holds_it_without_being_asked_to() {
    let stack = waiting(&[]).await;
    let mut req = request("s", "a", Some("a"), None);
    req.options.as_mut().unwrap().after_turn = true;
    Box::pin(handle_call(&stack.deps, req)).await.unwrap();

    crate::held_queue::hold_at_boot(&stack.deps).await.unwrap();
    end_turn(&stack.deps, "s").await;

    assert_eq!(queue(&stack).await, ["[a]"]);
    assert_eq!(transcript(&stack), ["old"]);
}

// Prevents: a turn that starts after a Stop only because a message waits for a question,
// and then reads nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_a_stop_nothing_starts_for_one_behind_a_question() {
    let stack = waiting(&[]).await;
    asks(&stack, "an earlier turn").await;
    assert!(after_a_stop::stop(&stack).await);
    write_later(&stack, "a", "a").await;

    step(&stack, after_a_stop::FIRST).await;

    assert!(after_a_stop::started(&stack).is_empty());
    let ended = turn(&stack).await;
    assert_eq!(ended.status, TurnStatus::Cancelled);
    assert!(!ended.continues);
    assert_eq!(queue(&stack).await, ["a"]);
}

// Prevents: a Stop in a chat without a turn that leaves a message free to start by itself
// once the question is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_without_a_turn_holds_what_waits_for_a_question() {
    let stack = later(&["a"]).await;
    asks(&stack, after_a_stop::FIRST).await;
    end_turn(&stack.deps, "s").await;
    assert_eq!(queue(&stack).await, ["a"]);

    after_a_stop::stop(&stack).await;

    assert_eq!(queue(&stack).await, ["[a]"]);
}

// Prevents: a harness that dies just before it writes the message, and then starts the
// promised turn without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_promised_turn_without_its_message_does_not_start() {
    let stack = later(&["a"]).await;
    let reply = json!({ "entry_id": "reply", "message": { "role": "assistant",
        "content": [{ "type": "text", "text": "Done" }], "stop_reason": "end",
        "model": "m", "provider": "p", "timestamp": 2 } });
    let add = |data: &mut Data| data.messages.get_mut("s").unwrap().push(reply);
    add(&mut stack.data.lock().unwrap());
    let mut promised = turn(&stack).await;
    promised.status = TurnStatus::Completed;
    promised.continues = true;
    crate::state::put_turn(&stack.deps.iii, &promised, 1000)
        .await
        .unwrap();
    crate::held_queue::hold_at_boot(&stack.deps).await.unwrap();

    step(&stack, after_a_stop::FIRST).await;

    assert!(after_a_stop::started(&stack).is_empty());
    assert_eq!(queue(&stack).await, ["[a]"]);
    assert!(!turn(&stack).await.continues);
}

// Prevents: a message from before the chat was held to a folder taking it back to another.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn picks_do_not_leave_the_folder_the_chat_is_held_to() {
    let stack = waiting(&[]).await;
    let plain = turn(&stack).await.options;
    let options = |scope: Value| {
        let mut options = plain.clone();
        options.metadata = Some(json!({ "fs_scope": scope }));
        options
    };
    let picks = crate::stands_alone::Picks::of(&options(json!({ "root": "/other" })));
    let mut held = options(json!({ "root": "/repo", "boundary": "workspace" }));

    picks.apply(&mut held);
    assert_eq!(held.filesystem_root(), Some("/repo"));
    assert!(held.keeps_to_folder());

    // Further inside it is fine, and a chat that is held to nothing goes where it is sent.
    let inside = crate::stands_alone::Picks::of(&options(json!({ "root": "/repo/web" })));
    inside.apply(&mut held);
    assert_eq!(held.filesystem_root(), Some("/repo/web"));
    let mut free = options(json!({ "root": "/repo" }));
    picks.apply(&mut free);
    assert_eq!(free.filesystem_root(), Some("/other"));
}

// Prevents: what the person set to be asked first being lost with a message that waits:
// when it goes into the running turn after all, gets its own, or is taken out and edited.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_policy_that_asks_stays_with_a_waiting_message() {
    async fn asks_first(stack: &Stack) -> bool {
        let functions = turn(stack).await.options.functions;
        functions.is_some_and(|f| f.ask == Some(vec!["shell::exec".to_string()]))
    }
    async fn waits_with_it() -> Stack {
        let stack = waiting(&[]).await;
        let mut req = request("s", "a", Some("a"), None);
        req.options = serde_json::from_value(json!({ "after_turn": true,
            "functions": { "allow": ["*"], "ask": ["shell::exec"] } }))
        .unwrap();
        let sent = Box::pin(handle_call(&stack.deps, req)).await.unwrap();
        assert_eq!(sent.queued, Some(true));
        stack
    }

    let stack = waits_with_it().await;
    assert_eq!(send_now(&stack, "a").await, Sent::Joined);
    next_step(&stack).await;
    assert_eq!(transcript(&stack), ["old", "a"]);
    assert!(asks_first(&stack).await, "sent now");

    let stack = waits_with_it().await;
    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack), ["old", "a"]);
    assert!(asks_first(&stack).await, "its own turn");

    let stack = waits_with_it().await;
    let taken = json!({ "session_id": "s", "entry_id": "e_idem_a" });
    let taken = serde_json::from_value(taken).unwrap();
    assert!(unqueue(&stack.deps, taken).await.unwrap().removed);
    write_later(&stack, "a, better", "b").await;
    end_turn(&stack.deps, "s").await;
    assert_eq!(transcript(&stack), ["old", "b"]);
    assert!(asks_first(&stack).await, "edited");
}

/// The person opens the message `key` to edit it (`true`), or is done (`false`).
async fn editing(stack: &Stack, key: &str, held: bool) -> bool {
    let req = HoldQueuedRequest {
        session_id: "s".into(),
        entry_id: format!("e_idem_{key}"),
        held,
    };
    let answer = Box::pin(hold_queued::handle(&stack.deps, req)).await;
    answer.unwrap().held
}

// Prevents: the agent reading a message while the person still changes it, and one that
// loses its place or its words for being edited.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_that_is_edited_waits_at_its_place() {
    let stack = waiting(&[("a", "a"), ("b", "b")]).await;
    assert!(editing(&stack, "a", true).await);
    next_step(&stack).await;
    assert_eq!(transcript(&stack), ["old", "b"]);
    assert_eq!(queue(&stack).await, ["[a]"]);

    let edit = json!({ "session_id": "s", "entry_id": "e_idem_a", "message": "a, better" });
    let edit = serde_json::from_value(edit).unwrap();
    assert!(edit_queued(&stack.deps, edit).await.unwrap().updated);
    assert!(!editing(&stack, "a", false).await);
    next_step(&stack).await;
    assert_eq!(transcript(&stack), ["old", "b", "a"]);
    let said = stack.data.lock().unwrap().messages["s"].last().cloned();
    assert!(said.unwrap().to_string().contains("a, better"));
    assert!(!editing(&stack, "a", true).await, "it has left the queue");
}

// Prevents: a message nobody starts because its turn ended while it was open, and the
// person's next message taking it along half-written.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_that_was_edited_starts_once_the_person_is_done() {
    let stack = later(&["a"]).await;
    assert!(editing(&stack, "a", true).await);
    end_turn(&stack.deps, "s").await;
    assert_eq!(turn(&stack).await.status, TurnStatus::Completed);
    write(&stack, "b", "b").await;
    assert_eq!(transcript(&stack), ["old", "b"]);
    end_turn(&stack.deps, "s").await;
    assert_eq!(queue(&stack).await, ["[a]"]);

    assert!(!editing(&stack, "a", false).await);
    assert_eq!(transcript(&stack), ["old", "b", "a"]);
    assert_eq!(turn(&stack).await.status, TurnStatus::Running);
}

// Prevents: a stopped chat, or one that started again, that goes on by itself because the
// person closed an edit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_or_a_restart_outlasts_the_edit() {
    let stack = later(&["a"]).await;
    assert!(editing(&stack, "a", true).await);
    stopped(&stack).await;
    assert!(editing(&stack, "a", false).await);
    assert_eq!(queue(&stack).await, ["[a]"]);
    assert!(after_a_stop::started(&stack).is_empty());

    let stack = later(&["a"]).await;
    assert!(editing(&stack, "a", true).await);
    crate::held_queue::hold_at_boot(&stack.deps).await.unwrap();
    assert!(editing(&stack, "a", false).await);
    resumed(&stack).await;
    assert_eq!(queue(&stack).await, ["a"]);
}

// Prevents: a `/clear` behind an edited message that nothing starts, because the message was
// taken out after the turn had ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_waits_behind_an_edited_one_goes_on_without_it() {
    let stack = waiting(&[("a", "a"), ("/clear", "clear")]).await;
    assert!(editing(&stack, "a", true).await);
    end_turn(&stack.deps, "s").await;
    assert_eq!(queue(&stack).await, ["[a]", "clear"]);

    let taken = json!({ "session_id": "s", "entry_id": "e_idem_a" });
    let taken = serde_json::from_value(taken).unwrap();
    assert!(unqueue(&stack.deps, taken).await.unwrap().removed);
    soon(&stack, "clear").await;
    assert_eq!(transcript(&stack).last().unwrap(), "clear");
}

/// [`later`] while hooks on `points` answer `answer`.
async fn later_with_hook(points: &[crate::hooks::HookPoint], answer: Value) -> Stack {
    let stack = Stack::with_hook(points, answer).await;
    stack.reset("s", TurnStatus::Running).await;
    stack
}

/// The inputs a hook got at `point`.
fn asked(stack: &Stack, point: &str) -> Vec<Value> {
    let data = stack.data.lock().unwrap();
    let hooks = data.calls.iter().filter(|(f, _)| f == "test::hook");
    let inputs = hooks.map(|(_, input)| input.clone());
    inputs.filter(|input| input["point"] == point).collect()
}

async fn write_later_on(stack: &Stack, key: &str, model: &str) {
    let mut req = request("s", key, Some(key), None);
    req.model = Some(model.into());
    req.options.as_mut().unwrap().after_turn = true;
    let sent = Box::pin(handle_call(&stack.deps, req)).await.unwrap();
    assert_eq!(sent.queued, Some(true), "{key}");
}

// Prevents: a chat that a hook keeps on its model leaving it with a message that waited,
// at the end of the turn or when the person goes on after a Stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_message_keeps_the_model_a_hook_decides_about() {
    use crate::hooks::HookPoint::{PostModelSwitch, PreModelSwitch};
    let refusal = json!({"decision": "deny", "reason": "This chat stays local."});

    let stack = later_with_hook(&[PreModelSwitch, PostModelSwitch], refusal.clone()).await;
    let before = turn(&stack).await;
    write_later_on(&stack, "a", "another").await;
    end_turn(&stack.deps, "s").await;
    let next = turn(&stack).await;
    assert_ne!(next.turn_id, before.turn_id, "it has its turn");
    assert_eq!(next.options.model, before.options.model);
    assert_eq!(next.options.provider, before.options.provider);
    assert_eq!(asked(&stack, "post_model_switch").len(), 0);

    let stack = later_with_hook(&[PreModelSwitch], refusal).await;
    write_later_on(&stack, "a", "another").await;
    stopped(&stack).await;
    resumed(&stack).await;
    let next = turn(&stack).await;
    assert_ne!(next.turn_id, before.turn_id, "it has its turn");
    assert_eq!(next.options.model, before.options.model);
}

// Prevents: a switch that a waiting message makes going by unnoticed, since its turn starts
// with the model already in place.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_switch_of_a_waiting_message_is_told() {
    let points = [crate::hooks::HookPoint::PostModelSwitch];
    let stack = later_with_hook(&points, json!({})).await;
    let before = turn(&stack).await.options.model;
    write_later_on(&stack, "a", "another").await;
    end_turn(&stack.deps, "s").await;
    let told = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Some(input) = asked(&stack, "post_model_switch").pop() {
                break input;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the hook hears of it");
    assert_eq!(told["turn_id"], turn(&stack).await.turn_id.as_str());
    assert_eq!(told["switch"]["from"]["model"], before.as_str());
    assert_eq!(told["switch"]["to"]["model"], "another");
}

// Prevents: a switch told of a turn that never started. The ended one has the model already.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_switch_whose_turn_did_not_start_is_not_told() {
    let points = [crate::hooks::HookPoint::PostModelSwitch];
    let stack = later_with_hook(&points, json!({})).await;
    let last = turn(&stack).await;
    let to = crate::hooks::ModelRef::of(&last.options);
    let from = crate::hooks::ModelRef {
        model: "before".into(),
        ..to.clone()
    };
    let switch = || {
        Some(crate::hooks::ModelSwitch {
            from: from.clone(),
            to: to.clone(),
        })
    };
    crate::stands_alone::tell_switch(&stack.deps, "s", &last.turn_id, switch()).await;
    // Told in the background: this one comes after it, and is the only one.
    crate::stands_alone::tell_switch(&stack.deps, "s", "t-before", switch()).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while asked(&stack, "post_model_switch").is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the one that started is told");
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(asked(&stack, "post_model_switch").len(), 1);
}

// Prevents: a command that a hook would stop coming in by editing a message that waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_message_becomes_no_command_a_hook_stops() {
    let refusal = json!({"decision": "deny", "reason": "This chat keeps every word."});
    let stack = later_with_hook(&[crate::hooks::HookPoint::PreCommand], refusal).await;
    write_later(&stack, "a", "a").await;
    let edit = |text: &str| {
        let edit = json!({ "session_id": "s", "entry_id": "e_idem_a", "message": text });
        Box::pin(edit_queued(
            &stack.deps,
            serde_json::from_value(edit).unwrap(),
        ))
    };

    for command in ["/clear", "/compact", "/compact keep the ids"] {
        let error = edit(command).await.unwrap_err();
        let code = error.rejected_code();
        assert_eq!(code.as_deref(), Some("command_refused"), "{command}");
        let row = rows(&stack).await.remove(0);
        assert!(row.alone.is_none(), "{command}: it waits on as it was");
        assert!(json!(row.message).to_string().contains("\"a\""));
    }
    assert_eq!(asked(&stack, "pre_command").len(), 3);
    assert!(edit("a, better").await.unwrap().updated);
    assert_eq!(asked(&stack, "pre_command").len(), 3, "that is no command");
}
