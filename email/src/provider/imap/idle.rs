//! Real-time IDLE listener. Server pushes `EXISTS` → we fetch the new UIDs and
//! dispatch via [`crate::events::dispatcher`]. NO polling: the timers are the
//! RFC 2177 IDLE refresh (29 minutes), the end of the hold (once, 60 seconds
//! after a start has caught up), and the backoff between reads of a mark
//! store that does not answer at a start; none of them asks the server for
//! mail.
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
use super::resume::{self, Mark, MarkStore, PrimeReason, Start, Stored};
use crate::events::Event;
use crate::events::dispatcher::{Delivery, EventDispatcher};

/// Waits before reading the mark store again when it did not answer, e.g.
/// while `state` is still starting next to this worker: about 24 s of
/// backoff, plus up to the call timeout per attempt while `state` hangs.
const LOAD_RETRY_BACKOFF_MS: [u64; 7] = [250, 500, 1_000, 2_000, 4_000, 8_000, 8_000];

/// How long after a listener has caught up mail is held while nothing
/// observes `email::on-new-mail`: long enough for observers to come back
/// after a restart. When it ends, what is still held is passed over, as
/// mail nobody observes always was.
const HOLD_AFTER_START: Duration = Duration::from_secs(60);

/// What a listener announces new mail to, and where it records how far it got.
pub struct Feed {
    pub dispatcher: Arc<dyn EventDispatcher>,
    pub marks: Arc<dyn MarkStore>,
    pub account: String,
    pub folder: String,
    /// Most UIDs announced by one catch-up (at a start, or of mail held while
    /// nothing observed); older ones are passed over. Shared with the
    /// configuration, so a new limit applies at the next catch-up.
    pub max_catch_up: Arc<AtomicUsize>,
}

/// Announce what arrived since the stored mark, then park on IDLE until the
/// server pushes data or shuts down. Returns the underlying connection error
/// so the supervisor (`connection::run_until_shutdown`) can decide whether to
/// reconnect.
pub async fn run<T>(mut session: async_imap::Session<T>, feed: Feed) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut observers_added = feed.dispatcher.observers_added();
    let (mut high_water, mut held) = resume_point(&mut session, &feed).await?;
    // From the end of the start, however long loading the mark took.
    let started = tokio::time::Instant::now();
    let (account, folder) = (&feed.account, &feed.folder);
    // `held`: mail nobody received is kept below the mark until something
    // observes.

    loop {
        // Taken before announcing: an observer added from here on ends the
        // IDLE below, even one added before the wait starts.
        if let Some(added) = observers_added.as_mut() {
            added.borrow_and_update();
        }
        // A held backlog is capped like a catch-up; live mail is not.
        // Nothing held could be announced with catch-up off.
        let hold =
            started.elapsed() < HOLD_AFTER_START && feed.max_catch_up.load(Ordering::Relaxed) > 0;
        held = announce_new(&mut session, &feed, &mut high_water, held, hold).await?
            == Announced::Stopped(Delivery::Unobserved);

        let mut idle = session.idle();
        idle.init()
            .await
            .map_err(|e| anyhow!("idle init failed: {e}"))?;

        // RFC 2177: re-issue IDLE every < 30 min. Return value resolves the
        // INSTANT the server pushes data; the timeout only fires if the server
        // is silent.
        let outcome = {
            let (idle_wait, interrupt) = idle.wait_with_timeout(Duration::from_secs(29 * 60));
            tokio::pin!(idle_wait);
            let mut interrupt = Some(interrupt);
            let woken = async {
                match observers_added.as_mut() {
                    Some(added) if held => {
                        if added.changed().await.is_err() {
                            std::future::pending::<()>().await;
                        }
                    }
                    _ => std::future::pending::<()>().await,
                }
            };
            // A backlog is held only until the hold ends: then the listener
            // wakes and passes it over, push or not.
            let hold_over = async {
                if held {
                    tokio::time::sleep_until(started + HOLD_AFTER_START).await;
                } else {
                    std::future::pending::<()>().await;
                }
            };
            let outcome = tokio::select! {
                outcome = &mut idle_wait => (outcome, false),
                () = woken => {
                    // Ends the IDLE: the wait answers ManualInterrupt.
                    interrupt.take();
                    (idle_wait.await, true)
                }
                () = hold_over => {
                    interrupt.take();
                    (idle_wait.await, true)
                }
            };
            drop(interrupt);
            outcome
        };
        let (outcome, woken) = outcome;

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
            Ok(IdleResponse::ManualInterrupt) if woken => {
                tracing::info!(
                    account = %account,
                    folder = %folder,
                    "imap IDLE: an observer arrived or the hold ended; looking again"
                );
            }
            // The stream ended on its own: let the supervisor reconnect.
            Ok(IdleResponse::ManualInterrupt) => {
                return Err(anyhow!("idle wait ended without a response"));
            }
            Err(e) => return Err(anyhow!("idle wait failed: {e}")),
        }
    }
}

