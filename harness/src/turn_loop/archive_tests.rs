//! `harness::archive-after-turn`: the call inside a turn, and what the end of
//! that turn does with it.
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::types::turn::{AfterTurn, ArchiveWish, StartedBy};

const ID: &str = crate::archive_after_turn::ID;
const PUT_AWAY: &str = "Put away, as you asked.";
const NOT_CHECKED: &str =
    "Not put away: it could not be checked whether something in it is still open.";
const NEWS: &str = "Not put away: something new came in.";

// ── the call ──

/// A step whose only call is this one, with `args`.
fn asks(args: Value) -> Value {
    let mut reply = call_reply(ID);
    reply["content"][0]["arguments"]["payload"] = args;
    reply
}

/// What the turn holds of the person's message `entry_id`, which it took in.
fn from_the_person(entry_id: &str) -> Value {
    json!({ "written_at": 5, "sends": [{ "session_id": "s", "turn_id": "t1",
        "entry_id": entry_id, "ts": 1, "person": true }] })
}

/// The step of a turn the person just wrote in, with `more` in the engine's answers.
async fn call_with(args: Value, more: Value) -> (Value, Vec<(String, Value)>, Value) {
    let mut hooks = json!({ "during_generate": from_the_person("e_user") });
    merge(&mut hooks, more);
    let (result, calls, turn) = generate_observed(asks(args), hooks).await;
    result.unwrap();
    (answer(&calls), calls, turn)
}

fn merge(into: &mut Value, more: Value) {
    for (key, value) in more.as_object().unwrap() {
        into[key] = value.clone();
    }
}

