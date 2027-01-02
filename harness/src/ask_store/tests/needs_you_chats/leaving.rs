use super::*;

pub(super) fn key(item: &index::Item) -> String {
    format!("{}.{}", item.id, item.since_ms)
}

async fn reserve_question(deps: &Deps, id: &str, worker: Option<String>) {
    accept_with(deps, "s", "t", id, &request(json!({})), worker)
        .await
        .unwrap();
    let before = get(deps, "s", id).await.unwrap();
    let reserved = reserve(&before, response("s", id)).unwrap();
    assert!(cas(deps, Some(&before), &reserved).await.unwrap());
    index::note_ask(deps, "s", id).await;
}

#[tokio::test]
async fn a_failed_relay_stops_leaving_before_delivery_closes() {
    let (deps, db, server) = fixture().await;
    root(&db);
    db.lock()
        .unwrap()
        .registrants
        .insert("acp-fake::harness::answer".into(), "acp-worker".into());
    reserve_question(&deps, "q", Some("acp-fake".into())).await;
    let req = json!({"kinds":["question"]});
    assert_eq!(
        read(&deps, req.clone()).await["leaving"],
        json!([key(&needs_you(&deps)[0])])
    );

    let failed = relay(&deps, relay_req("q", RelayState::Failed), owner())
        .await
        .unwrap();
    assert_eq!(failed.state, AskState::Answering);
    assert_eq!(failed.outcome, Some(Outcome::Answered));
    assert_eq!(needs_you(&deps)[0].kind, index::ItemKind::RelayFailed);
    let now = read(&deps, req).await;
    assert_eq!(now["leaving"], json!([]));
    assert_eq!(now["items"], json!([]));
    server.abort();
}

#[tokio::test]
async fn an_unreadable_reservation_returns_on_recovery_and_clears_on_session_deletion() {
    let (deps, db, server) = fixture().await;
    root(&db);
    index::rebuild_asks_at_boot(&deps).await.unwrap();
    reserve_question(&deps, "q", None).await;
    let req = json!({"kinds":["question"]});
    let expected = json!([key(&needs_you(&deps)[0])]);
    let initial = read(&deps, req.clone()).await;
    assert_eq!(initial["unknown"], json!([]));
    assert_eq!(initial["leaving"], expected);

    // Keep retries from succeeding until the partial view has been read.
    db.lock().unwrap().fail_entry_reads = usize::MAX;
    index::note_ask(&deps, "s", "q").await;
    let partial = read(&deps, req.clone()).await;
    assert_eq!(partial["unknown"], json!(["question"]));
    assert_eq!(partial["leaving"], json!([]));
    assert_eq!(needs_you(&deps).len(), 1);
    db.lock().unwrap().fail_entry_reads = 0;
    index::note_ask(&deps, "s", "q").await;
    let recovered = read(&deps, req.clone()).await;
    assert_eq!(recovered["unknown"], json!([]));
    assert_eq!(recovered["leaving"], expected);

    {
        let mut store = db.lock().unwrap();
        store.sessions.remove("s");
        store.gone = true;
    }
    purge(&deps, "s").await.unwrap();
    assert!(needs_you(&deps).is_empty());
    assert_eq!(read(&deps, req).await["leaving"], json!([]));
    server.abort();
}

#[tokio::test]
async fn reservations_are_global_sorted_and_rebuilt_even_when_sessions_are_unavailable() {
    let (deps, db, server) = fixture().await;
    root(&db);
    let questions = ["z", "c", "a", "b", "a-1", "n", "e", "k"];
    for id in questions {
        reserve_question(&deps, id, None).await;
    }
    let mut expected: Vec<_> = needs_you(&deps).iter().map(key).collect();
    assert_eq!(expected.len(), questions.len());
    expected.sort_unstable();
    let ids = json!(expected);
    assert_eq!(read(&deps, json!({})).await["leaving"], ids);
    let req = json!({"kinds":["question"], "root_session_id":"other", "limit":0});
    let filtered = read(&deps, req.clone()).await;
    assert_eq!(filtered["leaving"], ids);
    assert_eq!(filtered["total"], 0);
    for kinds in [json!([]), json!(["approval"])] {
        assert_eq!(
            read(&deps, json!({"kinds":kinds})).await["leaving"],
            json!([])
        );
    }

    let deps = Deps {
        needs_you: index::NeedsYou::default(),
        ..deps
    };
    assert_eq!(
        index::rebuild_asks_at_boot(&deps).await.unwrap(),
        questions.len()
    );
    db.lock().unwrap().fail_session_list = true;
    let rebuilt = read(&deps, req).await;
    assert_eq!(rebuilt["unknown"], json!(["question"]));
    assert_eq!(rebuilt["leaving"], ids);
    server.abort();
}

