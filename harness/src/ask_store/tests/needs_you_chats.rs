mod changes;
mod leaving;

use super::*;
use crate::accounts_facade::conversations::{self, Kind, Turn};
use crate::needs_you::{self as index, approvals};
use crate::needs_you_chats::chats;
use crate::types::turn::TurnStatus;

async fn read(deps: &Deps, request: Value) -> Value {
    let req = serde_json::from_value(request).unwrap();
    json!(chats(deps, req).await.unwrap())
}

fn root(db: &Arc<Mutex<Store>>) {
    db.lock().unwrap().sessions.insert(
        "s".into(),
        json!({"session_id":"s", "title":"Build", "metadata":{"project_id":"prj_1"}}),
    );
}

#[tokio::test]
async fn reservation_rollback_and_duplicate_answer_across_clients() {
    let (deps, db, server) = fixture().await;
    root(&db);
    deps.events.emit_ready().await;
    let req = json!({"kinds":["question"]});
    accept(&deps, "s", "t", "q", &request(json!({})))
        .await
        .unwrap();
    let first = read(&deps, req.clone()).await;
    assert_eq!(first["leaving"], json!([]));
    assert_eq!(first["total"], 1);
    let before = get(&deps, "s", "q").await.unwrap();
    let mut phone = response("s", "q");
    phone.by.channel = Channel::Notification;
    let reserved = reserve(&before, phone.clone()).unwrap();
    assert!(cas(&deps, Some(&before), &reserved).await.unwrap());
    index::note_ask(&deps, "s", "q").await;
    assert_eq!(needs_you(&deps).len(), 1);
    let gone = read(&deps, req.clone()).await;
    assert_eq!(gone["leaving"], json!([leaving::key(&needs_you(&deps)[0])]));
    assert_eq!(gone["total"], 0);
    assert!(gone["revision"].as_u64() > first["revision"].as_u64());
    assert!(
        eventually(|| db.lock().unwrap().chat_events.last()
            == Some(&json!({"epoch":gone["epoch"], "revision":gone["revision"]})))
        .await
    );

    assert!(cas(&deps, Some(&reserved), &before).await.unwrap());
    index::note_ask(&deps, "s", "q").await;
    let back = read(&deps, req.clone()).await;
    assert_eq!(back["leaving"], json!([]));
    assert_eq!(back["items"], first["items"]);
    assert!(back["revision"].as_u64() > gone["revision"].as_u64());
    answer(&deps, phone).await.unwrap();
    let closed = read(&deps, req.clone()).await;
    assert_eq!(closed["leaving"], json!([]));
    assert_eq!(closed["total"], 0);
    assert!(answer(&deps, response("s", "q")).await.is_err());
    assert_eq!(read(&deps, req).await, closed);
    server.abort();
}

#[tokio::test]
async fn boot_rebuilds_many_cards_without_per_card_events() {
    let (deps, db, server) = fixture().await;
    root(&db);
    for q in ["first", "second", "third"] {
        accept(&deps, "s", "t", q, &request(json!({})))
            .await
            .unwrap();
    }
    let req = json!({"kinds":["question"]});
    let before = read(&deps, req.clone()).await;
    let deps = Deps {
        needs_you: index::NeedsYou::default(),
        ..deps
    };
    assert_eq!(index::rebuild_asks_at_boot(&deps).await.unwrap(), 3);
    deps.events.emit_ready().await;
    let after = read(&deps, req).await;
    assert_eq!(after["items"], before["items"]);
    assert_eq!(after["unknown"], json!([]));
    assert_eq!(after["revision"], 0);
    assert!(db.lock().unwrap().chat_events.is_empty());
    server.abort();
}

#[tokio::test]
async fn private_form_words_stay_out_of_the_chat_view_even_after_rebuild() {
    let (deps, db, server) = fixture().await;
    root(&db);
    let card = serde_json::from_value(json!({"form": {
        "v":1, "form_id":"q", "state":"waiting", "title":"marker title",
        "name":"marker name", "for":"marker reader", "fields":[{"label":"marker label"}]
    }}))
    .unwrap();
    let ask = request(json!({
        "about":{"class":"security","why":"marker reason"},
        "questions":[{"header":"Private","question":"marker fallback","options":[]}]
    }));
    accept_card(
        &deps,
        "s",
        "t",
        "q",
        &ask,
        &card,
        Some(crate::private_form::DELIVER_TO.into()),
    )
    .await
    .unwrap();
    let original = needs_you(&deps).remove(0);
    assert_eq!(original.kind, index::ItemKind::Form);
    assert_eq!(original.summary, "marker title");
    let req = json!({"kinds":["question"]});
    let response = read(&deps, req.clone()).await;
    let row = &response["items"][0];
    assert_eq!(row["card_kind"], "form");
    assert_eq!(row["question"], "Private form");
    assert_eq!(row["at"], json!({"question_id":"q"}));
    assert!(row.get("why").is_none());
    assert!(!response.to_string().contains("marker"));
    let deps = Deps {
        needs_you: index::NeedsYou::default(),
        ..deps
    };
    index::rebuild_asks(&deps).await.unwrap();
    assert_eq!(read(&deps, req).await["items"], response["items"]);
    server.abort();
}

