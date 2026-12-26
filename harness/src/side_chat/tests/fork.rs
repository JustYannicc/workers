//! `harness::fork`, over the same fake engine: a chat copied into a chat of
//! its own.

use super::*;
use crate::fork::{ForkResponse, handle};

impl Fake {
    async fn fork(&self, request: Value) -> Result<ForkResponse, HarnessError> {
        handle(&self.deps, serde_json::from_value(request).unwrap()).await
    }

    fn sessions(&self) -> usize {
        self.data.lock().unwrap().sessions.len()
    }

    fn set_metadata(&self, key: &str, value: Value) {
        let mut data = self.data.lock().unwrap();
        data.sessions.get_mut(MAIN).unwrap()["metadata"][key] = value;
    }

    fn cut_at(&self) -> Value {
        self.calls_to("session::fork").last().unwrap()["entry_id"].clone()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fork_is_a_chat_of_its_own_that_goes_on_where_the_original_was() {
    let fake = Fake::with_conversation().await;
    // The original is a sub-agent, and was a side chat once.
    for key in SPAWN_LINK_KEYS {
        fake.set_metadata(key, json!("x"));
    }
    fake.set_metadata(SIDE_CHAT_QUOTES, json!([]));
    for key in [
        "context_autofix",
        "kanban_ticket",
        "agent_title",
        "subagent_display",
    ] {
        fake.set_metadata(key, json!("x"));
    }
    fake.set_metadata("linked", json!(["acme/shop#7"]));
    let mut below = main_record();
    below.depth = 2;
    fake.put_turn(&below).await;
    let before = fake.session(MAIN);

    let forked = fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    let copy = fake.session(&forked.session_id);
    assert_eq!(forked.meta, copy);
    assert_eq!(copy["forked_from"], MAIN);
    assert_eq!(copy["title"], "Webhook retries (fork)");
    assert_eq!(copy["description"], "");
    assert_eq!(
        copy["metadata"],
        json!({ "project_id": "prj_1", "fs_scope": { "root": "/w/web" },
                "linked": ["acme/shop#7"] }),
        "the project, the folder and the links, and nothing of whose it was"
    );
    assert_eq!(fake.cut_at(), "e_a2");
    assert_eq!(fake.session(MAIN), before, "the original stays as it was");
    assert!(
        fake.calls_to("session::append").is_empty(),
        "nothing is sent"
    );

    // Its first message runs as the original's next one would have.
    let sid = &forked.session_id;
    fake.send(sid, json!({ "message": "And with Postgres?" }))
        .await
        .unwrap();
    let (turn, original) = (fake.turn(sid).await.unwrap(), main_record().options);
    assert_eq!(turn.options.system_prompt, original.system_prompt);
    assert_eq!(turn.options.model, original.model);
    assert_eq!(turn.options.thinking_level, original.thinking_level);
    assert!(turn.parent.is_none());
    assert_eq!(turn.depth, 0, "no level below a parent");
    assert!(load_lock(&fake.deps, sid).await.unwrap().is_none());
    // And may pick another model, which a side chat may not.
    let other = json!({ "message": "again", "model": "claude-opus-5-6", "provider": "anthropic" });
    let other = fake.send(sid, other).await.err();
    assert_ne!(
        other.as_ref().and_then(code).as_deref(),
        Some("side_chat_locked")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fork_ends_with_a_finished_reply() {
    let fake = Fake::with_conversation().await;
    let at = |entry: &str| json!({ "session_id": MAIN, "entry_id": entry });
    fake.fork(at("e_a1")).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a1");

    // A turn runs: its question, half its reply, a message sent into it.
    let mut running = main_record();
    running.status = TurnStatus::Running;
    running.turn_id = "t_run".into();
    fake.put_turn(&running).await;
    {
        let mut data = fake.data.lock().unwrap();
        let entries = data.entries.get_mut(MAIN).unwrap();
        for (id, message) in [
            ("e_u3", user("And the jitter?")),
            ("e_t_run_0_assistant", assistant("Let me look.")),
            ("e_u4", user("Shorter, please")),
        ] {
            entries.push(json!({ "entry_id": id, "message": message }));
        }
    }
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a2");
    let half = fake.fork(at("e_t_run_0_assistant")).await.unwrap_err();
    assert_eq!(code(&half).as_deref(), Some("still_answering"));
    for message in ["e_u2", "e_u4"] {
        let message = fake.fork(at(message)).await.unwrap_err();
        assert_eq!(code(&message).as_deref(), Some("cannot_fork"));
    }

    // The turn was stopped after a call: what the call answered comes along.
    running.status = TurnStatus::Cancelled;
    fake.put_turn(&running).await;
    {
        let mut data = fake.data.lock().unwrap();
        let entries = data.entries.get_mut(MAIN).unwrap();
        entries.pop();
        let result = json!({ "role": "function_result" });
        entries.push(json!({ "entry_id": "e_t_run_call_1", "message": result }));
        entries.push(json!({ "entry_id": "e_u5", "message": user("Never mind") }));
    }
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.cut_at(), "e_t_run_call_1");
}

// Prevents: one question in two chats, and an answer given in the copy that
// goes to the original.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_question_that_waits_stays_in_its_chat() {
    let fake = Fake::with_conversation().await;
    let store = |state: &str| {
        let card = json!({ "session_id": MAIN, "question_id": "q1", "turn_id": "t_ask",
            "questions": [{ "header": "Database", "question": "Which?", "options": [] }],
            "about": {}, "asked_at": 0, "on_expiry": "block", "state": state });
        let key = (crate::ask_store::SCOPE.to_string(), format!("{MAIN}/q1"));
        fake.data.lock().unwrap().state.insert(key, card);
    };
    {
        let mut data = fake.data.lock().unwrap();
        let entries = data.entries.get_mut(MAIN).unwrap();
        entries.push(json!({ "entry_id": "e_u3", "message": user("Plan it") }));
        let ask = assistant("Which database?");
        entries.push(json!({ "entry_id": "e_t_ask_0_assistant", "message": ask }));
        let shown = json!({ "role": "function_result" });
        entries.push(json!({ "entry_id": "e_t_ask_call_1", "message": shown }));
        entries.push(json!({ "entry_id": "e_u4", "message": user("First the tests") }));
        entries.push(json!({ "entry_id": "e_a4", "message": assistant("Done.") }));
    }
    let main = json!({ "session_id": MAIN });
    for state in ["open", "expired", "answering"] {
        store(state);
        // Also when the chat went on since: the card would come along.
        fake.fork(main.clone()).await.unwrap();
        assert_eq!(fake.cut_at(), "e_a2", "{state}");
        for entry in ["e_t_ask_0_assistant", "e_a4"] {
            let after = json!({ "session_id": MAIN, "entry_id": entry });
            let after = fake.fork(after).await.unwrap_err();
            assert_eq!(code(&after).as_deref(), Some("question_waits"));
        }
    }
    // However much was said since: the card is several pages up.
    {
        let mut data = fake.data.lock().unwrap();
        let entries = data.entries.get_mut(MAIN).unwrap();
        for n in 0..120 {
            entries.push(json!({ "entry_id": format!("e_b{n}"), "message": assistant("More.") }));
        }
    }
    fake.fork(main.clone()).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a2");
    // A card of a turn that isn't in the chat any more holds nothing back.
    let gone = |entry: &Value| !entry["entry_id"].as_str().unwrap().starts_with("e_t_ask");
    fake.data
        .lock()
        .unwrap()
        .entries
        .get_mut(MAIN)
        .unwrap()
        .retain(gone);
    fake.fork(main.clone()).await.unwrap();
    assert_eq!(fake.cut_at(), "e_b119");
    store("answered");
    let early = json!({ "session_id": MAIN, "entry_id": "e_a4" });
    fake.fork(early).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a4");
}

// Prevents: a copy that ends with the first words of a turn that began and
// ended while the reply was looked for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_that_ran_meanwhile_comes_along_whole() {
    let fake = Fake::with_conversation().await;
    let before = fake.data.lock().unwrap().state.clone();
    let mut ran = main_record();
    ran.turn_id = "t_new".into();
    fake.put_turn(&ran).await;
    {
        let mut data = fake.data.lock().unwrap();
        let after = std::mem::replace(&mut data.state, before);
        let half = json!({ "entry_id": "e_t_new_0_assistant", "message": assistant("Let me") });
        data.entries.get_mut(MAIN).unwrap().push(half);
        data.after_tail = Some(Box::new(move |data| {
            data.state = after;
            let done = json!({ "entry_id": "e_t_new_1_assistant", "message": assistant("Done.") });
            data.entries.get_mut(MAIN).unwrap().push(done);
        }));
    }
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.cut_at(), "e_t_new_1_assistant");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_side_chat_forks_into_an_ordinary_chat() {
    let fake = Fake::with_conversation().await;
    let side = fake.open().await.session_id;
    let forked = fake.fork(json!({ "session_id": side })).await.unwrap();
    let metadata = &forked.meta["metadata"];
    for key in [
        SIDE_CHAT_OF,
        SIDE_CHAT_FROM,
        SIDE_CHAT_LOCK,
        SIDE_CHAT_FORK_POINT,
    ] {
        assert!(metadata.get(key).is_none(), "{key}");
    }
    assert_eq!(forked.meta["forked_from"], json!(side));
}

// Prevents: a chat that does what another conversation may do, with nothing
// left to judge it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_side_chat_that_consults_its_conversation_is_not_forked() {
    let fake = Fake::with_codex(TurnStatus::Completed).await;
    fake.data.lock().unwrap().codex["capabilities"]["side_chats"] = json!(true);
    let side = fake.open().await.session_id;
    let fork = json!({ "session_id": side });
    let error = fake.fork(fork.clone()).await.unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("cannot_fork"));
    // Nor when only its record still says what it is.
    {
        let mut data = fake.data.lock().unwrap();
        let metadata = &mut data.sessions.get_mut(&side).unwrap()["metadata"];
        let mark = metadata.as_object_mut().unwrap();
        mark.remove(consult::SIDE_CHAT_CONSULTS).unwrap();
    }
    let error = fake.fork(fork).await.unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("cannot_fork"));
    assert!(fake.calls_to("session::fork").is_empty());
    // Its conversation can be.
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
}

