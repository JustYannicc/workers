//! Watching an issue, against `tests/fixtures/graph-gh.py`.
use super::tests::{Fake, comment};
use super::*;
use crate::webhooks::ends::StoppedBecause;
use crate::webhooks::issues::{IssueWatchRequest, IssueWatchResponse, ON_ISSUE_EVENT_FN};
use crate::webhooks::notifications::NotificationPolicy;

const URL: &str = "https://github.com/owner/repo/issues/7";

fn issue() -> Value {
    json!({
        "title": "It crashes", "url": URL, "state": "OPEN", "stateReason": null,
        "updatedAt": "2026-01-01T00:00:00Z", "assignees": { "nodes": [] },
        "comments": { "nodes": [] }, "acts": { "nodes": [] }, "closers": { "nodes": [] },
    })
}
fn act(kind: &str, at: &str, actor: &str) -> Value {
    json!({ "__typename": kind, "id": format!("{kind}-{at}"), "createdAt": at,
        "actor": { "__typename": "User", "login": actor }, "assignee": { "login": "me" } })
}
fn set(fake: &Fake, f: impl FnOnce(&mut Value)) {
    fake.edit(|state| f(&mut state["nodes"]["owner/repo#7"]));
}
async fn watch(fake: &Fake, stop_on: &str) -> Result<IssueWatchResponse> {
    let request = json!({ "watch_id": "i1", "issue_url": URL, "stop_on": stop_on,
        "expires_at": Utc::now() + chrono::Duration::days(1) });
    let request: IssueWatchRequest = serde_json::from_value(request).unwrap();
    fake.s.start(request.validate()?).await?;
    fake.s.issue_status("i1")
}
/// An issue that somebody observes and that is watched already.
async fn started(stop_on: &str) -> Fake {
    let fake = Fake::new().await;
    fake.edit(|state| state["nodes"]["owner/repo#7"] = issue());
    let filter = EventFilter {
        watch_id: Some("i1".into()),
        ..Default::default()
    };
    fake.change(|d| {
        let id = "observer-of-i1".to_string();
        let topic = Topic::Issue;
        d.subscribers
            .insert(id.clone(), Subscriber { id, topic, filter });
    });
    watch(&fake, stop_on).await.unwrap();
    assert_eq!(fake.kinds(), ["snapshot"]);
    fake
}
const NONE: [&str; 0] = [];

#[tokio::test]
async fn an_issue_is_watched_until_it_is_closed() {
    let fake = started("closed").await;
    let at = "2026-01-01T01:00:00Z";
    set(&fake, |issue| {
        issue["comments"]["nodes"] = json!([comment(1, at, "me too")]);
        issue["acts"]["nodes"] = json!([act("AssignedEvent", at, "boss")]);
        issue["assignees"]["nodes"] = json!([{ "login": "me" }]);
        issue["closers"]["nodes"] = json!([{ "number": 9, "title": "Fix it", "merged": true,
            "url": "https://github.com/owner/repo/pull/9", "mergedAt": at,
            "mergedBy": { "__typename": "User", "login": "boss" }, "repository": { "nameWithOwner": "owner/repo" } }]);
    });
    fake.s.poll(true).await.unwrap();
    let news = [
        "issue_comment:created",
        "issues:assigned",
        "linked_pull_request:merged",
    ];
    assert_eq!(fake.kinds(), news);
    fake.s.poll(true).await.unwrap();
    assert_eq!(fake.kinds(), NONE, "once");
    let snapshot = fake.s.issue_status("i1").unwrap().snapshot;
    assert_eq!(snapshot.assignees, ["me"]);
    assert!(snapshot.linked_pull_requests[0].merged);

    set(&fake, |issue| {
        issue["state"] = json!("CLOSED");
        issue["stateReason"] = json!("COMPLETED");
        issue["acts"]["nodes"] = json!([act("ClosedEvent", "2026-01-01T02:00:00Z", "boss")]);
    });
    fake.s.poll(true).await.unwrap();
    let told = fake.told();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].final_event && told[0].kind == "closed" && told[0].topic == Topic::Issue);
    assert_eq!(told[0].detail.actor.as_deref(), Some("boss"));
    let status = fake.s.issue_status("i1").unwrap();
    assert_eq!(status.status, WatchState::Completed);
    assert_eq!(status.stopped_because, Some(StoppedBecause::Done));
}

