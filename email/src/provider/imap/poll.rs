//! The listener for a server without `IDLE`: looks for new mail on an
//! interval (`limits.poll_interval_ms`), only while something observes
//! `email::on-new-mail`. It resumes, announces and keeps its mark as
//! [`super::idle`] does.
//!
//! While nothing observes, it asks the server nothing. Mail that arrives then
//! is passed over once something observes again, as it is with `IDLE`.

use anyhow::{Result, anyhow};
use std::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

use super::idle::{self, Feed};

/// How often a listener that asks the server nothing looks whether something
/// observes again. It reads this process's memory only.
const OBSERVED_CHECK: Duration = Duration::from_secs(1);

/// Longest a pass over the folder may take. `IDLE` notices a dead connection
/// by its own timeout; a poll has only this one.
const PASS_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Announces what arrived since the stored mark, then looks again on the
/// interval. Returns the connection's error, for the supervisor to reconnect.
///
/// `skipping` is the supervisor's: set while mail is passed over because
/// nothing observes, so a session that ends meanwhile does not make the next
/// one announce that mail.
pub async fn run<T>(
    mut session: async_imap::Session<T>,
    feed: Feed,
    interval_ms: &AtomicU64,
    skipping: &mut bool,
) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut high_water = if *skipping {
        in_time(idle::newest_point(&mut session, &feed)).await?
    } else {
        in_time(idle::resume_point(&mut session, &feed)).await?
    };
    *skipping = false;
    loop {
        if !feed.dispatcher.observed() {
            *skipping = true;
            tokio::time::sleep(OBSERVED_CHECK).await;
            continue;
        }
        if *skipping {
            high_water = in_time(idle::newest_point(&mut session, &feed)).await?;
            *skipping = false;
        }
        in_time(async {
            // Some servers search the folder as they last reported it.
            session
                .noop()
                .await
                .map_err(|e| anyhow!("imap NOOP failed: {e}"))?;
            idle::announce_new(&mut session, &feed, &mut high_water).await
        })
        .await?;
        tokio::time::sleep(Duration::from_millis(interval_ms.load(Ordering::Relaxed))).await;
    }
}

async fn in_time<R>(pass: impl Future<Output = Result<R>>) -> Result<R> {
    tokio::time::timeout(PASS_TIMEOUT, pass)
        .await
        .unwrap_or_else(|_| Err(anyhow!("the server did not answer in time")))
}
