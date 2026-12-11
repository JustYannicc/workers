//! Where an IDLE listener picks up after a reconnect or a restart. The
//! highest UID announced per folder of an account's mailbox (a [`Place`]) is
//! kept in the `state` worker together with the folder's `UIDVALIDITY`, so
//! mail that landed while the listener was away is announced once it is back
//! instead of being skipped.
//!
//! Up to the hand-off to the SDK, the worker calls `email::on-new-mail` at
//! least once per message it announces: the mark is saved after each call,
//! so a crash between the call and the save announces that message again.
//! Some messages are passed over (the cap, a changed `UIDVALIDITY`, a failed
//! call, an unreadable store); the README says when.

use async_trait::async_trait;
use iii_sdk::{CallRequest, IIIClient};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// `state` scope that holds the marks; one key per [`Place`].
pub const STATE_SCOPE: &str = "email";
const STATE_TIMEOUT_MS: u64 = 5_000;
/// A `state` call that fails after this long (it hung until its timeout)
/// pauses saves for [`STATE_COOLDOWN`], so a hung `state` costs a catch-up
/// one timeout instead of one per message. Loads are never paused, so a
/// listener starting up still finds its mark; quick failures (no `state`
/// worker yet) pause nothing: the listener's start retries them.
const SLOW_FAILURE: Duration = Duration::from_secs(1);
const STATE_COOLDOWN: Duration = Duration::from_secs(30);

/// What every IDLE listener resumes with: where marks are kept, and the most
/// messages one catch-up announces (`limits.max_catch_up_messages`, updated
/// when the configuration changes).
#[derive(Clone)]
pub struct Resume {
    pub marks: Arc<dyn MarkStore>,
    pub max_catch_up: Arc<AtomicUsize>,
}

impl Resume {
    pub fn new(marks: Arc<dyn MarkStore>, max_catch_up: usize) -> Self {
        Self {
            marks,
            max_catch_up: Arc::new(AtomicUsize::new(max_catch_up)),
        }
    }

    pub fn set_max_catch_up(&self, max: usize) {
        self.max_catch_up.store(max, Ordering::Relaxed);
    }
}

/// The highest UID announced in a folder, valid only while the folder keeps
/// the same `UIDVALIDITY` (RFC 3501 §2.3.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub uid_validity: u32,
    pub uid: u32,
}

/// The folder a mark belongs to: the account's name, and the server and
/// login it reads. UIDs and `UIDVALIDITY` values mean nothing on another
/// server or mailbox (small `UIDVALIDITY` values are common), so an account
/// pointed at another one starts from `UIDNEXT - 1` instead of trusting the
/// old mailbox's mark.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub account: String,
    pub host: String,
    pub port: u16,
    pub login: String,
    pub folder: String,
}

impl Place {
    /// `state` key of the folder's mark. JSON-encoded so every part may
    /// contain any character, `/` included.
    pub fn state_key(&self) -> String {
        let Self {
            account,
            host,
            port,
            login,
            folder,
        } = self;
        format!(
            "new-mail-mark:{}",
            json!([account, host, port, login, folder])
        )
    }
}

/// What a [`MarkStore`] holds for a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Mark(Mark),
    /// Nothing, or a value that is not a mark (overwritten on the next save).
    Nothing,
    /// The store did not answer.
    Unreadable,
}

/// Where a listener keeps its marks. Best effort: a store that cannot be
/// reached never fails the listener, which then starts from `UIDNEXT - 1`.
#[async_trait]
pub trait MarkStore: Send + Sync {
    async fn load(&self, place: &Place) -> Stored;
    async fn save(&self, place: &Place, mark: Mark);
    /// Keeps `mark` for this process only, without writing it to the store:
    /// a start from `UIDNEXT - 1` while the store could not be read.
    async fn remember(&self, _place: &Place, _mark: Mark) {}
}

/// A [`MarkStore`] on the `state` worker (`state::get` / `state::set`). It
/// also remembers the last mark it saved per folder, so a listener that
/// reconnects while `state` is down (or behind) resumes from it.
pub struct StateMarks {
    iii: Arc<IIIClient>,
    unavailable: AtomicBool,
    /// When the last slow failure happened.
    hung_at: Mutex<Option<Instant>>,
    saved: Mutex<HashMap<String, Mark>>,
}

impl StateMarks {
    pub fn new(iii: Arc<IIIClient>) -> Self {
        Self {
            iii,
            unavailable: AtomicBool::new(false),
            hung_at: Mutex::default(),
            saved: Mutex::default(),
        }
    }

