//! Real-time IDLE listener. Server pushes `EXISTS` → we fetch the new UIDs and
//! dispatch via [`crate::events::dispatcher`]. No polling here ([`super::poll`]
//! serves a server without IDLE): the timers are the
//! RFC 2177 IDLE refresh (29 minutes, after which the listener searches above
//! its mark once, as after any wake), the backoff between reads of a mark
//! store that does not answer at a start, and a start's short wait for the
//! observers the engine reports.
//!
//! Each start (first connect, reconnect, restart) resumes from the mark
//! [`super::resume`] stored for the folder, so mail that landed while the
//! listener was away is announced before it idles. Before every IDLE the
//! listener also looks above its mark once more: a server reports mail that
//! lands while the listener is busy fetching outside IDLE, where the next
//! wait does not see it. (A push that lands between that last search and
//! the IDLE command still waits for the next push or the 29-minute refresh.)

use anyhow::{Result, anyhow};
use async_imap::extensions::idle::IdleResponse;
use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

use super::fetch;
use super::lost_fetches::{LostFetches, MAX_LOST_FETCHES};
use super::resume::{self, Mark, MarkStore, Place, PrimeReason, Start, Stored};
use crate::events::Event;
use crate::events::dispatcher::{Delivery, EventDispatcher};

/// Waits before reading the mark store again when it did not answer, e.g.
/// while `state` is still starting next to this worker: about 24 s of
/// backoff over eight reads, plus up to the 5 s call timeout per read while
/// `state` hangs (about a minute in all). Listeners starting together share
/// one claim call, so that holds however many folders are watched.
const LOAD_RETRY_BACKOFF_MS: [u64; 7] = [250, 500, 1_000, 2_000, 4_000, 8_000, 8_000];

/// What a listener announces new mail to, and where it records how far it got.
pub struct Feed {
    pub dispatcher: Arc<dyn EventDispatcher>,
    pub marks: Arc<dyn MarkStore>,
    /// The folder, and the server and login it was read through this time.
    pub place: Place,
    /// Most UIDs announced by one catch-up at a start; older ones are passed
    /// over. Shared with the configuration, so a new limit applies at the
    /// next start.
    pub max_catch_up: Arc<AtomicUsize>,
    /// The messages whose fetch ended this listener's sessions, kept across
    /// its reconnects.
    pub lost_fetches: Arc<LostFetches>,
}

/// Announce what arrived since the stored mark, then park on IDLE until the
/// server pushes data or shuts down. Returns the underlying connection error
/// so the supervisor (`connection::run_until_shutdown`) can decide whether to
/// reconnect.
pub async fn run<T>(mut session: async_imap::Session<T>, feed: Feed) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut high_water = resume_point(&mut session, &feed).await?;
    let (account, folder) = (&feed.place.account, &feed.place.folder);

    loop {
        announce_new(&mut session, &feed, &mut high_water).await?;

        let mut idle = session.idle();
        idle.init()
            .await
            .map_err(|e| anyhow!("idle init failed: {e}"))?;

        // RFC 2177: re-issue IDLE every < 30 min. Return value resolves the
        // INSTANT the server pushes data; the timeout only fires if the server
        // is silent.
        let outcome = {
            let (idle_wait, _interrupt) = idle.wait_with_timeout(Duration::from_secs(29 * 60));
            idle_wait.await
        };

        session = idle
            .done()
            .await
            .map_err(|e| anyhow!("idle done failed: {e}"))?;

        match outcome {
            // The new UIDs are fetched at the top of the loop.
            Ok(IdleResponse::NewData(_)) => {}
            Ok(IdleResponse::Timeout) => {
                // Server was silent for 29min — re-IDLE. Not a poll: the wait
                // would have returned earlier if anything arrived.
                tracing::info!(account = %account, folder = %folder, "imap IDLE: 29min refresh");
            }
            // The stream ended (the interrupt is kept until the wait ends): let
            // the supervisor reconnect.
            Ok(IdleResponse::ManualInterrupt) => {
                return Err(anyhow!("idle wait ended without a response"));
            }
            Err(e) => return Err(anyhow!("idle wait failed: {e}")),
        }
    }
}