#[tokio::test]
async fn closing_and_reopening_are_told_while_the_watch_goes_on() {
    let fake = started("expiry").await;
    // Both between two looks.
    set(&fake, |issue| {
        issue["acts"]["nodes"] = json!([
            act("ClosedEvent", "2026-01-01T01:00:00Z", "boss"),
            act("ReopenedEvent", "2026-01-01T01:01:00Z", "boss"),
        ]);
    });
    fake.s.poll(true).await.unwrap();
    assert_eq!(fake.kinds(), ["issues:closed", "issues:reopened"]);
    assert_eq!(
        fake.s.issue_status("i1").unwrap().status,
        WatchState::Active
    );
}

#[tokio::test]
async fn a_digest_leaves_out_the_own_doing_and_goes_to_the_issues_function() {
    let fake = started("expiry").await;
    let mine = |mut remark: Value| {
        remark["author"]["login"] = json!("me");
        remark
    };
    set(&fake, |issue| {
        let at = "2026-01-01T01:00:00Z";
        let comments = [mine(comment(1, at, "on it")), comment(2, at, "thanks")];
        issue["comments"]["nodes"] = json!(comments);
        issue["acts"]["nodes"] = json!([
            act("AssignedEvent", at, "me"),
            act("ReopenedEvent", at, "boss"),
        ]);
    });
    fake.s.poll(true).await.unwrap();
    // The full stream, on the function of issues.
    let data = fake.s.store().unwrap().read().unwrap();
    fake.s
        .process(data.jobs.keys().next().unwrap())
        .await
        .unwrap();
    let calls = fake.s.bus.as_ref().unwrap().calls();
    assert!(calls.iter().any(|c| c.function == ON_ISSUE_EVENT_FN));
    assert!(calls.iter().all(|c| c.function != ON_EVENT_FN));
    // The same events by the default rules.
    let policy = NotificationPolicy {
        resolved_self: Some("me".into()),
        ..NotificationPolicy::actionable()
    };
    let sub = &data.subscribers["observer-of-i1"];
    let mut digest = Data::default();
    for job in data.jobs.values() {
        if let Job::Notify { event, .. } = job {
            notifications::route(&mut digest, event, sub, &policy, 0);
        }
    }
    assert_eq!(digest.jobs.len(), 1);
    let Some(Job::ReviewNotify { payload, .. }) = digest.jobs.values().next() else {
        panic!("a digest");
    };
    let mut kinds: Vec<_> = payload.items.iter().map(|i| i.kind.as_str()).collect();
    kinds.sort();
    assert_eq!(kinds, ["issue_comment:created", "issues:reopened"]);
}

#[tokio::test]
async fn an_issue_is_no_pull_request() {
    let fake = started("closed").await;
    assert!(matches!(fake.s.status("i1"), Err(Failure::NotFound)));
    // One id is one watch, of whichever kind.
    assert!(matches!(fake.watch("i1", 1).await, Err(Failure::Conflict)));
    fake.watch("w1", 1).await.unwrap();
    fake.told();
    assert!(matches!(fake.s.issue_status("w1"), Err(Failure::NotFound)));
    // Both kinds share a request, and each observer hears its own.
    let asked = fake.calls().len();
    set(&fake, |issue| {
        issue["comments"]["nodes"] = json!([comment(1, "2026-01-01T01:00:00Z", "hi")]);
    });
    fake.s.poll(true).await.unwrap();
    assert_eq!(fake.calls().len(), asked + 1);
    let told = fake.told();
    assert_eq!(told.len(), 1);
    assert_eq!(
        (told[0].watch_id.as_str(), told[0].topic),
        ("i1", Topic::Issue)
    );
    fake.s.unwatch_issue("i1").await.unwrap();
    let status = fake.s.issue_status("i1").unwrap();
    assert_eq!(status.stopped_because, Some(StoppedBecause::Unwatched));
    assert_eq!(fake.kinds(), NONE);
}

#[tokio::test]
async fn an_issue_is_looked_at_also_with_webhooks() {
    let mut fake = started("closed").await;
    fake.s.config.enabled = true;
    set(&fake, |issue| {
        issue["comments"]["nodes"] = json!([comment(1, "2026-01-01T01:00:00Z", "hi")]);
    });
    fake.s.poll(true).await.unwrap();
    assert_eq!(fake.kinds(), ["issue_comment:created"]);
    let data = fake.s.store().unwrap().read().unwrap();
    assert!(data.repos.is_empty(), "no hook for an issue");
}