/// The one result the model reads.
fn answer(calls: &[(String, Value)]) -> Value {
    let results: Vec<&Value> = calls
        .iter()
        .filter(|(function, data)| {
            function == "session::append" && data["message"]["function_id"] == ID
        })
        .map(|(_, data)| &data["message"])
        .collect();
    assert_eq!(results.len(), 1, "{calls:?}");
    results[0].clone()
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

fn called(calls: &[(String, Value)], function: &str) -> bool {
    calls.iter().any(|(called, _)| called == function)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_wish_waits_on_the_turn_and_asks_nobody() {
    let gate =
        json!({ "harness::hook::on-pre-call": {"decision": "hold", "held_by": "test::gate"} });
    let (result, calls, turn) = call_with(json!({}), gate).await;
    assert_eq!(result["is_error"], false, "{result}");
    assert_eq!(
        result["details"],
        json!({ "ok": true, "note":
            "This chat is put away once this turn is over, if nothing in it is still open." })
    );
    assert_eq!(
        turn["after_turn"],
        json!({ "archive": { "after_entry_id": "e_user", "by": "person" } })
    );
    assert!(!pre_call_ran(&calls), "no card: {calls:?}");
    assert!(!called(&calls, ID) && !called(&calls, "session::archive"));
    assert!(queues_a_step(&calls), "the model reads the answer");
    // Stored before the result says so.
    let at = |found: &dyn Fn(&str, &Value) -> bool| {
        calls
            .iter()
            .position(|(function, data)| found(function, data))
    };
    let stored =
        at(&|function, data| function == "state::set" && !data["value"]["after_turn"].is_null());
    let said =
        at(&|function, data| function == "session::append" && data["message"]["function_id"] == ID);
    assert!(stored.unwrap() < said.unwrap());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_beside_the_call_stays_the_answer_of_the_turn() {
    let mut reply = asks(json!({}));
    let call = reply["content"][0].clone();
    reply["content"] = json!([{ "type": "text", "text": "The form is fixed." }, call]);
    let hooks = json!({ "during_generate": from_the_person("e_user") });
    let (result, _, turn) = generate_observed(reply, hooks).await;
    assert_eq!(result.unwrap().next_step, Some(2));
    assert_eq!(turn["kept_reply"], "The form is fixed.");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_that_cannot_be_met_is_refused_with_its_reason() {
    let of = |metadata: Value| {
        json!({
            "session::get": { "meta": { "session_id": "s", "metadata": metadata } },
            "session::get of s_root": { "meta": { "session_id": "s_root", "metadata": {} } },
        })
    };
    for (args, more, reason) in [
        (
            json!({ "session_id": "s_other" }),
            json!({}),
            "unknown field `session_id`: harness::archive-after-turn takes none",
        ),
        (
            json!({}),
            of(json!({ "parent_session_id": "s_root" })),
            "This does not work in a sub-agent",
        ),
        (
            json!({}),
            of(json!({ "spawned_by": "harness" })),
            "This does not work in a sub-agent",
        ),
        (
            json!({}),
            of(json!({ "side_chat_of": "s_root" })),
            "This does not work in a side chat",
        ),
    ] {
        let (result, calls, turn) = call_with(args, more).await;
        assert_eq!(result["is_error"], true, "{result}");
        assert!(text(&result).starts_with(reason), "{reason}: {result}");
        assert!(turn.get("after_turn").is_none(), "{reason}: {turn}");
        assert!(queues_a_step(&calls), "{reason}: the turn goes on");
    }
}

/// The turn of a sub-agent says so itself, whatever its session's metadata does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sub_agents_turn_is_refused() {
    for link in [
        json!({ "depth": 1 }),
        json!({ "parent": { "session_id": "p", "turn_id": "t", "function_call_id": "c" } }),
        json!({ "display_parent_session_id": "p" }),
    ] {
        let ((), calls, turn) = {
            let reply = Some(asks(json!({})));
            let hooks = json!({ "during_generate": from_the_person("e_user") });
            run_on_fake_engine(json!({}), json!([]), reply, hooks, |deps| async move {
                let mut record = stored(&deps).await;
                merge_into(&mut record, link);
                put(&deps, &record).await;
                step_one(deps).await.unwrap();
            })
            .await
        };
        let result = answer(&calls);
        assert!(
            text(&result).starts_with("This does not work in a sub-agent"),
            "{result}"
        );
        assert!(turn.get("after_turn").is_none(), "{turn}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_manager_that_cannot_archive_is_named_at_the_call() {
    for (listed, too_old) in [
        (&[ID, "session::get"][..], true),
        (&[ID, "session::archive"][..], false),
    ] {
        let hooks = json!({
            "during_generate": from_the_person("e_user"),
            "engine::functions::info": { "functions": [
                { "function_id": "session::archive", "error": "not_found" }] },
        });
        let reply = Some(asks(json!({})));
        let (_, calls, turn) =
            run_on_fake_engine(json!({}), json!([]), reply, hooks, |deps| async move {
                step_one_with_registry(deps, Some(listed)).await.unwrap();
            })
            .await;
        let result = answer(&calls);
        assert_eq!(result["is_error"], too_old, "{result}");
        assert_eq!(turn.get("after_turn").is_none(), too_old, "{turn}");
        if too_old {
            assert!(
                text(&result).contains("too old to archive chats"),
                "{result}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_needs_no_allow_entry_and_a_deny_refuses_it() {
    for (functions, denied) in [
        (
            json!({ "allow": ["session::get"], "deny": [], "expose": "agent_call" }),
            false,
        ),
        (
            json!({ "allow": ["*"], "deny": [ID], "expose": "agent_call" }),
            true,
        ),
    ] {
        let (result, _, turn) = call_with(json!({}), json!({ "turn_functions": functions })).await;
        assert_eq!(result["is_error"], denied, "{result}");
        assert_eq!(turn.get("after_turn").is_none(), denied, "{turn}");
    }
}

/// The message of an observer that fired, as the transcript has it.
fn an_event() -> Value {
    json!([{ "entry_id": "e_fire_w_1",
        "origin": { "notification": true, "binding": "w" },
        "message": { "role": "user", "timestamp": 2,
            "content": [{ "type": "text", "text": "[notification] merged" }] } }])
}

/// An event wakes the chat, its turn calls it, and the chat is put away: the
/// line says that nobody typed anything just before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_an_event_woke_puts_its_chat_away_and_says_so() {
    let (reply, hooks) = (Some(asks(json!({}))), chat(json!({})));
    let drive = |deps: Deps| async move {
        step_one(deps.clone()).await.unwrap();
        let mut record = stored(&deps).await;
        let guard = deps.locks.guard("s").await;
        let session = deps.session().await;
        Box::pin(finalize_completed(&deps, &session, &mut record, None))
            .await
            .unwrap();
        drop(guard);
        settled(&deps).await;
    };
    let (_, calls, _) = run_on_fake_engine(json!({}), an_event(), reply, hooks, drive).await;
    let result = answer(&calls);
    assert_eq!(result["is_error"], false, "{result}");
    assert!(called(&calls, "session::archive"));
    assert_eq!(
        lines(&calls),
        ["Put away after an event, as you asked earlier."]
    );
    assert_eq!(written_by(&calls), "event");
}

// ── the end of the turn ──

#[derive(Clone, Copy, Debug)]
enum End {
    Completed,
    Failed,
    Cancelled,
}

/// What the engine answers for a chat with nothing open, but for `more`.
fn chat(more: Value) -> Value {
    let mut hooks = json!({
        "harness::on-turn-completed": {},
        "session::list": { "sessions": [] },
        "approval::list-pending": { "pending": [] },
        "session::archive": { "changed": true },
        "shell::list": { "jobs": [] },
    });
    merge(&mut hooks, more);
    hooks
}

async fn stored(deps: &Deps) -> TurnRecord {
    crate::state::get_turn_unhydrated(&deps.iii, "s", 2_000)
        .await
        .unwrap()
        .unwrap()
}

fn merge_into(record: &mut TurnRecord, more: Value) {
    let mut value = serde_json::to_value(&*record).unwrap();
    merge(&mut value, more);
    *record = serde_json::from_value(value).unwrap();
}

async fn put(deps: &Deps, record: &TurnRecord) {
    crate::state::put_turn(&deps.iii, record, 2_000)
        .await
        .unwrap();
}

/// Wait until nobody wants the chat's lock any more: the look is through.
async fn settled(deps: &Deps) {
    let mut free = 0;
    while free < 10 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        free = match deps.locks.try_guard("s") {
            Some(_) => free + 1,
            None => 0,
        };
    }
}

fn the_wish() -> Option<AfterTurn> {
    Some(AfterTurn {
        archive: Some(ArchiveWish {
            after_entry_id: Some("e_user".into()),
            by: StartedBy::Person,
        }),
    })
}

/// End turn `t1`, which asked for its chat to be put away, under the lock its
/// step holds. `before` changes the turn or the chat first; `meanwhile` runs
/// when the look already waits for that lock. Answers every call, once nobody
/// wants the chat any more, and the stored turn.
async fn end(
    hooks: Value,
    messages: Value,
    refuse: fn(&str, &Value) -> bool,
    how: End,
    before: impl AsyncFnOnce(&Deps, &mut TurnRecord),
    meanwhile: impl AsyncFnOnce(&Deps),
) -> (Vec<(String, Value)>, Value) {
    let drive = |deps: Deps| async move {
        let mut record = stored(&deps).await;
        merge_into(&mut record, from_the_person("e_user"));
        record.after_turn = the_wish();
        put(&deps, &record).await;
        before(&deps, &mut record).await;
        let session = deps.session().await;
        let guard = deps.locks.guard("s").await;
        let ended = match how {
            End::Completed => {
                Box::pin(finalize_completed(&deps, &session, &mut record, None)).await
            }
            End::Failed => {
                let boom = INTERNAL_FAILURE;
                Box::pin(finalize_failed(&deps, &session, &mut record, "boom", boom)).await
            }
            End::Cancelled => {
                Box::pin(finalize_cancelled(&deps, &session, &mut record, "stop")).await
            }
        };
        assert!(ended.unwrap().status.is_terminal());
        // Not every end looks: one that was cut short says so at once.
        for _ in 0..60 {
            if deps.locks.waited_for("s") {
                meanwhile(&deps).await;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        drop(guard);
        settled(&deps).await;
    };
    let (_, calls, turn) =
        run_on_faulty_engine(json!({}), messages, None, hooks, refuse, drive).await;
    (calls, turn)
}

/// [`end`] of a turn that completes, with nothing refused and nothing meanwhile.
async fn completes(
    more: Value,
    before: impl AsyncFnOnce(&Deps, &mut TurnRecord),
) -> (Vec<(String, Value)>, Value) {
    let (hooks, none) = (chat(more), json!([]));
    end(
        hooks,
        none,
        |_, _| false,
        End::Completed,
        before,
        async |_| {},
    )
    .await
}

/// The lines the chat got about it.
fn lines(calls: &[(String, Value)]) -> Vec<&str> {
    calls
        .iter()
        .filter(|(function, data)| {
            function == "session::append"
                && data["custom"]["data"]["reason"] == "archive-after-turn"
        })
        .map(|(_, data)| {
            assert_eq!(data["custom"]["custom_type"], "notice");
            data["custom"]["data"]["message"].as_str().unwrap()
        })
        .collect()
}

/// Who the one line says started the turn.
fn written_by(calls: &[(String, Value)]) -> &str {
    let mut found = calls
        .iter()
        .filter_map(|(_, data)| data["custom"]["data"]["by"].as_str());
    let by = found.next().expect("a line");
    assert_eq!(found.next(), None);
    by
}

#[track_caller]
fn assert_open(calls: &[(String, Value)], line: &str) {
    assert_eq!(lines(calls), [line], "{calls:?}");
    assert!(!called(calls, "session::archive"), "{line}: {calls:?}");
}

#[track_caller]
fn assert_put_away(calls: &[(String, Value)]) {
    assert_eq!(lines(calls), [PUT_AWAY], "{calls:?}");
    assert_eq!(written_by(calls), "person");
    assert!(called(calls, "session::archive"));
}

async fn watch(deps: &Deps, id: &str, source: &str, owner: &str, more: Value) {
    let mut binding = json!({
        "id": id, "owner": { "session_id": owner },
        "source": { "function_id": source },
        "target": { "function_id": crate::functions::SEND_ID },
        "created_at": 1,
    });
    merge(&mut binding, more);
    let scope = crate::state::BINDING_SCOPE;
    crate::state::state_set(&deps.iii, scope, id, binding, 2_000)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_with_nothing_open_is_put_away_after_its_completion_is_out() {
    let (calls, turn) = completes(json!({}), async |_, _| {}).await;
    let at = |found: &str| calls.iter().position(|(function, _)| function == found);
    let archived = at("session::archive").expect("archived");
    assert!(at("harness::on-turn-completed").unwrap() < archived);
    assert_eq!(calls[archived].1, json!({ "session_id": "s" }));
    assert_put_away(&calls);
    // It ends with its turn: no write of the finished one still holds it, so a
    // harness that dies here has nothing to archive later.
    let finished: Vec<&Value> = calls
        .iter()
        .filter(|(function, data)| {
            function == "state::set"
                && data["scope"] == "harness_turn"
                && data["value"]["status"] == "completed"
        })
        .map(|(_, data)| &data["value"])
        .collect();
    assert!(!finished.is_empty());
    assert!(finished.iter().all(|turn| turn.get("after_turn").is_none()));
    assert!(turn.get("after_turn").is_none(), "{turn}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_that_asked_for_nothing_leaves_its_chat_alone() {
    let (calls, _) = completes(json!({}), async |_, record| record.after_turn = None).await;
    assert_eq!(lines(&calls), Vec::<&str>::new());
    assert!(!called(&calls, "session::archive"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_waits_for_the_person_keeps_the_chat_open() {
    let card = |session: &str, more: Value| {
        let mut card = json!({ "session_id": session, "question_id": "q", "turn_id": "t1",
            "questions": [{ "header": "Colour", "question": "Which colour?",
                "options": [{ "label": "Red" }, { "label": "Blue" }] }],
            "about": { "class": "scope" }, "asked_at": 1, "on_expiry": "block",
            "state": "open" });
        merge(&mut card, more);
        json!({ "harness_ask": [card] })
    };
    let held = |session: &str| {
        json!({ "approval::list-pending": { "pending": [
            { "session_id": session, "function_call_id": "c", "function_id": "shell::exec" }] } })
    };
    let with_relative = |link: &str, mut more: Value| {
        let mut metadata = json!({});
        metadata[link] = json!("s");
        more["session::list"] = json!({ "sessions": [
            { "session_id": "s_2", "status": "done", "metadata": metadata }] });
        more
    };
    let permission = "Not put away: it still waits for your permission.";
    let question = "Not put away: a question is still open.";
    for (more, line) in [
        (card("s", json!({})), question),
        (card("s", json!({ "permission": { "v": 2 } })), permission),
        (
            card("s", json!({ "trust": { "v": 2 } })),
            "Not put away: it still asks whether to trust a folder.",
        ),
        (held("s"), permission),
        (with_relative("parent_session_id", held("s_2")), permission),
        (
            with_relative("side_chat_of", card("s_2", json!({}))),
            question,
        ),
        // A gate that answers no list: what it holds is unknown.
        (json!({ "approval::list-pending": {} }), NOT_CHECKED),
    ] {
        let (calls, _) = completes(more, async |_, _| {}).await;
        assert_open(&calls, line);
    }
    // Another chat's, and an answered one, are not this chat's.
    for more in [
        held("s_other"),
        card("s_other", json!({})),
        card("s", json!({ "state": "answered" })),
    ] {
        let (calls, _) = completes(more, async |_, _| {}).await;
        assert_put_away(&calls);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sub_agent_or_a_side_chat_that_still_works_keeps_it_open() {
    let relative = |link: &str, status: &str| {
        let mut metadata = json!({});
        metadata[link] = json!("s");
        json!({ "session::list": { "sessions": [
            { "session_id": "s_2", "status": status, "metadata": metadata }] } })
    };
    let sub_agent = "Not put away: a sub-agent of it is still working.";
    let mut unwritten = relative("parent_session_id", "done");
    unwritten["turn of s_2"] = json!({ "session_id": "s_2", "turn_id": "t2",
        "status": "awaiting_functions", "step": 1, "turn_count": 1, "depth": 1,
        "options": { "model": "fake", "max_turns": 16 }, "created_at": 1, "updated_at": 1 });
    for (more, line) in [
        (relative("parent_session_id", "working"), sub_agent),
        (unwritten, sub_agent),
        (
            relative("side_chat_of", "working"),
            "Not put away: a side chat of it is still working.",
        ),
    ] {
        let (calls, _) = completes(more, async |_, _| {}).await;
        assert_open(&calls, line);
    }
    let (calls, _) = completes(relative("parent_session_id", "done"), async |_, _| {}).await;
    assert_put_away(&calls);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_it_still_watches_keeps_it_open() {
    let once = json!({ "once": true });
    // A rule that repeats, whatever it calls, however often it has fired.
    let repeats = json!({ "fires": 3, "target": { "function_id": "slack::post" } });
    // It fired its last time, but its message is not here yet.
    let on_its_way = json!({ "lifecycle": once, "fires": 1, "claimed_at": 9 });
    let of_a_sub_agent = json!({ "sessions": [{ "session_id": "s_2", "status": "done",
        "metadata": { "parent_session_id": "s" } }] });
    for (source, owner, more, line) in [
        (
            "cron::on-tick",
            "s",
            repeats.clone(),
            "it still watches cron::on-tick",
        ),
        (
            "cron::on-tick",
            "s_2",
            repeats,
            "it still watches cron::on-tick",
        ),
        (
            "harness::on-timer",
            "s",
            json!({}),
            "a timer of it is still running",
        ),
        ("a::on-done", "s", on_its_way, "it still watches a::on-done"),
        (
            "harness::child-report",
            "s",
            json!({ "lifecycle": once }),
            "a sub-agent of it has not reported back yet",
        ),
    ] {
        let hooks = json!({ "session::list": of_a_sub_agent });
        let (calls, _) = completes(hooks, async |deps, _| {
            watch(deps, "w", source, owner, more).await
        })
        .await;
        assert_open(&calls, &format!("Not put away: {line}."));
    }
}

/// Its record can still be there for a moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_one_time_observer_that_has_fired_does_not_keep_it_open() {
    let (calls, _) = completes(json!({}), async |deps, record| {
        record.created_at = 10;
        let fired = json!({ "lifecycle": { "once": true }, "fires": 1, "claimed_at": 9 });
        watch(deps, "w", "a::on-done", "s", fired).await;
        watch(deps, "x", "a::on-done", "s_other", json!({})).await;
    })
    .await;
    assert_put_away(&calls);
}

/// The work goes on in the background and wakes the chat when it is done: the
/// chat stays, and the wish does not wait for that later turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_that_ends_with_work_in_the_background_keeps_its_chat_and_drops_the_wish() {
    let (calls, turn) = completes(json!({}), async |deps, _| {
        let once = json!({ "lifecycle": { "once": true } });
        watch(deps, "w", "shell::on-job-finished", "s", once).await;
    })
    .await;
    assert_eq!(completions(&calls), [(json!("t1"), json!(false))]);
    assert_open(
        &calls,
        "Not put away: it still watches shell::on-job-finished.",
    );
    assert!(turn.get("after_turn").is_none(), "{turn}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_it_left_running_keeps_it_open() {
    let started = json!([{ "entry_id": "e_job", "message": {
        "role": "function_result", "function_call_id": "c", "function_id": "shell::exec_bg",
        "content": [], "details": { "job_id": "j1", "argv": ["npm", "run", "dev"] },
        "is_error": false, "timestamp": 3 } }]);
    for (id, status, open) in [
        ("j1", "running", true),
        ("j1", "finished", false),
        // Somebody else's.
        ("j2", "running", false),
    ] {
        let hooks = chat(json!({ "shell::list": { "jobs": [{ "id": id, "status": status }] } }));
        let (messages, refuse) = (started.clone(), |_: &str, _: &Value| false);
        let nothing = async |_: &Deps, _: &mut TurnRecord| {};
        let (calls, _) = end(
            hooks,
            messages,
            refuse,
            End::Completed,
            nothing,
            async |_| {},
        )
        .await;
        if open {
            assert_open(
                &calls,
                "Not put away: a command it started is still running.",
            );
        } else {
            assert_put_away(&calls);
        }
    }
}

/// Its commands ended with the shell; one that only does not answer says nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_shell_no_command_runs() {
    let started = json!([{ "entry_id": "e_job", "message": {
        "role": "function_result", "function_call_id": "c", "function_id": "shell::exec_bg",
        "content": [], "details": { "job_id": "j1" }, "is_error": false, "timestamp": 3 } }]);
    for (listed, gone) in [
        (&["session::get"][..], true),
        (&["session::get", "shell::list"][..], false),
    ] {
        let hooks = chat(json!({ "engine::functions::info": { "functions": [
            { "function_id": "shell::list", "error": "not_found" }] } }));
        let refuse = |function: &str, _: &Value| function == "shell::list";
        let known = async |deps: &Deps, _: &mut TurnRecord| list_functions(deps, listed).await;
        let messages = started.clone();
        let (calls, _) = end(hooks, messages, refuse, End::Completed, known, async |_| {}).await;
        if gone {
            assert_put_away(&calls);
        } else {
            assert_open(&calls, NOT_CHECKED);
        }
    }
}

/// The end itself fails after the write that dropped the wish.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_end_that_fails_says_that_the_chat_stays() {
    for how in [End::Completed, End::Failed, End::Cancelled] {
        let refuse = |function: &str, data: &Value| {
            function.ends_with("state::list") && data["scope"] == "harness_ask"
        };
        let drive = |deps: Deps| async move {
            let mut record = stored(&deps).await;
            record.after_turn = the_wish();
            put(&deps, &record).await;
            let session = deps.session().await;
            let _guard = deps.locks.guard("s").await;
            let boom = INTERNAL_FAILURE;
            let ended = match how {
                End::Completed => {
                    Box::pin(finalize_completed(&deps, &session, &mut record, None)).await
                }
                End::Failed => {
                    Box::pin(finalize_failed(&deps, &session, &mut record, "boom", boom)).await
                }
                End::Cancelled => {
                    Box::pin(finalize_cancelled(&deps, &session, &mut record, "stop")).await
                }
            };
            assert!(ended.is_err());
        };
        let (hooks, none) = (chat(json!({})), json!([]));
        let (_, calls, _) = run_on_faulty_engine(json!({}), none, None, hooks, refuse, drive).await;
        assert_open(&calls, NOT_CHECKED);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_being_compacted_stays_open() {
    let (calls, _) = completes(json!({}), async |deps, _| {
        std::mem::forget(deps.compactions.begin("s", "c1"));
    })
    .await;
    assert_open(&calls, "Not put away: it is still being compacted.");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_that_did_not_end_by_itself_keeps_its_chat() {
    for (how, reason, line) in [
        (End::Failed, None, "this turn failed"),
        (End::Cancelled, None, "this turn was stopped"),
        (
            End::Completed,
            Some("max_turns"),
            "this turn ran out of steps before it was done",
        ),
    ] {
        let (hooks, none) = (chat(json!({})), json!([]));
        let capped = async |_: &Deps, record: &mut TurnRecord| {
            record.stop_reason = reason.map(str::to_string);
        };
        let (calls, turn) = end(hooks, none, |_, _| false, how, capped, async |_| {}).await;
        assert_open(&calls, &format!("Not put away: {line}."));
        assert!(turn.get("after_turn").is_none(), "{how:?}: {turn}");
    }
}

/// A message that waits as the turn ends gets the next turn, which knows nothing
/// of the wish. The line stands before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_message_keeps_it_open_and_its_turn_has_no_wish() {
    let (calls, turn) = completes(json!({}), async |deps, _| {
        queue_notification_then_message(deps).await;
    })
    .await;
    assert_open(&calls, NEWS);
    assert_ne!(turn["turn_id"], "t1");
    assert!(turn.get("after_turn").is_none(), "{turn}");
    let line = calls.iter().position(|(function, data)| {
        function == "session::append" && data["custom"]["data"]["message"] == NEWS
    });
    let next = calls
        .iter()
        .position(|(function, _)| function == "harness::turn");
    assert!(line.unwrap() < next.unwrap());
}

/// The turn took it in and answered it before it ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_after_the_call_keeps_it_open() {
    let more = json!([{ "entry_id": "e_more", "message": { "role": "user",
        "timestamp": 2, "content": [{ "type": "text", "text": "One more thing." }] } }]);
    let tap = json!([{ "entry_id": "e_tap", "message": { "role": "custom", "timestamp": 2,
        "custom_type": "a2ui", "content": [{ "type": "text", "text": "Pressed: Undo" }] } }]);
    for messages in [an_event(), more, tap] {
        let refuse = |_: &str, _: &Value| false;
        let nothing = async |_: &Deps, _: &mut TurnRecord| {};
        let hooks = chat(json!({}));
        let (calls, _) = end(
            hooks,
            messages,
            refuse,
            End::Completed,
            nothing,
            async |_| {},
        )
        .await;
        assert_open(&calls, NEWS);
    }
    // What the harness told the model is no message.
    for origin in [json!({ "turn_id": "t1" }), json!({ "skill_update": true })] {
        let note = json!([{ "entry_id": "e_note", "origin": origin,
            "message": { "role": "user", "timestamp": 2,
                "content": [{ "type": "text", "text": "Go on." }] } }]);
        let refuse = |_: &str, _: &Value| false;
        let nothing = async |_: &Deps, _: &mut TurnRecord| {};
        let hooks = chat(json!({}));
        let (calls, _) = end(hooks, note, refuse, End::Completed, nothing, async |_| {}).await;
        assert_put_away(&calls);
    }
}

/// The turn itself completes: its last call did not work out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_last_step_keeps_it_open() {
    let result = |turn: &str, function: &str, failed: bool| {
        json!({ "entry_id": format!("e_{turn}_{function}_{failed}"), "origin": { "turn_id": turn },
            "message": { "role": "function_result", "function_call_id": "c",
                "function_id": function, "content": [], "details": null,
                "is_error": failed, "timestamp": 3 } })
    };
    let push = "shell::exec";
    for (results, open) in [
        (json!([result("t1", push, true)]), true),
        // The call that asked for the archive comes after it.
        (
            json!([result("t1", push, true), result("t1", ID, false)]),
            true,
        ),
        // Tidying up in between makes up for nothing.
        (
            json!([
                result("t1", push, true),
                result("t1", crate::todo::TODO_ID, false),
                result("t1", crate::functions::observe::UNOBSERVE_ID, false),
                result("t1", ID, false),
            ]),
            true,
        ),
        // It was tried again, and worked.
        (
            json!([result("t1", push, true), result("t1", push, false)]),
            false,
        ),
        // An earlier turn's.
        (json!([result("t0", push, true)]), false),
    ] {
        let refuse = |_: &str, _: &Value| false;
        let nothing = async |_: &Deps, _: &mut TurnRecord| {};
        let hooks = chat(json!({}));
        let (calls, _) = end(
            hooks,
            results,
            refuse,
            End::Completed,
            nothing,
            async |_| {},
        )
        .await;
        if open {
            assert_open(&calls, "Not put away: the last step of this turn failed.");
        } else {
            assert_put_away(&calls);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn something_unsent_keeps_it_open() {
    let with = |draft: Value| {
        let mut meta = json!({ "session_id": "s", "metadata": {} });
        merge(&mut meta, draft);
        json!({ "session::get": { "meta": meta } })
    };
    for draft in [
        json!({ "draft": "And one more" }),
        json!({ "draft_attachments": [{ "attachment_id": "a" }] }),
    ] {
        let (calls, _) = completes(with(draft), async |_, _| {}).await;
        assert_open(
            &calls,
            "Not put away: something you wrote in it is still unsent.",
        );
    }
    for (link, place) in [
        ("side_chat_of", "a side chat"),
        ("parent_session_id", "a sub-agent"),
    ] {
        let mut metadata = json!({});
        metadata[link] = json!("s");
        let beside = json!({ "session::list": { "sessions": [{ "session_id": "s_2",
            "status": "done", "metadata": metadata, "draft": "Half a question" }] } });
        let (calls, _) = completes(beside, async |_, _| {}).await;
        let line = format!("Not put away: something you wrote in {place} of it is still unsent.");
        assert_open(&calls, &line);
    }
    let empty = json!({ "draft": " ", "draft_attachments": [] });
    let (calls, _) = completes(with(empty), async |_, _| {}).await;
    assert_put_away(&calls);
}

/// The line that says why it stays names the event too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_that_stays_after_an_event_says_so() {
    let (calls, _) = completes(json!({}), async |deps, record| {
        let wish = record.after_turn.as_mut().unwrap().archive.as_mut();
        wish.unwrap().by = StartedBy::Event;
        watch(deps, "w", "cron::on-tick", "s", json!({})).await;
    })
    .await;
    assert_open(
        &calls,
        "Not put away after an event: it still watches cron::on-tick.",
    );
    assert_eq!(written_by(&calls), "event");
}

/// A send looks up a lot before it writes the message or waits for the lock.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_on_its_way_keeps_it_open() {
    let (calls, _) = completes(json!({}), async |deps, _| {
        let request = json!({ "session_id": "s", "message": "And one more", "model": "fake",
            "idempotency_key": "k" });
        let request = serde_json::from_value(request).unwrap();
        {
            let sending = crate::functions::send::handle_call(deps, request);
            let mut sending = Box::pin(sending);
            assert!(futures_util::poll!(&mut sending).is_pending());
            assert!(deps.locks.is_coming("s"), "counted before it waits");
        }
        assert!(!deps.locks.is_coming("s"), "given up");
        {
            let news = AgentMessage::user_text("[notification] merged");
            let telling = crate::functions::send::inject(deps, "s", news, None, None);
            let mut telling = Box::pin(telling);
            assert!(futures_util::poll!(&mut telling).is_pending());
            assert!(deps.locks.is_coming("s"), "a notification, too");
        }
        std::mem::forget(deps.locks.coming("s"));
    })
    .await;
    assert_open(&calls, NEWS);
}

/// The message waits for the lock the look holds: the look lets it go first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_between_the_look_and_the_archive_keeps_it_open() {
    let (hooks, none) = (chat(json!({})), json!([]));
    let nothing = async |_: &Deps, _: &mut TurnRecord| {};
    let message = async |deps: &Deps| {
        let (sender, asked) = (deps.clone(), Arc::new(tokio::sync::Notify::new()));
        let asks = asked.clone();
        tokio::spawn(async move {
            let lock = sender.locks.guard("s");
            asks.notify_one();
            let _guard = lock.await;
            let mut next = stored(&sender).await;
            next.turn_id = "t2".into();
            next.status = TurnStatus::Running;
            put(&sender, &next).await;
        });
        asked.notified().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let (calls, _) = end(hooks, none, |_, _| false, End::Completed, nothing, message).await;
    assert_open(&calls, NEWS);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_that_fails_keeps_it_open() {
    // The end of the turn reads the chat as well, and is not what this is about.
    static LOOKS: AtomicBool = AtomicBool::new(false);
    let reads: [fn(&str, &Value) -> bool; 7] = [
        |function, _| function == "session::get" && LOOKS.load(Ordering::SeqCst),
        |function, _| function == "session::list",
        |function, _| function == "approval::list-pending",
        |function, data| function.ends_with("state::list") && data["scope"] == "harness_binding",
        |function, data| function.ends_with("state::list") && data["scope"] == "harness_queue",
        |function, _| function == "session::messages",
        |function, _| function == "session::archive",
    ];
    for (n, refuse) in reads.into_iter().enumerate() {
        let (hooks, none) = (chat(json!({})), json!([]));
        let nothing = async |_: &Deps, _: &mut TurnRecord| {};
        LOOKS.store(false, Ordering::SeqCst);
        let looks = async |_: &Deps| LOOKS.store(true, Ordering::SeqCst);
        let (calls, _) = end(hooks, none, refuse, End::Completed, nothing, looks).await;
        assert!(LOOKS.load(Ordering::SeqCst), "{n}: nothing looked");
        let line = if n == 6 {
            "Not put away: archiving it failed."
        } else {
            assert!(!called(&calls, "session::archive"), "{n}: {calls:?}");
            NOT_CHECKED
        };
        assert_eq!(lines(&calls), [line], "{n}: {calls:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_that_is_archived_already_is_left_alone() {
    let archived = json!({ "session::get": { "meta": { "session_id": "s",
        "metadata": { "archived_at": 7 } } } });
    let (calls, _) = completes(archived, async |_, _| {}).await;
    assert_eq!(lines(&calls), Vec::<&str>::new());
    assert!(!called(&calls, "session::archive"));
}
