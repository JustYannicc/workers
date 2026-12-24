//! Each way a watch ends, once and with its reason.
use super::ends::StoppedBecause;
use super::notifications::{CompactEvent, NotificationPolicy};
use super::*;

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
    let sub = Subscriber {
        id: "s".into(),
        topic: Default::default(),
        filter: EventFilter {
            watch_id: Some("w1".into()),
            ..Default::default()
        },
    };
    change(&s, |d| {
        d.subscribers.insert("s".into(), sub);
    });
    (s, policy)
}
fn change(s: &Service, f: impl FnOnce(&mut Data)) {
    let change = |d: &mut Data| {
        f(d);
        Ok(())
    };
    s.store().unwrap().change(change).unwrap();
}
fn persist(s: &Service, policy: &NotificationPolicy, category: Category, kind: &str, n: u64) {
    change(s, |d| {
        let entity = n.to_string();
        let w = &d.watches["w1"];
        let mut event = normalize::make_event(w, category, kind, &entity, 0, false);
        event.detail.actor = Some("other[bot]".into());
        event.detail.body = Some(format!("answer {n}"));
        normalize::persist_event_with_policy(d, event, &entity, policy);
    });
}
/// Delivers the one digest that waits.
async fn round(s: &Service) -> CompactEvent {
    change(s, |d| {
        for job in d.jobs.values_mut() {
            if let Job::ReviewNotify { due_at, .. } = job {
                *due_at = 0;
            }
        }
    });
    let jobs = s.store().unwrap().read().unwrap().jobs;
    assert_eq!(jobs.len(), 1);
    s.process(jobs.keys().next().unwrap()).await.unwrap();
    last_round(s)
}
fn last_round(s: &Service) -> CompactEvent {
    let calls = s.bus.as_ref().unwrap().calls();
    let last = calls.into_iter().rfind(|c| c.function == ON_EVENT_FN);
    serde_json::from_value(last.unwrap().payload).unwrap()
}
const COMMENT: (Category, &str) = (Category::Comments, "issue_comment:created");

#[tokio::test]
async fn ten_rounds_of_comments_end_it_with_the_tenth() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    for n in 1..=9 {
        persist(&s, &policy, COMMENT.0, COMMENT.1, n);
        assert!(!round(&s).await.final_event, "{n}");
    }
    // A conflict is something to act on: it starts over.
    persist(&s, &policy, Category::Pr, standing::CONFLICTING, 10);
    round(&s).await;
    for n in 11..=15 {
        persist(&s, &policy, COMMENT.0, COMMENT.1, n);
        assert!(!round(&s).await.final_event, "{n}");
    }
    // So does a push.
    change(&s, |d| {
        d.watches.get_mut("w1").unwrap().snapshot.head_sha = Some("next".into());
    });
    for n in 16..=24 {
        persist(&s, &policy, COMMENT.0, COMMENT.1, n);
        assert!(!round(&s).await.final_event, "{n}");
    }
    // Somebody who asked for every event keeps the watch going.
    let everything = Subscriber {
        id: "all".into(),
        topic: Default::default(),
        filter: EventFilter {
            notifications: Some(NotificationPolicy::default()),
            ..Default::default()
        },
    };
    let d = s.store().unwrap().read().unwrap();
    let digest = last_round(&s);
    let another = CompactEvent {
        event_id: "another".into(),
        ..digest
    };
    assert!(ends::exhausted(&d, "w1", &another, &policy));
    let mut with = d.clone();
    with.subscribers.insert("all".into(), everything);
    assert!(!ends::exhausted(&with, "w1", &another, &policy));
    persist(&s, &policy, COMMENT.0, COMMENT.1, 25);
    let last = round(&s).await;
    let kinds: Vec<_> = last.items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(kinds, [COMMENT.1, "no_progress"]);
    assert!(last.final_event);
    let status = s.status("w1").unwrap();
    assert_eq!(status.status, WatchState::Stopped);
    assert_eq!(status.stopped_because, Some(StoppedBecause::NoProgress));
    assert!(s.store().unwrap().read().unwrap().jobs.is_empty(), "once");
    s.iii.shutdown_async().await;
}

#[tokio::test]
async fn an_expired_watch_says_so_once_and_unwatch_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = watched(dir.path()).await;
    change(&s, |d| {
        d.repos.clear();
        let w = d.watches.get_mut("w1").unwrap();
        w.spec.expires_at = Utc::now() - chrono::Duration::seconds(1);
    });
    s.maintain().await.unwrap();
    let last = round(&s).await;
    assert!(last.final_event);
    assert_eq!(last.items[0].kind, "expired");
    s.maintain().await.unwrap();
    assert!(s.store().unwrap().read().unwrap().jobs.is_empty());
    let because = |id| s.status(id).unwrap().stopped_because;
    assert_eq!(because("w1"), Some(StoppedBecause::Expired));

    let request = serde_json::from_value(json!({ "watch_id": "w2" })).unwrap();
    s.unwatch(request).await.unwrap();
    assert_eq!(because("w2"), Some(StoppedBecause::Unwatched));
    assert!(s.store().unwrap().read().unwrap().jobs.is_empty());
    s.iii.shutdown_async().await;
}
