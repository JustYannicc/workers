//! A merge by somebody who watches the pull request.
use super::again_tests::watched;
use super::tests::{Fake, comment, items, waiting};
use super::*;
use crate::webhooks::ends::StoppedBecause;
use crate::webhooks::merged::EndedWatch;

/// GitHub merges it.
fn goes_in(fake: &Fake) {
    fake.pr(|pr| {
        pr["state"] = json!("MERGED");
        pr["merged"] = json!(true);
        pr["updatedAt"] = json!("2026-01-01T05:00:00Z");
    });
}
/// `w1` is the watch of who merges. `now`: it goes in at once.
async fn merge(fake: &Fake, now: bool) -> Option<EndedWatch> {
    let merge = async {
        if now {
            goes_in(fake);
        }
        Ok(())
    };
    fake.s.while_merging("w1", merge).await.unwrap().1
}
fn jobs(fake: &Fake) -> Vec<Job> {
    let data = fake.s.store().unwrap().read().unwrap();
    data.jobs.values().cloned().collect()
}

// Prevents: a turn that only says what the agent just did, and news that is lost
// because the watch ends without an event.
#[tokio::test]
async fn who_merges_hears_it_in_the_answer_and_everybody_else_as_always() {
    let fake = watched().await;
    fake.observe("w2");
    fake.watch("w2", 1).await.unwrap();
    let one = comment(1, "2026-01-01T04:00:00Z", "found before");
    fake.pr(|pr| pr["comments"]["nodes"] = json!([one]));
    fake.s.poll(true).await.unwrap();
    assert_eq!(jobs(&fake).len(), 2, "a digest for each waits");
    let two = comment(2, "2026-01-01T04:59:00Z", "right before the merge");
    fake.pr(|pr| pr["comments"]["nodes"] = json!([one, two]));

    let ended = merge(&fake, true).await.unwrap();
    assert_eq!(ended.stopped_because, Some(StoppedBecause::Done));
    let said = |i: &notifications::DigestItem| i.detail.as_ref()?.body.clone();
    let said: Vec<_> = ended.untold.iter().filter_map(said).collect();
    assert_eq!(said, ["found before", "right before the merge"]);
    assert_eq!(fake.s.status("w1").unwrap().status, WatchState::Completed);
    // Nothing comes after it, and nothing is untold twice.
    fake.s.poll(true).await.unwrap();
    fake.s.maintain().await.unwrap();
    let left = jobs(&fake);
    let [Job::ReviewNotify { target, .. }] = &left[..] else {
        panic!("one digest");
    };
    assert_eq!(target.id, "observer-of-w2");
    let kinds = ["issue_comment:created", "issue_comment:created", "merged"];
    assert_eq!(waiting(&fake), kinds);
    assert!(fake.s.watch_status("w1").await.unwrap().untold.is_empty());
}

// Prevents: a watch that ends although the merge waits for a queue or for checks.
#[tokio::test]
async fn a_merge_that_waits_is_told_when_it_happens() {
    let fake = watched().await;
    assert!(merge(&fake, false).await.is_none());
    assert_eq!(fake.s.status("w1").unwrap().status, WatchState::Active);
    goes_in(&fake);
    fake.s.poll(true).await.unwrap();
    assert_eq!(waiting(&fake), ["merged"]);
}

// Prevents: a look that finds the merge before the watch has ended tells it.
#[tokio::test]
async fn a_look_at_the_same_moment_does_not_tell_it() {
    let fake = watched().await;
    let went_in = tokio::sync::Notify::new();
    let merge = async {
        goes_in(&fake);
        went_in.notify_one();
        // gh takes a moment longer than the look.
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        Ok(())
    };
    let look = async {
        went_in.notified().await;
        fake.s.poll(true).await.unwrap();
    };
    let (ended, ()) = tokio::join!(fake.s.while_merging("w1", merge), look);
    assert!(ended.unwrap().1.is_some());
    assert!(items(&fake).is_empty());
}

// Prevents: a merge that ends somebody else's watch.
#[tokio::test]
async fn only_a_watch_of_this_pull_request_is_taken() {
    let fake = watched().await;
    let code = |id: &str, repo: &str, number: u64| match fake.s.is_watch_of(id, repo, number) {
        Ok(()) => String::new(),
        Err(iii_sdk::Error::Remote { code, .. }) => code,
        Err(other) => panic!("{other}"),
    };
    assert_eq!(code("w1", "Owner/Repo", 1), "");
    assert_eq!(code("w9", "owner/repo", 1), "watch_not_found");
    assert_eq!(code("w1", "owner/repo", 2), "other_watch");
    assert_eq!(code("w1", "owner/other", 1), "other_watch");
}