// Prevents: a copy that is there before its words are, so that what is typed
// into it meanwhile and the words replace each other.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_copy_is_created_with_its_words() {
    let fake = Fake::with_conversation().await;
    let request = json!({ "session_id": MAIN, "draft": "With Postgres" });
    let forked = fake.fork(request).await.unwrap();
    assert_eq!(forked.meta["draft"], "With Postgres");
    fake.fork(json!({ "session_id": MAIN, "draft": " " }))
        .await
        .unwrap();
    let drafts: Vec<Value> = fake
        .calls_to("session::fork")
        .iter()
        .map(|call| call["draft"].clone())
        .collect();
    assert_eq!(drafts, [json!("With Postgres"), Value::Null]);
    assert!(fake.calls_to("session::set-draft").is_empty());
}

// Prevents: a copy without the words that were meant for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_store_that_takes_no_words_makes_no_copy_with_them() {
    let fake = Fake::with_conversation().await;
    fake.data.lock().unwrap().old_store = true;
    let request = json!({ "session_id": MAIN, "draft": "With Postgres" });
    let error = fake.fork(request).await.unwrap_err();
    assert_eq!(error.rejected_code().as_deref(), Some("cannot_fork"));
    assert_eq!(fake.sessions(), 1, "the copy is gone again");
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.sessions(), 2);
}