/// Announces every UID above the mark (the newest `max_catch_up` of them when
/// `cap`), searching again after each batch until none is left, nothing
/// observes, or none of a batch could be announced.
async fn announce_new<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
    high_water: &mut HighWater,
    cap: bool,
    hold: bool,
) -> Result<Announced>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    loop {
        let before = high_water.uid;
        let above = fetch::uids_above(session, before).await?;
        let new_uids = if cap {
            capped(feed, high_water, above, false).await
        } else {
            above
        };
        if new_uids.is_empty() {
            return Ok(Announced::All);
        }
        tracing::info!(
            account = %feed.account,
            folder = %feed.folder,
            new_uid_count = new_uids.len(),
            high_water = before,
            "imap IDLE: new uids fetched"
        );
        let announced = announce(session, feed, new_uids, high_water, hold).await?;
        if announced != Announced::All || high_water.uid == before {
            return Ok(announced);
        }
    }
}

/// The listener's high-water mark once it has caught up: the stored mark when
/// it still applies, with everything above it announced (capped at
/// `max_catch_up`), else `UIDNEXT - 1`.
async fn resume_point<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
) -> Result<(HighWater, bool)>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let (account, folder) = (&feed.account, &feed.folder);
    let mailbox = session
        .select(folder)
        .await
        .map_err(|e| anyhow!("imap SELECT for uidnext failed: {e}"))?;
    let uid_next = match mailbox.uid_next {
        Some(uid_next) => uid_next,
        // An empty folder has nothing to search.
        None if mailbox.exists == 0 => 1,
        None => fetch::highest_uid(session).await?.saturating_add(1),
    };
    // Without UIDVALIDITY no stored mark applies: start from UIDNEXT - 1.
    let mut stored = Stored::Nothing;
    if mailbox.uid_validity.is_some() {
        stored = feed.marks.load(account, folder).await;
        for backoff_ms in LOAD_RETRY_BACKOFF_MS {
            if stored != Stored::Unreadable {
                break;
            }
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
            stored = feed.marks.load(account, folder).await;
        }
    }
    let mut high_water = HighWater {
        uid_validity: mailbox.uid_validity,
        uid: 0,
    };

    match resume::start(stored, mailbox.uid_validity, uid_next) {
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
                    feed.marks.remember(account, folder, mark).await;
                }
            } else {
                high_water.save(feed).await;
            }
            Ok((high_water, false))
        }
        Start::Resume(after) => {
            high_water.uid = after;
            tracing::info!(
                account = %account,
                folder = %folder,
                high_water = after,
                "imap IDLE: resuming from the stored mark"
            );
            // What is not announced here (nobody received it) is announced by
            // the search before IDLE, or once something observes.
            let above = capped(
                feed,
                &mut high_water,
                fetch::uids_above(session, after).await?,
                true,
            )
            .await;
            let held = announce(session, feed, above, &mut high_water, true).await?
                == Announced::Stopped(Delivery::Unobserved);
            Ok((high_water, held))
        }
    }
}