/// Announces every UID above the mark, searching again after each batch until
/// none is left or none of a batch could be announced.
pub(super) async fn announce_new<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
    high_water: &mut HighWater,
) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    loop {
        let before = high_water.uid;
        let new_uids = fetch::uids_above(session, before).await?;
        if new_uids.is_empty() {
            return Ok(());
        }
        tracing::info!(
            account = %feed.place.account,
            folder = %feed.place.folder,
            new_uid_count = new_uids.len(),
            high_water = before,
            "imap IDLE: new uids fetched"
        );
        announce(session, feed, new_uids, high_water).await?;
        if high_water.uid == before {
            return Ok(());
        }
    }
}

/// `UIDNEXT - 1` of the folder as it is now.
async fn newest<T>(session: &mut async_imap::Session<T>, folder: &str) -> Result<HighWater>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mailbox = session
        .select(folder)
        .await
        .map_err(|e| anyhow!("imap SELECT for uidnext failed: {e}"))?;
    let uid = match mailbox.uid_next {
        Some(uid_next) => uid_next.saturating_sub(1),
        // An empty folder has nothing to search.
        None if mailbox.exists == 0 => 0,
        None => fetch::highest_uid(session).await?,
    };
    Ok(HighWater {
        uid_validity: mailbox.uid_validity,
        uid,
    })
}

/// The folder's newest message as the high-water mark, stored: what is there
/// already is passed over.
pub(super) async fn newest_point<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
) -> Result<HighWater>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let high_water = newest(session, &feed.place.folder).await?;
    high_water.save(feed).await;
    Ok(high_water)
}

/// The listener's high-water mark once it has caught up: the stored mark when
/// it still applies, with everything above it announced (capped at
/// `max_catch_up`), else `UIDNEXT - 1`.
pub(super) async fn resume_point<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
) -> Result<HighWater>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let (account, folder) = (&feed.place.account, &feed.place.folder);
    let mut high_water = newest(session, folder).await?;
    let uid_next = high_water.uid.saturating_add(1);
    // Without UIDVALIDITY no stored mark applies: start from UIDNEXT - 1.
    let mut stored = Stored::Nothing;
    if high_water.uid_validity.is_some() {
        stored = feed.marks.load(&feed.place).await;
        for backoff_ms in LOAD_RETRY_BACKOFF_MS {
            if stored != Stored::Unreadable {
                break;
            }
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
            stored = feed.marks.load(&feed.place).await;
        }
    }

    match resume::start(stored, high_water.uid_validity, uid_next) {
        Start::Prime(uid, reason) => {
            tracing::info!(
                account = %account,
                folder = %folder,
                high_water = uid,
                ?reason,
                "imap IDLE: starting from UIDNEXT - 1"
            );
            high_water.uid = uid;
            // Stored now, so a restart before the first new message still
            // resumes from here; not over a mark `state` could not return.
            if reason == PrimeReason::StoreUnavailable {
                // Kept in memory, so a reconnect resumes from here.
                if let Some(mark) = high_water.mark() {
                    feed.marks.remember(&feed.place, mark).await;
                }
            } else {
                high_water.save(feed).await;
            }
            Ok(high_water)
        }
        Start::Resume(after) => {
            high_water.uid = after;
            tracing::info!(
                account = %account,
                folder = %folder,
                high_water = after,
                "imap IDLE: resuming from the stored mark"
            );
            let above = capped(
                feed,
                &mut high_water,
                fetch::uids_above(session, after).await?,
            )
            .await;
            if !above.is_empty() {
                feed.dispatcher.observers_known().await;
            }
            announce(session, feed, above, &mut high_water).await?;
            Ok(high_water)
        }
    }
}