// Prevents: a message sent into the copy before it is ready, whose turn the
// copied one would replace.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_into_the_copy_waits_until_it_is_ready() {
    let fake = Fake::with_conversation().await;
    let sending = fake.deps.locks.guard("s_fork1").await;
    let fork = fake.fork(json!({ "session_id": MAIN }));
    tokio::pin!(fork);
    let early = tokio::time::timeout(std::time::Duration::from_millis(300), &mut fork).await;
    assert!(early.is_err(), "it went on beside a send");
    drop(sending);
    assert_eq!(fork.await.unwrap().session_id, "s_fork1");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_click_twice_makes_one_fork() {
    let fake = Fake::with_conversation().await;
    let click = json!({ "session_id": MAIN, "idempotency_key": "click-1" });
    let (one, two) = tokio::join!(fake.fork(click.clone()), fake.fork(click.clone()));
    let (one, two) = (one.unwrap(), two.unwrap());
    assert_eq!(one.session_id, two.session_id);
    assert_eq!(one.meta, two.meta);
    assert_eq!(fake.sessions(), 2);
    // A fork deleted since is made again, and another click makes another.
    fake.data.lock().unwrap().sessions.remove(&one.session_id);
    let again = fake.fork(click).await.unwrap();
    assert_ne!(again.session_id, one.session_id);
    let other = json!({ "session_id": MAIN, "idempotency_key": "click-2" });
    assert_ne!(fake.fork(other).await.unwrap().session_id, again.session_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_that_can_not_go_on_in_a_copy_is_refused_in_words() {
    let fake = Fake::with_conversation().await;
    let main = json!({ "session_id": MAIN });
    for key in ["read_only", DECISION_KEY] {
        fake.set_metadata(key, json!(true));
        let error = fake.fork(main.clone()).await.unwrap_err();
        assert_eq!(code(&error).as_deref(), Some("cannot_fork"), "{key}");
        fake.set_metadata(key, Value::Null);
        let mut data = fake.data.lock().unwrap();
        let metadata = &mut data.sessions.get_mut(MAIN).unwrap()["metadata"];
        metadata.as_object_mut().unwrap().remove(key);
    }
    let gone = fake.fork(json!({ "session_id": "s_gone" })).await;
    assert_eq!(code(&gone.unwrap_err()).as_deref(), Some("not_found"));
    let entry = json!({ "session_id": MAIN, "entry_id": "e_gone" });
    let entry = fake.fork(entry).await.unwrap_err();
    assert_eq!(code(&entry).as_deref(), Some("not_found"));

    fake.data
        .lock()
        .unwrap()
        .entries
        .get_mut(MAIN)
        .unwrap()
        .truncate(1);
    let empty = fake.fork(main).await.unwrap_err();
    assert_eq!(code(&empty).as_deref(), Some("nothing_to_fork"));
    assert_eq!(fake.sessions(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fork_in_another_harness_is_made_by_its_worker_or_not_at_all() {
    let main = json!({ "session_id": MAIN });
    let fake = Fake::with_codex(TurnStatus::Completed).await;
    let forked = fake.fork(main.clone()).await.unwrap();
    assert_eq!(
        fake.calls_to("acp-codex::harness::fork"),
        [json!({ "session_id": forked.session_id, "from_session_id": MAIN })]
    );
    assert_eq!(forked.meta["harness"], "acp-codex");
    // The agent may give it a better name, but not where a person named it.
    assert_eq!(forked.meta["metadata"]["title_by"], "client");
    let named = json!({ "session_id": MAIN, "title": "With Postgres" });
    let named = fake.fork(named).await.unwrap().meta;
    assert_eq!(named["title"], "With Postgres");
    assert!(named["metadata"].get("title_by").is_none());

    fake.data.lock().unwrap().codex_fork = json!({ "status": "unknown" });
    let error = fake.fork(main.clone()).await.unwrap_err();
    assert!(error.to_string().contains("Codex could not copy the chat"));
    assert_eq!(fake.sessions(), 3, "no half a fork stays");

    let fake = Fake::with_codex(TurnStatus::Completed).await;
    fake.data.lock().unwrap().codex["capabilities"]["fork"] = json!(false);
    let error = fake.fork(main).await.unwrap_err();
    assert_eq!(code(&error).as_deref(), Some("unsupported_by_harness"));
    let wire: Value = serde_json::from_str(&error.to_string()).unwrap();
    assert_eq!(
        wire["message"],
        "Codex can't go on from an earlier message, so its chats can't be forked yet."
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fork_leaves_out_what_another_harness_is_writing() {
    let fake = Fake::with_codex(TurnStatus::Running).await;
    let half = json!({ "session_id": MAIN, "entry_id": "e_t_codex_0" });
    let half = fake.fork(half).await.unwrap_err();
    assert_eq!(code(&half).as_deref(), Some("still_answering"));
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a1");
}

// A worker that names its entries otherwise says on them whose they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_being_written_is_known_by_its_origin_too() {
    let fake = Fake::with_codex(TurnStatus::Running).await;
    {
        let mut data = fake.data.lock().unwrap();
        let half = &mut data.entries.get_mut(MAIN).unwrap()[4];
        half["entry_id"] = json!("cc_1");
        half["origin"] = json!({ "turn_id": "t_codex" });
    }
    fake.fork(json!({ "session_id": MAIN })).await.unwrap();
    assert_eq!(fake.cut_at(), "e_a1");
}
