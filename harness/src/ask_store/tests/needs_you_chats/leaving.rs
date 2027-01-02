use super::*;

pub(super) fn key(item: &index::Item) -> String {
    format!("{}.{}", item.id, item.since_ms)
}

#[tokio::test]
async fn reservations_are_global_sorted_and_rebuilt_even_when_sessions_are_unavailable() {
    let (deps, db, server) = fixture().await;
    root(&db);
    for id in ["z", "a"] {
        accept(&deps, "s", "t", id, &request(json!({})))
            .await
            .unwrap();
        let before = get(&deps, "s", id).await.unwrap();
        let reserved = reserve(&before, response("s", id)).unwrap();
        assert!(cas(&deps, Some(&before), &reserved).await.unwrap());
        index::note_ask(&deps, "s", id).await;
    }
    let mut items = needs_you(&deps);
    items.sort_by(|a, b| a.id.cmp(&b.id));
    let ids = json!([key(&items[0]), key(&items[1])]);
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
    assert_eq!(index::rebuild_asks_at_boot(&deps).await.unwrap(), 2);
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
async fn a_reservation_and_its_rollback_signal_at_once() {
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
    for (from, to, leaving) in [
        (&before, &reserved, json!([key(&original.items[0])])),
        (&reserved, &before, json!([])),
    ] {
        assert!(cas(&deps, Some(from), to).await.unwrap());
        index::note_ask(&deps, "s", "q").await;
        let now = read(&deps, req.clone()).await;
        // The index itself says nothing of an answer on its way.
        assert_eq!(deps.needs_you.list(&Default::default()), original);
        assert_eq!(now["leaving"], leaving);
        assert_eq!(
            db.lock().unwrap().chat_events.last().unwrap()["revision"],
            now["revision"]
        );
    }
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
