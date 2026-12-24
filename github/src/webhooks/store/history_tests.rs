//! How long the events of a watch are kept.
use super::persistence_tests::{prune_at, watch};
use super::*;
use crate::webhooks::normalize::make_event;
use crate::webhooks::notifications::StoredEvent;
use crate::webhooks::types::*;

#[test]
fn news_nobody_was_told_outlives_the_history_but_not_its_watch() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("store.sqlite3")).unwrap();
    let now = chrono::Utc::now();
    let long_ago = (now - chrono::Duration::days(8)).timestamp_millis();
    let left = || -> Vec<String> {
        let history = store.read().unwrap().event_history;
        let left = history.keys().filter(|id| !id.starts_with("check:"));
        left.cloned().collect()
    };
    store
        .change(|d| {
            // It has ended, and keeps a comment for whoever comes back.
            let mut w = watch("away");
            w.held = vec!["held".into()];
            let kind = "issue_comment:created";
            let event = make_event(&w, Category::Comments, kind, "7", 0, false);
            d.watches.insert("away".into(), w);
            let mut waiting = event.clone();
            waiting.event_id = "waiting".into();
            waiting.watch_id = "another".into();
            let target = Subscriber {
                id: "sub".into(),
                topic: Default::default(),
                filter: EventFilter::default(),
            };
            d.jobs.insert(
                "notify".into(),
                Job::Notify {
                    event: Box::new(waiting),
                    target: Box::new(target),
                },
            );
            let mut store = |id: String, created_at: i64| {
                let mut event = Box::new(event.clone());
                event.event_id.clone_from(&id);
                d.event_history
                    .insert(id, StoredEvent { event, created_at });
            };
            for id in ["held", "waiting", "told"] {
                store(id.into(), long_ago);
            }
            for n in 0..=sql::HISTORY_LIMIT {
                store(format!("check:{n:05}"), now.timestamp_millis());
            }
            Ok(())
        })
        .unwrap();
    prune_at(&store, now.timestamp());
    assert_eq!(left(), ["held", "waiting"]);
    let kept = store.read().unwrap().event_history.len();
    assert_eq!(kept, sql::HISTORY_LIMIT + 2, "nothing else is kept longer");
    // The watch goes after a week, and what it held with the next round.
    for _ in 0..2 {
        prune_at(&store, now.timestamp() + sql::RETENTION_SECONDS + 120);
    }
    assert!(!store.read().unwrap().watches.contains_key("away"));
    assert_eq!(left(), ["waiting"]);
}