    /// Keeps `mark` in memory unless it is behind the one kept for `key`
    /// (same `UIDVALIDITY`, lower UID); says whether it was kept.
    fn keep(&self, key: &str, mark: Mark) -> bool {
        let Ok(mut saved) = self.saved.lock() else {
            return true;
        };
        let behind = behind(saved.get(key).copied(), mark);
        if !behind {
            saved.insert(key.to_string(), mark);
        }
        !behind
    }

    fn saved(&self, key: &str) -> Option<Mark> {
        self.saved.lock().ok()?.get(key).copied()
    }

    async fn call(
        &self,
        function_id: &str,
        payload: serde_json::Value,
    ) -> Option<serde_json::Value> {
        let started = Instant::now();
        let hung_at = self.hung_at.lock().ok().and_then(|at| *at);
        // Only saves pause: a listener starting up keeps asking for its mark,
        // so one slow call does not make it start over and overwrite it.
        if function_id == "state::set" && cooling_down(hung_at, started) {
            tracing::debug!(function_id, "state hung recently; save skipped");
            return None;
        }
        let result = self
            .iii
            .call(CallRequest {
                function_id: function_id.to_string(),
                payload,
                action: None,
                timeout_ms: Some(STATE_TIMEOUT_MS),
            })
            .await;
        match result {
            Ok(value) => {
                if self.unavailable.swap(false, Ordering::Relaxed) {
                    tracing::info!(
                        "state is reachable again; email::on-new-mail resumes from stored marks"
                    );
                }
                Some(value)
            }
            Err(e) => {
                if started.elapsed() >= SLOW_FAILURE
                    && let Ok(mut at) = self.hung_at.lock()
                {
                    *at = Some(Instant::now());
                }
                // Logged once per outage: every listener shares this store.
                if !self.unavailable.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        function_id,
                        error = %e,
                        "state is unavailable; new-mail marks are kept in memory only, and a \
                         listener with no mark in memory starts from UIDNEXT - 1"
                    );
                } else {
                    tracing::debug!(function_id, error = %e, "state call failed");
                }
                None
            }
        }
    }
}

/// Whether `state` saves are paused: within [`STATE_COOLDOWN`] of a slow
/// failure.
fn cooling_down(hung_at: Option<Instant>, now: Instant) -> bool {
    hung_at.is_some_and(|at| now.saturating_duration_since(at) < STATE_COOLDOWN)
}

#[async_trait]
impl MarkStore for StateMarks {
    async fn load(&self, place: &Place) -> Stored {
        let key = place.state_key();
        let answer = self
            .call("state::get", json!({ "scope": STATE_SCOPE, "key": key }))
            .await;
        let stored = match answer {
            None => Stored::Unreadable,
            Some(value) if value.is_null() => Stored::Nothing,
            Some(value) => match serde_json::from_value(value) {
                Ok(mark) => Stored::Mark(mark),
                Err(e) => {
                    tracing::warn!(
                        account = %place.account,
                        folder = %place.folder,
                        error = %e,
                        "stored new-mail mark is not a mark; ignoring it"
                    );
                    Stored::Nothing
                }
            },
        };
        newest(stored, self.saved(&key))
    }

    async fn save(&self, place: &Place, mark: Mark) {
        let key = place.state_key();
        // Two listeners of one folder overlap while a reload replaces them:
        // the older one must not move the mark back, here or in `state`.
        if !self.keep(&key, mark) {
            return;
        }
        self.call(
            "state::set",
            json!({ "scope": STATE_SCOPE, "key": key, "value": mark }),
        )
        .await;
    }

    async fn remember(&self, place: &Place, mark: Mark) {
        self.keep(&place.state_key(), mark);
    }
}

/// Whether `mark` is behind the one `kept`: the same `UIDVALIDITY` and a
/// lower UID, as an older listener saves while its replacement runs.
pub fn behind(kept: Option<Mark>, mark: Mark) -> bool {
    kept.is_some_and(|kept| kept.uid_validity == mark.uid_validity && kept.uid > mark.uid)
}

/// What `state` answered, unless this process saved a mark `state` does not
/// have: a newer UID, a new `UIDVALIDITY`, or anything while `state` has
/// nothing to say.
pub fn newest(stored: Stored, saved: Option<Mark>) -> Stored {
    match (stored, saved) {
        (Stored::Mark(m), Some(s)) if s.uid_validity == m.uid_validity && s.uid <= m.uid => {
            Stored::Mark(m)
        }
        (_, Some(s)) => Stored::Mark(s),
        (other, None) => other,
    }
}