/// At most `max_catch_up` of `uids` (sorted, oldest first): the newest. The
/// older ones are passed over: the mark moves past them, they are logged as a
/// range, and `email::list` still reads them.
async fn capped(
    feed: &Feed,
    high_water: &mut HighWater,
    uids: Vec<u32>,
    at_start: bool,
) -> Vec<u32> {
    let max_catch_up = feed.max_catch_up.load(Ordering::Relaxed);
    let skipped_from = uids.first().copied();
    let caught = resume::catch_up(uids, max_catch_up);
    if let Some(through) = caught.skipped_through {
        if max_catch_up == 0 {
            tracing::info!(
                account = %feed.account,
                folder = %feed.folder,
                skipped = caught.skipped,
                "imap IDLE: catch-up is off (limits.max_catch_up_messages: 0); \
                 mail that arrived while away is not announced"
            );
        } else if at_start {
            tracing::warn!(
                account = %feed.account,
                folder = %feed.folder,
                skipped = caught.skipped,
                skipped_from,
                skipped_through = through,
                announced = caught.announce.len(),
                max_catch_up,
                "imap IDLE: more new mail than limits.max_catch_up_messages; \
                 older messages are not announced"
            );
        } else {
            // A backlog kept while nothing observes: every push moves past
            // the oldest, quietly.
            tracing::info!(
                account = %feed.account,
                folder = %feed.folder,
                skipped = caught.skipped,
                skipped_from,
                skipped_through = through,
                "imap IDLE: kept mail beyond limits.max_catch_up_messages passed over"
            );
        }
        high_water.uid = through;
        high_water.save(feed).await;
    }
    caught.announce
}

/// The highest UID announced, and the `UIDVALIDITY` it belongs to.
struct HighWater {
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
            feed.marks.save(&feed.account, &feed.folder, mark).await;
        }
    }
}

/// Announces `uids` in order, moving and saving the mark after each call: a
/// crash in between announces that message again on restart. With `hold`, it
/// stops at the first message while nothing observes `email::on-new-mail` and
/// leaves the mark before it, so that mail is announced once something
/// observes; without, such a message is passed over.
async fn announce<T>(
    session: &mut async_imap::Session<T>,
    feed: &Feed,
    uids: Vec<u32>,
    high_water: &mut HighWater,
    hold: bool,
) -> Result<Announced>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let (account, folder) = (&feed.account, &feed.folder);
    for uid in uids {
        match fetch::header_summary(session, uid).await {
            Ok(summary) => {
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
                if delivery == Delivery::Unobserved && !hold {
                    tracing::info!(
                        account = %account,
                        folder = %folder,
                        uid,
                        "imap IDLE: nothing observes email::on-new-mail; passed over"
                    );
                }
                if delivery == Delivery::Unobserved && hold {
                    tracing::info!(
                        account = %account,
                        folder = %folder,
                        uid,
                        "imap IDLE: nothing observes email::on-new-mail; kept until something does"
                    );
                    return Ok(Announced::Stopped(delivery));
                }
                // A message whose call failed, or that nobody observes once
                // the hold after a start is over, is passed over: it must not
                // hold up the folder.
                if uid > high_water.uid {
                    high_water.uid = uid;
                    high_water.save(feed).await;
                }
            }
            Err(e) => {
                // A fetch that failed because the connection is gone: reconnect
                // instead of failing every message after it.
                if let Err(gone) = session.noop().await {
                    return Err(anyhow!(
                        "connection lost while fetching uid {uid}: {e}; NOOP: {gone}"
                    ));
                }
                tracing::warn!(
                    account = %account,
                    folder = %folder,
                    uid,
                    error = %e,
                    "header_summary failed; skipping event for this uid"
                );
            }
        }
    }
    Ok(Announced::All)
}

/// Whether [`announce`] handed on every message, or stopped at one nobody
/// receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Announced {
    All,
    Stopped(Delivery),
}
