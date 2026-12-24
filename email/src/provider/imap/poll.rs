//! The listener for a server without `IDLE`: looks for new mail on an
//! interval (`limits.poll_interval_ms`), only while something observes
//! `email::on-new-mail`. It resumes, announces and keeps its mark as
//! [`super::idle`] does.
//!
//! It looks every second, in this process's memory, whether something still
//! observes. When the observer leaves, also in the middle of a look, it notes
//! the folder's newest message, then asks the server nothing. Once something
//! observes again, the mail up to that message is announced, since it arrived
//! while observed, and the mail of the time in between is passed over, as it is
//! with `IDLE`.

use anyhow::{Result, anyhow};
use std::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::fetch;
use super::idle::{self, Feed, HighWater};

/// How often the listener looks whether something observes. It reads this
/// process's memory only.
const OBSERVED_CHECK: Duration = Duration::from_secs(1);

/// Longest a pass over the folder may take. A search, a fetch and a `NOOP` have
/// a limit of their own; a `SELECT` has only this one.
const PASS_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// What the supervisor keeps of a listener across its sessions.
#[derive(Debug, Default)]
pub struct Seen {
    /// Whether the catch-up after the start of the worker is over.
    caught_up: bool,
    /// The `UIDVALIDITY` the UIDs below belong to.
    uid_validity: Option<u32>,
    /// The folder's newest message when the observer left; `None` while
    /// something observes.
    left_at: Option<u32>,
    /// The times in which nothing observed, until the mark is past them: the
    /// folder's newest message at the start and at the end of each.
    unobserved: Vec<(u32, u32)>,
}

/// Announces what arrived since the stored mark, then looks again on the
/// interval. Returns the connection's error, for the supervisor to reconnect.
pub async fn run<T>(
    mut session: async_imap::Session<T>,
    feed: Feed,
    interval_ms: &AtomicU64,
    seen: &mut Seen,
) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut high_water = in_time(idle::resume_point(&mut session, &feed)).await?;
    if !seen.caught_up {
        // Before asking who observes: right after a start the engine may not
        // have reported the observers yet.
        in_time(idle::announce_new(&mut session, &feed, &mut high_water)).await?;
        seen.caught_up = true;
    }
    high_water.waits_for_observer = true;
    // UIDs name nothing in a folder that was renumbered. A connection that ends
    // at `SELECT` reports no `UIDVALIDITY`, which says nothing about them.
    if high_water.uid_validity.is_some() && high_water.uid_validity != seen.uid_validity {
        seen.uid_validity = high_water.uid_validity;
        seen.left_at = None;
        seen.unobserved.clear();
    }
    loop {
        if !feed.dispatcher.observed() {
            if seen.left_at.is_none() {
                seen.left_at = Some(in_time(newest(&mut session, &high_water)).await?);
            }
            tokio::time::sleep(OBSERVED_CHECK).await;
            continue;
        }
        if let Some(after) = seen.left_at {
            let through = in_time(newest(&mut session, &high_water)).await?;
            seen.unobserved.push((after, through));
            seen.left_at = None;
        }
        high_water.unobserved.clone_from(&seen.unobserved);
        in_time(async {
            // Some servers search the folder as they last reported it.
            idle::still_there(&mut session).await?;
            idle::announce_new(&mut session, &feed, &mut high_water).await
        })
        .await?;
        seen.unobserved
            .retain(|(_, through)| *through > high_water.uid);
        // Read anew each time: a shorter interval applies to this wait too.
        let looked = Instant::now();
        while feed.dispatcher.observed()
            && looked.elapsed() < Duration::from_millis(interval_ms.load(Ordering::Relaxed))
        {
            tokio::time::sleep(OBSERVED_CHECK).await;
        }
    }
}

/// The newest UID in the folder; the listener's own position when there is no
/// newer one, or when the server refuses the search.
async fn newest<T>(session: &mut async_imap::Session<T>, high_water: &HighWater) -> Result<u32>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    // Some servers search the folder as they last reported it.
    idle::still_there(session).await?;
    let above = fetch::uids_above(session, high_water.uid).await?;
    Ok(above
        .and_then(|uids| uids.last().copied())
        .unwrap_or(high_water.uid))
}

async fn in_time<R>(pass: impl Future<Output = Result<R>>) -> Result<R> {
    tokio::time::timeout(PASS_TIMEOUT, pass)
        .await
        .unwrap_or_else(|_| Err(anyhow!("the server did not answer in time")))
}