/// Why a listener does not resume from a stored mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimeReason {
    /// No mark is stored.
    NothingStored,
    /// The store did not answer.
    StoreUnavailable,
    /// The folder was recreated or renumbered: the stored UIDs mean nothing.
    UidValidityChanged,
    /// The server did not report `UIDVALIDITY`, so a stored mark cannot be
    /// trusted.
    NoUidValidity,
}

/// Where a listener starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Announce the UIDs above this one, then idle.
    Resume(u32),
    /// Announce nothing that is already in the folder: start from this UID
    /// (`UIDNEXT - 1`).
    Prime(u32, PrimeReason),
}

/// Decides where a listener starts from the stored mark and what `SELECT`
/// reported (`uid_next` is the folder's `UIDNEXT`).
pub fn start(stored: Stored, uid_validity: Option<u32>, uid_next: u32) -> Start {
    let primed = uid_next.saturating_sub(1);
    let Some(uid_validity) = uid_validity else {
        return Start::Prime(primed, PrimeReason::NoUidValidity);
    };
    match stored {
        Stored::Nothing => Start::Prime(primed, PrimeReason::NothingStored),
        Stored::Unreadable => Start::Prime(primed, PrimeReason::StoreUnavailable),
        Stored::Mark(mark) if mark.uid_validity != uid_validity => {
            Start::Prime(primed, PrimeReason::UidValidityChanged)
        }
        // A mark above what the server reports would hide the next arrivals;
        // UIDs only grow, so the server's figure wins.
        Stored::Mark(mark) => Start::Resume(mark.uid.min(primed)),
    }
}

/// The UIDs a resuming listener announces, capped so a long outage cannot
/// flood observers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatchUp {
    /// The newest `max` UIDs, oldest first.
    pub announce: Vec<u32>,
    /// How many older UIDs are passed over.
    pub skipped: usize,
    /// The newest UID passed over: the mark moves here before announcing.
    pub skipped_through: Option<u32>,
}