#[tokio::test]
async fn failed_relay_remains_only_in_the_original_index() {
    let (deps, db, server) = fixture().await;
    root(&db);
    db.lock().unwrap().relay_on_answer = Some(json!({"state":"failed", "at_ms":10}));
    answered_worker_card(&deps, &db, "q").await;
    assert_eq!(needs_you(&deps)[0].kind, index::ItemKind::RelayFailed);
    assert_eq!(read(&deps, json!({"kinds":["question"]})).await["total"], 0);
    server.abort();
}

#[tokio::test]
async fn gate_and_session_outages_are_scoped_to_requested_kinds() {
    let (deps, db, server) = fixture().await;
    root(&db);
    db.lock().unwrap().pending = json!({"pending":[{"session_id":"s","function_call_id":"c",
        "pending_at":3, "function_id":"unsafe", "ordinary":true, "session_title":"unsafe"}]});
    approvals::reconcile(&deps).await;
    let req = json!({"kinds":["approval"]});
    let answer = read(&deps, req.clone()).await;
    let row = &answer["items"][0];
    assert_eq!(row["kind"], "approval");
    assert_eq!(row["at"], json!({"function_call_id":"c"}));
    assert_eq!(row["label"], "Approval requested");
    assert!(!answer.to_string().contains("unsafe"));
    assert!(row.get("quick").is_none());
    assert_eq!(answer["unknown"], json!([]));
    db.lock().unwrap().pending = Value::Null;
    approvals::reconcile(&deps).await;
    assert_eq!(
        read(&deps, req.clone()).await["unknown"],
        json!(["approval"])
    );
    db.lock().unwrap().pending = json!("absent");
    approvals::reconcile(&deps).await;
    assert!(needs_you(&deps).is_empty());
    assert_eq!(read(&deps, req).await["unknown"], json!(["approval"]));
    db.lock().unwrap().fail_session_list = true;
    let failed = read(&deps, json!({"kinds":["question","finished_chat"]})).await;
    assert_eq!(failed["unknown"], json!(["question", "finished_chat"]));
    assert_eq!(failed["total"], 0);
    server.abort();
}

#[tokio::test]
async fn concurrent_readers_share_one_binding_list_and_one_call_per_page() {
    let (deps, db, server) = fixture().await;
    let now = AgentMessage::now_ms();
    let mut records = Vec::new();
    for i in 0..2_000 {
        let mut record = crate::types::turn::tests::record();
        record.session_id = format!("chat_{i}");
        record.status = TurnStatus::Completed;
        record.updated_at = now;
        records.push(record);
    }
    conversations::all(&deps.iii, Kind::Iii, records.iter().map(Turn::from));
    conversations::all(&deps.iii, Kind::Foreign, std::iter::empty());
    for n in [200_usize, 501, 2_000] {
        {
            let mut db = db.lock().unwrap();
            for r in &records[..n] {
                db.sessions.insert(
                    r.session_id.clone(),
                    json!({
                        "session_id":r.session_id, "status":"done", "updated_at":now
                    }),
                );
            }
            db.calls.clear();
        }
        let (reply, limited) = tokio::join!(
            read(&deps, json!({"kinds":["finished_chat"]})),
            read(&deps, json!({"kinds":["finished_chat"], "limit":1})),
        );
        assert_eq!(limited["items"].as_array().unwrap().len(), 1);
        assert_eq!(limited["total"], n);
        assert_eq!(reply["total"], n);
        assert_eq!(reply["unknown"], json!([]));
        let mut expected = vec!["session::list"; n.div_ceil(500)];
        expected.push("harness::state::list");
        assert_eq!(db.lock().unwrap().calls, expected);
    }
    server.abort();
}

