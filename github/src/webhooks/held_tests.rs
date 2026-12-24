//! What happens while nobody observes a watch is told once when somebody does.
use super::notifications::{CompactEvent, NotificationPolicy};
use super::*;

fn observe(s: &Service, observer: &str) {
    let filter = EventFilter {
        watch_id: Some("w1".into()),
        ..Default::default()
    };
    let id = observer.to_owned();
    s.store()
        .unwrap()
        .change(|d| {
            d.subscribers.insert(
                id.clone(),
                Subscriber {
                    id,
                    topic: Default::default(),
                    filter,
                },
            );
            Ok(())
        })
        .unwrap();
}
/// A comment as the webhook path stores it.
fn comment(s: &Service, id: u64, policy: &NotificationPolicy) {
    s.store()
        .unwrap()
        .change(|d| {
            let w = &d.watches["w1"];
            let entity = id.to_string();
            let kind = "issue_comment:created";
            let mut event = normalize::make_event(w, Category::Comments, kind, &entity, 0, false);
            event.detail.actor = Some("reviewer".into());
            event.detail.body = Some(format!("comment {id}"));
            normalize::persist_event_with_policy(d, event, &entity, policy);
            Ok(())
        })
        .unwrap();
}
/// Delivers every digest whatever its quiet time, and says what was in each.
async fn deliver(s: &Service) -> Vec<Vec<String>> {
    let store = s.store().unwrap();
    store
        .change(|d| {
            for job in d.jobs.values_mut() {
                if let Job::ReviewNotify { due_at, .. } = job {
                    *due_at = 0;
                }
            }
            Ok(())
        })
        .unwrap();
    let before = s.bus.as_ref().unwrap().calls().len();
    let ids: Vec<String> = store.read().unwrap().jobs.keys().cloned().collect();
    for id in ids {
        s.process(&id).await.unwrap();
    }
    let calls = s.bus.as_ref().unwrap().calls().split_off(before);
    let told = calls.into_iter().filter(|c| c.function == ON_EVENT_FN);
    told.map(|c| {
        let digest: CompactEvent = serde_json::from_value(c.payload).unwrap();
        let bodies = digest.items.into_iter();
        bodies.map(|i| i.detail.unwrap().body.unwrap()).collect()
    })
    .collect()
}
async fn watched(dir: &Path) -> (Service, NotificationPolicy) {
    let mut s = tests::service(dir).await;
    s.bus = Some(lifecycle_tests::MockBus::agreeing());
    // Without `ignore_self`, which would ask GitHub who is signed in.
    let policy = NotificationPolicy {
        ignore_self: false,
        ..NotificationPolicy::actionable()
    };
    let mut cfg = (**s.cell.read().await).clone();
    cfg.webhooks.notifications = policy.clone();
    *s.cell.write().await = Arc::new(cfg);
    tests::seed(&s);
    observe(&s, "first");
    (s, policy)
}

#[tokio::test]
async fn news_between_two_observers_is_told_once() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    comment(&s, 1, &policy);
    assert_eq!(deliver(&s).await, [["comment 1"]]);
    // It delivered once and is gone until the end of the turn.
    s.drop_subscribers(&["first".into()]).await.unwrap();
    comment(&s, 2, &policy);
    comment(&s, 3, &policy);
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [[""; 0]; 0]);
    let health = s.status("w1").unwrap().health;
    assert_eq!((health.observed, health.held_events), (false, 2));
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["comment 2", "comment 3"]]);
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [[""; 0]; 0]);
    assert_eq!(s.status("w1").unwrap().health.held_events, 0);
    s.iii.shutdown_async().await;
}

#[tokio::test]
async fn what_an_observer_was_not_told_yet_does_not_leave_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    comment(&s, 1, &policy);
    assert_eq!(deliver(&s).await, [["comment 1"]]);
    // It waits for the rest of the burst when the observer leaves.
    comment(&s, 2, &policy);
    s.drop_subscribers(&["first".into()]).await.unwrap();
    assert!(s.store().unwrap().read().unwrap().jobs.is_empty());
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["comment 2"]]);
    // The next one is there before the last one has left.
    comment(&s, 3, &policy);
    observe(&s, "third");
    s.drop_subscribers(&["second".into()]).await.unwrap();
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["comment 3"]]);
    s.iii.shutdown_async().await;
}
