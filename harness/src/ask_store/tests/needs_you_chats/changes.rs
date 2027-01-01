use super::*;
use crate::needs_you_chats::CHANGED;
use std::time::Duration;

#[tokio::test]
async fn one_signal_after_the_last_change_and_an_immediate_clear() {
    let (deps, db, server) = fixture().await;
    deps.events.emit_ready().await;
    assert!(eventually(|| deps.events.observed(CHANGED)).await);
    tokio::time::pause();
    for _ in 0..4 {
        deps.events.chats_changed().await;
        tokio::time::advance(Duration::from_millis(100)).await;
    }
    assert!(db.lock().unwrap().chat_events.is_empty());
    tokio::time::advance(Duration::from_millis(151)).await;
    tokio::time::resume();
    assert!(eventually(|| !db.lock().unwrap().chat_events.is_empty()).await);
    assert_eq!(db.lock().unwrap().chat_events[0]["revision"], 4);

    deps.events.chats_changed().await;
    deps.events.chats_changed_now().await;
    let _ = read(&deps, json!({"kinds":["question"]})).await;
    assert_eq!(db.lock().unwrap().chat_events[1]["revision"], 6);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(db.lock().unwrap().chat_events.len(), 2);
    server.abort();
}

#[tokio::test]
async fn a_late_completion_cannot_restore_a_deleted_chat() {
    let (deps, db, server) = fixture().await;
    root(&db);
    deps.events.emit_ready().await;
    let mut record = crate::types::turn::tests::record();
    record.session_id = "s".into();
    record.status = TurnStatus::Completed;
    record.updated_at = AgentMessage::now_ms();
    db.lock().unwrap().sessions.get_mut("s").unwrap()["status"] = json!("done");
    conversations::note(&deps.iii, &record);
    let req = json!({"kinds":["finished_chat"]});
    assert_eq!(read(&deps, req.clone()).await["total"], 1);
    db.lock().unwrap().sessions.remove("s");
    deps.events.chats_changed_now().await;
    conversations::note(&deps.iii, &record);
    deps.events.chats_changed().await;
    let reply = read(&deps, req).await;
    assert_eq!(reply["total"], 0);
    assert_eq!(db.lock().unwrap().chat_events[0]["revision"], 1);
    server.abort();
}