/// Splits the UIDs above the mark (any order) into those to announce and those
/// to pass over: the newest `max` are announced, oldest first.
pub fn catch_up(mut uids: Vec<u32>, max: usize) -> CatchUp {
    uids.sort_unstable();
    uids.dedup();
    let skipped = uids.len().saturating_sub(max);
    let announce = uids.split_off(skipped);
    CatchUp {
        announce,
        skipped,
        skipped_through: uids.last().copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALIDITY: u32 = 1_700_000_000;

    fn mark(uid: u32) -> Mark {
        Mark {
            uid_validity: VALIDITY,
            uid,
        }
    }

    fn stored(uid: u32) -> Stored {
        Stored::Mark(mark(uid))
    }

    #[test]
    fn a_lower_mark_of_the_same_uidvalidity_is_behind() {
        let kept = Mark {
            uid_validity: 7,
            uid: 45,
        };
        assert!(behind(
            Some(kept),
            Mark {
                uid_validity: 7,
                uid: 42
            }
        ));
        assert!(!behind(
            Some(kept),
            Mark {
                uid_validity: 7,
                uid: 45
            }
        ));
        assert!(!behind(
            Some(kept),
            Mark {
                uid_validity: 7,
                uid: 46
            }
        ));
        assert!(
            !behind(
                Some(kept),
                Mark {
                    uid_validity: 8,
                    uid: 1
                }
            ),
            "a new UIDVALIDITY wins"
        );
        assert!(!behind(
            None,
            Mark {
                uid_validity: 7,
                uid: 1
            }
        ));
    }

    #[test]
    fn a_stored_mark_with_the_same_uidvalidity_resumes_from_it() {
        assert_eq!(start(stored(40), Some(VALIDITY), 46), Start::Resume(40));
    }

    #[test]
    fn a_stored_mark_with_another_uidvalidity_primes_from_uidnext() {
        assert_eq!(
            start(stored(40), Some(VALIDITY + 1), 46),
            Start::Prime(45, PrimeReason::UidValidityChanged)
        );
    }

    #[test]
    fn nothing_stored_primes_from_uidnext() {
        assert_eq!(
            start(Stored::Nothing, Some(VALIDITY), 46),
            Start::Prime(45, PrimeReason::NothingStored)
        );
        assert_eq!(
            start(Stored::Nothing, Some(VALIDITY), 1),
            Start::Prime(0, PrimeReason::NothingStored),
            "an empty folder"
        );
    }

    #[test]
    fn an_unreadable_store_primes_from_uidnext() {
        assert_eq!(
            start(Stored::Unreadable, Some(VALIDITY), 46),
            Start::Prime(45, PrimeReason::StoreUnavailable)
        );
    }

    #[test]
    fn without_uidvalidity_a_stored_mark_is_not_trusted() {
        assert_eq!(
            start(stored(40), None, 46),
            Start::Prime(45, PrimeReason::NoUidValidity)
        );
    }

    #[test]
    fn a_mark_above_uidnext_falls_back_to_the_server() {
        assert_eq!(start(stored(90), Some(VALIDITY), 46), Start::Resume(45));
    }

    #[test]
    fn catch_up_under_the_cap_announces_everything_oldest_first() {
        assert_eq!(
            catch_up(vec![43, 41, 42], 500),
            CatchUp {
                announce: vec![41, 42, 43],
                skipped: 0,
                skipped_through: None,
            }
        );
        assert_eq!(
            catch_up(vec![], 500),
            CatchUp {
                announce: vec![],
                skipped: 0,
                skipped_through: None,
            }
        );
    }

    #[test]
    fn catch_up_over_the_cap_announces_the_newest_and_skips_the_rest() {
        assert_eq!(
            catch_up(vec![45, 41, 44, 42, 43], 2),
            CatchUp {
                announce: vec![44, 45],
                skipped: 3,
                skipped_through: Some(43),
            }
        );
    }

    #[test]
    fn a_cap_of_zero_skips_everything() {
        assert_eq!(
            catch_up(vec![41, 42], 0),
            CatchUp {
                announce: vec![],
                skipped: 2,
                skipped_through: Some(42),
            }
        );
    }

    #[test]
    fn the_mark_saved_in_memory_covers_for_state() {
        assert_eq!(
            newest(stored(40), Some(mark(42))),
            stored(42),
            "a save state missed"
        );
        assert_eq!(newest(stored(42), Some(mark(40))), stored(42));
        let renumbered = Mark {
            uid_validity: VALIDITY + 1,
            uid: 5,
        };
        assert_eq!(
            newest(stored(40), Some(renumbered)),
            Stored::Mark(renumbered),
            "a new UIDVALIDITY state missed"
        );
        assert_eq!(newest(Stored::Unreadable, Some(mark(42))), stored(42));
        assert_eq!(newest(Stored::Nothing, Some(mark(42))), stored(42));
        assert_eq!(newest(Stored::Unreadable, None), Stored::Unreadable);
        assert_eq!(newest(Stored::Nothing, None), Stored::Nothing);
    }

    #[test]
    fn a_hung_state_pauses_calls_for_the_cooldown() {
        let at = Instant::now();
        assert!(!cooling_down(None, at));
        assert!(cooling_down(Some(at), at + Duration::from_secs(29)));
        assert!(!cooling_down(Some(at), at + STATE_COOLDOWN));
    }

    fn place(account: &str, host: &str, login: &str, folder: &str) -> Place {
        Place {
            account: account.into(),
            host: host.into(),
            port: 993,
            login: login.into(),
            folder: folder.into(),
        }
    }

    #[test]
    fn the_state_key_keeps_accounts_mailboxes_and_folders_apart() {
        assert_eq!(
            place("support", "imap.example.com", "help", "INBOX").state_key(),
            r#"new-mail-mark:["support","imap.example.com",993,"help","INBOX"]"#
        );
        let key = |a, h, l, f| place(a, h, l, f).state_key();
        assert_ne!(key("a/b", "h", "l", "c"), key("a", "h", "l", "b/c"));
        // One account name re-pointed at another server or login is
        // another mailbox, with its own UIDs.
        assert_ne!(
            key("support", "old.example", "help", "INBOX"),
            key("support", "new.example", "help", "INBOX")
        );
        assert_ne!(
            key("support", "h", "help", "INBOX"),
            key("support", "h", "sales", "INBOX")
        );
        let mut other_port = place("support", "h", "help", "INBOX");
        other_port.port = 143;
        assert_ne!(other_port.state_key(), key("support", "h", "help", "INBOX"));
    }

    #[test]
    fn a_mark_round_trips_as_json() {
        let value = serde_json::to_value(mark(40)).unwrap();
        assert_eq!(value, json!({ "uid_validity": VALIDITY, "uid": 40 }));
        assert_eq!(serde_json::from_value::<Mark>(value).unwrap(), mark(40));
    }
}