#[tokio::test]
async fn latest_turn_wins_across_harnesses_even_when_it_stops() {
    use crate::functions::ext_turn::ExtTurnRecord;

    let (deps, db, server) = fixture().await;
    let now = AgentMessage::now_ms();
    let mut first = crate::types::turn::tests::record();
    first.session_id = "switch".into();
    first.status = TurnStatus::Completed;
    first.updated_at = now; // A tie must follow the current harness.
    let mut latest: ExtTurnRecord = serde_json::from_value(json!({
        "session_id":"switch", "turn_id":"new", "status":"completed",
        "started_at":now - 50, "ended_at":now, "harness":"other",
        "namespace":"other", "name":"Other", "worker":"other"
    }))
    .unwrap();
    db.lock().unwrap().sessions.insert(
        "switch".into(),
        json!({"session_id":"switch", "status":"done", "title":"Renamed"}),
    );
    conversations::all(&deps.iii, Kind::Iii, std::iter::once(Turn::from(&first)));
    conversations::all(
        &deps.iii,
        Kind::Foreign,
        std::iter::once(Turn::from(&latest)),
    );
    let req = json!({"kinds":["finished_chat","failed_chat"]});
    let found = read(&deps, req.clone()).await;
    assert_eq!(found["total"], 1);
    assert_eq!(found["items"][0]["id"], "ny_t_6_switch.new");
    assert_eq!(found["items"][0]["title"], "Renamed");
    assert_eq!(found["items"][0]["since_ms"], now);
    assert_eq!(found["items"][0]["at"], json!({}));
    latest.status = TurnStatus::Cancelled;
    conversations::note(&deps.iii, &latest);
    assert_eq!(read(&deps, req).await["total"], 0);
    server.abort();
}

#[tokio::test]
async fn expiry_hides_the_default_during_a_failed_delivery_only_in_chats() {
    let (deps, db, server) = fixture().await;
    root(&db);
    deps.events.emit_ready().await;
    let ask = request(json!({
        "expires_in_min":1, "about":{"class":"routine"}, "on_expiry":{"answer":"Isolate"}
    }));
    accept(&deps, "s", "t", "q", &ask).await.unwrap();
    deps.ask_timers.cancel("ask-expiry:s/q");
    let due = get(&deps, "s", "q").await.unwrap().expires_at.unwrap();
    let original = deps.needs_you.list(&Default::default());
    let original_events = db.lock().unwrap().needs_you_events.clone();
    let req = json!({"kinds":["question"]});
    assert_eq!(read(&deps, req.clone()).await["total"], 1);
    db.lock().unwrap().fail_send = true;
    assert!(expire(&deps, "s", "q", due).await.is_err());
    assert_eq!(
        get(&deps, "s", "q").await.unwrap().state,
        AskState::Answering
    );
    let hidden = read(&deps, req).await;
    assert_eq!(
        hidden["leaving"],
        json!([leaving::key(&needs_you(&deps)[0])])
    );
    assert_eq!(hidden["total"], 0);
    assert_eq!(deps.needs_you.list(&Default::default()), original);
    let stored = db.lock().unwrap();
    assert_eq!(stored.needs_you_events, original_events);
    assert_eq!(
        stored.chat_events.last().unwrap()["revision"],
        hidden["revision"]
    );
    server.abort();
}

#[tokio::test]
async fn bad_rows_make_only_their_sources_unknown() {
    let (deps, db, server) = fixture().await;
    root(&db);
    {
        let mut data = db.lock().unwrap();
        data.rows.insert("s/bad".into(), json!({"state":"bad"}));
        data.bindings.push(json!({"owner":123}));
        data.pending = json!({"pending":[]});
    }
    index::rebuild_asks(&deps).await.unwrap();
    approvals::reconcile(&deps).await;
    conversations::all(&deps.iii, Kind::Iii, std::iter::empty());
    conversations::all(&deps.iii, Kind::Foreign, std::iter::empty());
    assert_eq!(
        read(&deps, json!({})).await["unknown"],
        json!(["question", "failed_chat", "finished_chat", "failed_run"])
    );
    server.abort();
}

#[tokio::test]
async fn a_hostile_title_stays_in_the_title_field() {
    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Logs {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (deps, db, server) = fixture().await;
    let title = "<script>hostile-title</script>";
    root(&db);
    db.lock().unwrap().sessions.get_mut("s").unwrap()["title"] = json!(title);
    let logs = Logs::default();
    let sink = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || sink.clone())
        .finish();
    let _capture = tracing::subscriber::set_default(subscriber);
    deps.events.emit_ready().await;
    approvals::on_event(
        &deps,
        approvals::CREATED_FN,
        &json!({"session_id":"s","function_call_id":"c","pending_at":1}),
    )
    .await;
    let reply = read(&deps, json!({"kinds":["approval"]})).await;
    let row = &reply["items"][0];
    assert_eq!(row["title"], title);
    assert_eq!(row["project_id"], "prj_1");
    assert_eq!(row["label"], "Approval requested");
    assert!(eventually(|| !db.lock().unwrap().chat_events.is_empty()).await);
    for event in &db.lock().unwrap().chat_events {
        assert_eq!(event.as_object().unwrap().len(), 2);
        assert!(!event.to_string().contains("hostile-title"));
    }
    assert!(!String::from_utf8_lossy(&logs.0.lock().unwrap()).contains("hostile-title"));
    server.abort();
}
