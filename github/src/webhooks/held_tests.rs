//! What happens while nobody observes a watch is told once when somebody does.
use super::lifecycle_tests::Call;
use super::notifications::NotificationPolicy;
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
/// The comments that a digest, or a full event, tells of.
fn bodies(payload: &Value) -> Vec<String> {
    let body = |of: &Value| of["detail"]["body"].as_str().unwrap().to_owned();
    match payload["items"].as_array() {
        Some(items) => items.iter().map(body).collect(),
        None => vec![body(payload)],
    }
}
/// Delivers every notification whatever its quiet time: the comments of each.
async fn deliver(s: &Service) -> Vec<Vec<String>> {
    let calls = delivered(s).await;
    calls.iter().map(|c| bodies(&c.payload)).collect()
}
async fn delivered(s: &Service) -> Vec<Call> {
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
    told.collect()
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
async fn progress_of_checks_does_not_push_a_comment_out() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    s.drop_subscribers(&["first".into()]).await.unwrap();
    comment(&s, 1, &policy);
    let checks = |d: &mut Data| {
        for id in 0..1001 {
            let entity = id.to_string();
            let (w, kind) = (&d.watches["w1"], "check_run:created");
            let event = normalize::make_event(w, Category::Ci, kind, &entity, 1, false);
            normalize::persist_event_with_policy(d, event, &entity, &policy);
        }
        Ok(())
    };
    s.store().unwrap().change(checks).unwrap();
    comment(&s, 2, &policy);
    assert_eq!(s.status("w1").unwrap().health.held_events, 1000);
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["comment 1", "comment 2"]]);
    s.iii.shutdown_async().await;
}

#[tokio::test]
async fn failed_checks_of_an_older_commit_do_not_cost_a_comment() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    s.drop_subscribers(&["first".into()]).await.unwrap();
    // As many as a digest has room for, and then somebody writes.
    let failures = |d: &mut Data| {
        for id in 0..policy.max_items {
            let entity = id.to_string();
            let failed = json!({ "name": entity, "sha": "current", "status": "completed",
                "conclusion": "failure", "attempt": 1, "updated_at": "2026-01-01T00:00:00Z" });
            let failed = serde_json::from_value(failed).unwrap();
            let w = d.watches.get_mut("w1").unwrap();
            w.snapshot.ci.insert(format!("check_run:{entity}"), failed);
            let kind = "check_run:completed";
            let event = normalize::make_event(w, Category::Ci, kind, &entity, 1, false);
            normalize::persist_event_with_policy(d, event, &entity, &policy);
        }
        Ok(())
    };
    s.store().unwrap().change(failures).unwrap();
    comment(&s, 1, &policy);
    // The agent pushes before it observes again.
    let push = |d: &mut Data| {
        let w = d.watches.get_mut("w1").unwrap();
        w.snapshot.head_sha = Some("next".into());
        Ok(())
    };
    s.store().unwrap().change(push).unwrap();
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["comment 1"]]);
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

/// Each delivery: to whom, and the comments in it.
async fn told(s: &Service) -> Vec<(String, Vec<String>)> {
    let to = |c: &Call| {
        let to = &c.metadata.as_ref().unwrap()["subscriber"];
        (to.as_str().unwrap().to_owned(), bodies(&c.payload))
    };
    let mut told: Vec<_> = delivered(s).await.iter().map(to).collect();
    told.sort();
    told
}
fn to(whom: &str, comments: &[u64]) -> (String, Vec<String>) {
    let comments = comments.iter().map(|id| format!("comment {id}"));
    (whom.into(), comments.collect())
}