#[tokio::test]
async fn a_blocking_expiry_notice_keeps_the_question_waiting() {
    let (deps, db, server) = fixture().await;
    root(&db);
    accept(&deps, "s", "t", "q", &request(json!({"expires_in_min":1})))
        .await
        .unwrap();
    deps.ask_timers.cancel("ask-expiry:s/q");
    let before = get(&deps, "s", "q").await.unwrap();
    let notice = expiry_reservation(&before).unwrap();
    assert_eq!(notice.state, AskState::Answering);
    assert!(notice.outcome.is_none());
    assert!(cas(&deps, Some(&before), &notice).await.unwrap());
    index::note_ask(&deps, "s", "q").await;
    let waiting = read(&deps, json!({"kinds":["question"]})).await;
    assert_eq!(waiting["leaving"], json!([]));
    assert_eq!(waiting["items"][0]["id"], needs_you(&deps)[0].id);
    server.abort();
}

#[tokio::test]
async fn reservation_rollback_and_delivery_each_signal_once_immediately() {
    let (deps, db, server) = fixture().await;
    root(&db);
    accept(&deps, "s", "t", "q", &request(json!({})))
        .await
        .unwrap();
    deps.events.emit_ready().await;
    assert!(eventually(|| deps.events.observed(crate::needs_you_chats::CHANGED)).await);
    let req = json!({"kinds":["question"]});
    let original = deps.needs_you.list(&Default::default());
    let before = get(&deps, "s", "q").await.unwrap();
    let reserved = reserve(&before, response("s", "q")).unwrap();
    let pending = json!([key(&original.items[0])]);
    let empty = json!([]);
    // Each read goes through the same connection after the immediate event.
    let check_event = |now: &Value, count: usize| {
        let store = db.lock().unwrap();
        assert_eq!(store.chat_events.len(), count);
        assert_eq!(now["revision"], count);
        assert_eq!(
            store.chat_events[count - 1],
            json!({"epoch":now["epoch"], "revision":now["revision"]})
        );
    };
    for (from, to, leaving, count) in [
        (&before, &reserved, &pending, 1),
        (&reserved, &before, &empty, 2),
        (&before, &reserved, &pending, 3),
    ] {
        assert!(cas(&deps, Some(from), to).await.unwrap());
        index::note_ask(&deps, "s", "q").await;
        let now = read(&deps, req.clone()).await;
        assert_eq!(deps.needs_you.list(&Default::default()), original);
        assert_eq!(&now["leaving"], leaving);
        check_event(&now, count);
    }
    deliver_once(&deps, reserved).await.unwrap();
    let closed = read(&deps, req).await;
    assert!(needs_you(&deps).is_empty());
    assert_eq!(closed["leaving"], json!([]));
    check_event(&closed, 4);
    server.abort();
}

#[tokio::test]
async fn an_old_reservation_does_not_hide_a_new_question_with_the_same_id() {
    let (deps, db, server) = fixture().await;
    root(&db);
    accept(&deps, "s", "t", "q", &request(json!({})))
        .await
        .unwrap();
    let before = get(&deps, "s", "q").await.unwrap();
    let reserved = reserve(&before, response("s", "q")).unwrap();
    assert!(cas(&deps, Some(&before), &reserved).await.unwrap());
    index::note_ask(&deps, "s", "q").await;
    let req = json!({"kinds":["question"]});
    let pending = read(&deps, req.clone()).await;
    let first = needs_you(&deps).remove(0);
    assert_eq!(pending["leaving"], json!([key(&first)]));

    // A reader can still have the first reply when the index reuses the ID.
    let next = Entry {
        asked_at: before.asked_at + 1,
        turn_id: "next".into(),
        ..before
    };
    assert!(cas(&deps, Some(&reserved), &next).await.unwrap());
    index::note_ask(&deps, "s", "q").await;
    let second = needs_you(&deps).remove(0);
    assert_eq!(first.id, second.id);
    assert_ne!(pending["leaving"][0], key(&second));
    let current = read(&deps, req).await;
    assert_eq!(current["leaving"], json!([]));
    assert_eq!(current["items"][0]["since_ms"], second.since_ms);
    server.abort();
}
