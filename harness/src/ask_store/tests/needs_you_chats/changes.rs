use super::*;
use crate::needs_you_chats::CHANGED;
use std::time::Duration;

#[tokio::test]
async fn steady_changes_signal_within_the_first_window_and_clear_immediately() {
    let (deps, db, server) = fixture().await;
    deps.events.emit_ready().await;
    assert!(eventually(|| deps.events.observed(CHANGED)).await);
    tokio::time::pause();
    for window in 1..=2 {
        for _ in 0..3 {
            deps.events.chats_changed().await;
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        // The clock stands still at 300 ms; the event travels in real time.
        let give_up = std::time::Instant::now() + Duration::from_secs(10);
        while db.lock().unwrap().chat_events.len() < window && std::time::Instant::now() < give_up {
            tokio::task::yield_now().await;
        }
        let db = db.lock().unwrap();
        assert_eq!(db.chat_events.len(), window);
        assert_eq!(db.chat_events[window - 1]["revision"], 3 * window);
    }
    tokio::time::resume();

    deps.events.chats_changed().await;
    deps.events.chats_changed_now().await;
    let _ = read(&deps, json!({"kinds":["question"]})).await;
    assert_eq!(db.lock().unwrap().chat_events[2]["revision"], 8);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(db.lock().unwrap().chat_events.len(), 3);
    server.abort();
}