/// At most `max_catch_up` of `uids` (sorted, oldest first): the newest. The
/// older ones are passed over: the mark moves past them, they are logged as a
/// range, and `email::list` still reads them.
async fn capped(feed: &Feed, high_water: &mut HighWater, uids: Vec<u32>) -> Vec<u32> {
    let max_catch_up = feed.max_catch_up.load(Ordering::Relaxed);
    let skipped_from = uids.first().copied();
    let caught = resume::catch_up(uids, max_catch_up);
    if let Some(through) = caught.skipped_through {
        if max_catch_up == 0 {
            tracing::info!(
                account = %feed.place.account,
                folder = %feed.place.folder,
                skipped = caught.skipped,
                "imap IDLE: catch-up is off (limits.max_catch_up_messages: 0); \
                 mail that arrived while away is not announced"
            );
        } else {
            tracing::warn!(
                account = %feed.place.account,
                folder = %feed.place.folder,
                skipped = caught.skipped,
                skipped_from,
                skipped_through = through,
                announced = caught.announce.len(),
                max_catch_up,
                "imap IDLE: more mail arrived while away than \
                 limits.max_catch_up_messages; older messages are not announced"
            );
        }
        high_water.uid = through;
        high_water.save(feed).await;
    }
    caught.announce
}

/// The highest UID announced, and the `UIDVALIDITY` it belongs to.
pub(super) struct HighWater {
    uid_validity: Option<u32>,
    uid: u32,
}

impl HighWater {
    /// The mark to keep; none without UIDVALIDITY, since it could not be
    /// checked on the next start.
    fn mark(&self) -> Option<Mark> {
        self.uid_validity.map(|uid_validity| Mark {
            uid_validity,
            uid: self.uid,
        })
    }

    async fn save(&self, feed: &Feed) {
        if let Some(mark) = self.mark() {
            feed.marks.save(&feed.place, mark).await;
        }
    }
}

/// Announces `uids` in order, moving and saving the mark after each call: a
/// crash in between announces that message again on restart.
async fn announce<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
    uids: Vec<u32>,
    high_water: &mut HighWater,
) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let (account, folder) = (&feed.place.account, &feed.place.folder);
    for uid in uids {
        if feed
            .lost_fetches
            .given_up(&feed.place, high_water.uid_validity, uid)
        {
            // Resuming at it once more would end this session too, and nothing
            // after it would ever be announced.
            tracing::warn!(
                account = %account,
                folder = %folder,
                uid,
                sessions = MAX_LOST_FETCHES,
                "imap IDLE: fetching this message ended every session that tried; \
                 passed over, email::on-new-mail is not called for it"
            );
            if uid > high_water.uid {
                high_water.uid = uid;
                high_water.save(feed).await;
            }
            continue;
        }
        let fetched = match fetch::fetched_headers(session, uid).await {
            Ok(Some(summary)) => Ok(summary),
            Ok(None) => Err(anyhow!("the server sent no FETCH for uid {uid}")),
            Err(e) => Err(e),
        };
        match fetched {
            Ok(summary) => {
                feed.lost_fetches.fetched();
                tracing::info!(
                    account = %account,
                    folder = %folder,
                    uid,
                    from = summary.from.as_deref().unwrap_or(""),
                    subject = summary.subject.as_deref().unwrap_or(""),
                    "imap IDLE: new message; dispatching email::on-new-mail"
                );
                let delivery = feed
                    .dispatcher
                    .dispatch(Event {
                        account: account.clone(),
                        folder: folder.clone(),
                        uid,
                        uid_validity: high_water.uid_validity,
                        message_id: summary.message_id,
                        from: summary.from,
                        subject: summary.subject,
                        snippet: summary.snippet,
                        ts: summary.ts,
                    })
                    .await;
                if delivery != Delivery::Sent {
                    // Nothing observes, or the call failed: passed over, as
                    // live mail always was; it must not hold up the folder.
                    tracing::info!(
                        account = %account,
                        folder = %folder,
                        uid,
                        ?delivery,
                        "imap IDLE: email::on-new-mail not delivered; passed over"
                    );
                }
                if uid > high_water.uid {
                    high_water.uid = uid;
                    high_water.save(feed).await;
                }
            }
            Err(e) => {
                // A fetch that failed because the connection is gone: reconnect
                // instead of failing every message after it. The next session
                // resumes at this message, so it is counted.
                if let Err(gone) = session.noop().await {
                    feed.lost_fetches
                        .lost(&feed.place, high_water.uid_validity, uid);
                    return Err(anyhow!(
                        "connection lost while fetching uid {uid}: {e}; NOOP: {gone}"
                    ));
                }
                tracing::warn!(
                    account = %account,
                    folder = %folder,
                    uid,
                    error = %e,
                    "header fetch failed; retried on the next pass unless a later message is announced first"
                );
            }
        }
    }
    Ok(())
}