#[tokio::test]
async fn an_automation_does_not_stand_in_for_the_observer_of_a_chat() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    // It observes every watch for good, and asked for the full stream.
    let audit = Subscriber {
        id: "audit".into(),
        topic: Default::default(),
        filter: EventFilter {
            notifications: Some(NotificationPolicy::default()),
            ..Default::default()
        },
    };
    s.store()
        .unwrap()
        .change(|d| {
            d.subscribers.insert("audit".into(), audit);
            Ok(())
        })
        .unwrap();
    comment(&s, 1, &policy);
    assert_eq!(told(&s).await, [to("audit", &[1]), to("first", &[1])]);
    // One comment waits for its digest when the chat leaves, one comes later.
    comment(&s, 2, &policy);
    s.drop_subscribers(&["first".into()]).await.unwrap();
    comment(&s, 3, &policy);
    s.maintain().await.unwrap();
    assert_eq!(told(&s).await, [to("audit", &[2]), to("audit", &[3])]);
    let health = s.status("w1").unwrap().health;
    assert_eq!((health.observed, health.held_events), (false, 2));
    let marked = || s.store().unwrap().read().unwrap().watches["w1"].orphaned_at;
    assert!(marked().is_some(), "it ends when the chat stays away");
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert!(marked().is_none());
    assert_eq!(told(&s).await, [to("second", &[2, 3])], "and nobody twice");
    s.iii.shutdown_async().await;
}

/// A bot edits its comment, as the webhook path stores it.
fn edit(s: &Service, words: &str, policy: &NotificationPolicy) {
    let edited = |d: &mut Data| {
        let (w, kind) = (&d.watches["w1"], "issue_comment:edited");
        let mut event = normalize::make_event(w, Category::Comments, kind, "7", 0, false);
        event.detail.actor = Some("coverage[bot]".into());
        event.detail.body = Some(words.into());
        normalize::persist_event_with_policy(d, event, words, policy);
        Ok(())
    };
    s.store().unwrap().change(edited).unwrap();
}

// Prevents: with webhooks, where no look follows, a turn for every edit of a bot.
#[tokio::test]
async fn with_webhooks_the_edits_of_a_bot_are_told_once_it_was_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    edit(&s, "10 %", &policy);
    edit(&s, "20 %", &policy);
    s.maintain().await.unwrap();
    let jobs = || s.store().unwrap().read().unwrap().jobs;
    let waiting: Vec<String> = jobs().keys().cloned().collect();
    assert_eq!(waiting.len(), 1);
    assert!(edits::waits(&waiting[0]));
    let quiet = |d: &mut Data| {
        for job in d.jobs.values_mut() {
            if let Job::ReviewNotify { due_at, .. } = job {
                *due_at = 0;
            }
        }
        Ok(())
    };
    s.store().unwrap().change(quiet).unwrap();
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["20 %"]]);
    // While nobody observes each edit is held. The next one hears the last, at
    // once when it is old enough.
    s.drop_subscribers(&["first".into()]).await.unwrap();
    edit(&s, "30 %", &policy);
    edit(&s, "40 %", &policy);
    let later = |d: &mut Data| {
        for stored in d.event_history.values_mut() {
            stored.created_at -= policy.max_wait_ms as i64;
        }
        Ok(())
    };
    s.store().unwrap().change(later).unwrap();
    observe(&s, "second");
    s.maintain().await.unwrap();
    assert_eq!(deliver(&s).await, [["40 %"]]);
    assert!(jobs().is_empty());
    s.iii.shutdown_async().await;
}

// Prevents: with webhooks, a turn about one's own merge, or a comment lost with it.
#[tokio::test]
async fn with_webhooks_too_the_watch_ends_with_the_merge_of_its_owner() {
    let dir = tempfile::tempdir().unwrap();
    let (s, policy) = watched(dir.path()).await;
    comment(&s, 1, &policy);
    // A queue has it, and the watch goes on.
    let queued = s.while_merging("w1", async { Ok(()) }).await.unwrap().1;
    assert!(queued.is_none());
    assert_eq!(s.status("w1").unwrap().status, WatchState::Active);
    let merge = async {
        let pr = json!({ "head": { "sha": "current" }, "state": "closed", "merged": true });
        let github = json!({ "pr": pr }).to_string();
        std::fs::write(dir.path().join("mock.json"), github).unwrap();
        Ok(())
    };
    let ended = s.while_merging("w1", merge).await.unwrap().1.unwrap();
    assert_eq!(ended.stopped_because, Some(ends::StoppedBecause::Done));
    assert_eq!(ended.untold.len(), 1);
    assert_eq!(ended.untold[0].kind, "issue_comment:created");
    s.maintain().await.unwrap();
    assert!(s.store().unwrap().read().unwrap().jobs.is_empty());
    s.iii.shutdown_async().await;
}
