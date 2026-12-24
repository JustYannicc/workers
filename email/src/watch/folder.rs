//! Reads a folder for its watches: which of the messages that arrived since
//! each one's position it looks for.

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use dashmap::DashMap;
use iii_sdk::errors::Error;
use lettre::message::Mailbox;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

use super::event::{Kind, WatchedMail};
use super::mail::{self, Origin};
use super::record::{Found, Position, Target};
use crate::config::{AccountConfig, Limits};
use crate::configuration::ConfigCell;
use crate::provider::imap::lost_fetches::LostFetches;
use crate::provider::imap::{ImapPool, fetch, idle, resume};

/// Newest UIDs a reply's watch starts with: a delivery report comes within
/// seconds of the mail, often before anybody watches for the reply.
const LOOK_BACK: u32 = 20;
/// Most messages a reply's watch starts with. Fewer than [`MAX_PER_LOOK`]: it
/// starts with all of them in one look.
const MAX_START: usize = 100;
/// Most messages one look reads; the next one reads on.
const MAX_PER_LOOK: usize = 200;
/// Longest one try may wait for the session, and then read.
const LOOK_TIMEOUT: Duration = Duration::from_secs(120);
/// A pooled session may have died since it was used last.
const TRIES: usize = 2;

/// An account's folder.
pub type Place = (String, String);

/// What one look has to find out for one watch.
#[derive(Debug, Clone)]
pub struct Ask {
    pub watch_id: String,
    pub target: Target,
    pub read: Option<Position>,
}

/// Why a folder could not be read, in this worker's error codes.
#[derive(Debug, Clone)]
pub struct Failure {
    pub code: String,
    pub message: String,
}

/// The IMAP server, or a stand-in in tests.
#[async_trait]
pub trait Folders: Send + Sync {
    /// What was found, by watch, and what ended the look early, if anything.
    async fn look(&self, place: &Place, asks: &[Ask]) -> (Vec<(String, Found)>, Option<Failure>);
    async fn limits(&self) -> Limits;
}

/// The configured accounts, over the sessions that `email::list` uses too.
pub struct ImapFolders {
    pool: Arc<ImapPool>,
    cell: ConfigCell,
    lost: DashMap<Place, Arc<LostFetches>>,
}

impl ImapFolders {
    pub fn new(pool: Arc<ImapPool>, cell: ConfigCell) -> Self {
        Self {
            pool,
            cell,
            lost: DashMap::new(),
        }
    }
}

#[async_trait]
impl Folders for ImapFolders {
    async fn look(&self, place: &Place, asks: &[Ask]) -> (Vec<(String, Found)>, Option<Failure>) {
        let (account, folder) = place;
        let own = match self.cell.read().await.accounts.get(account) {
            Some(account) => own_addresses(account),
            None => Vec::new(),
        };
        let lost = self.lost.entry(place.clone()).or_default().clone();
        let mut failure = None;
        for _ in 0..TRIES {
            // Another call may hold the session on a dead connection.
            let acquired =
                tokio::time::timeout(LOOK_TIMEOUT, self.pool.acquire(account, folder)).await;
            let mut session = match acquired {
                Ok(Ok(session)) => session,
                Ok(Err(error)) => return (Vec::new(), Some(failure_of(&error))),
                Err(_) => {
                    let failure = Failure {
                        code: "E614".into(),
                        message: "no imap session became free in time".into(),
                    };
                    return (Vec::new(), Some(failure));
                }
            };
            let reading = read(session.session(), place, &own, asks, &lost);
            let (found, ended) = tokio::time::timeout(LOOK_TIMEOUT, reading)
                .await
                .unwrap_or_else(|_| {
                    (
                        Vec::new(),
                        Err(anyhow!("the server did not answer in time")),
                    )
                });
            failure = ended.err().map(|error| Failure {
                code: "E619".into(),
                message: error.to_string(),
            });
            if failure.is_none() {
                return (found, None);
            }
            session.poison();
            if !found.is_empty() {
                return (found, failure);
            }
        }
        (Vec::new(), failure)
    }

    async fn limits(&self) -> Limits {
        self.cell.read().await.limits.clone()
    }
}

/// `{ code, message }` of an error this worker made.
fn failure_of(error: &Error) -> Failure {
    let body = match error {
        Error::Handler(body) => serde_json::from_str::<Value>(body).unwrap_or_default(),
        _ => Value::Null,
    };
    let field = |name: &str| body[name].as_str().map(str::to_string);
    Failure {
        code: field("code").unwrap_or_else(|| "E614".into()),
        message: field("message").unwrap_or_else(|| error.to_string()),
    }
}

/// The address in `Name <address>` or `address`, in lower case.
pub fn address(text: &str) -> Option<String> {
    let mailbox: Mailbox = text.trim().parse().ok()?;
    Some(mailbox.email.to_string().to_lowercase())
}

/// The addresses the account sends from.
fn own_addresses(account: &AccountConfig) -> Vec<String> {
    let imap = account
        .imap
        .as_ref()
        .and_then(|imap| imap.username.as_ref());
    let smtp = account
        .smtp
        .as_ref()
        .and_then(|smtp| smtp.username.as_ref());
    [Some(&account.from), imap, smtp]
        .into_iter()
        .flatten()
        .filter_map(|text| address(text))
        .collect()
}

/// Reads the folder for `asks`: a watch that has not read it yet starts at its
/// newest message, the others read on. Mail from one of `own` addresses is
/// nobody's news. What was found before an error counts. A message that ended
/// three looks in a row is passed over.
pub async fn read<T>(
    session: &mut async_imap::Session<T>,
    place: &Place,
    own: &[String],
    asks: &[Ask],
    lost: &LostFetches,
) -> (Vec<(String, Found)>, Result<()>)
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut found = Vec::new();
    let ended = read_into(session, place, own, asks, lost, &mut found).await;
    if ended.is_ok() {
        lost.fetched();
    }
    (found, ended)
}

async fn read_into<T>(
    session: &mut async_imap::Session<T>,
    place: &Place,
    own: &[String],
    asks: &[Ask],
    lost: &LostFetches,
    found: &mut Vec<(String, Found)>,
) -> Result<()>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let newest = idle::newest(session, &place.1).await?;
    let mut uids = BTreeSet::new();
    // Where each watch reads on from; one that starts reads only the messages
    // in its `start`.
    let mut from = Vec::new();
    for ask in asks {
        // UIDs only grow: a position above the newest is another mailbox's.
        let same =
            |read: &Position| read.uid_validity == newest.uid_validity && read.uid <= newest.uid;
        let read_on = ask.read.filter(same).map(|read| read.uid);
        let mut start = Vec::new();
        if read_on.is_none()
            && let Target::Reply(id) = &ask.target
        {
            start = already_there(session, id, newest.uid).await?;
            uids.extend(&start);
        }
        from.push((read_on, start));
    }
    let lowest = from.iter().filter_map(|(read_on, _)| *read_on).min();
    if let Some(lowest) = lowest.filter(|lowest| *lowest < newest.uid) {
        let above = fetch::uids_above(session, lowest).await?;
        uids.extend(above.into_iter().filter(|uid| *uid <= newest.uid));
    }

    // `lost` tells messages apart by the listeners' kind of place.
    let lost_place = resume::Place {
        account: place.0.clone(),
        host: String::new(),
        port: 0,
        login: String::new(),
        folder: place.1.clone(),
    };
    let mut news: Vec<Vec<WatchedMail>> = vec![Vec::new(); asks.len()];
    let mut read_to = None;
    let mut ended = Ok(());
    let all = uids.len() <= MAX_PER_LOOK;
    for uid in uids.into_iter().take(MAX_PER_LOOK) {
        if lost.given_up(&lost_place, newest.uid_validity, uid) {
            tracing::warn!(account = %place.0, folder = %place.1, uid, "a message could not be read; the watches pass over it");
            read_to = Some(uid);
            continue;
        }
        let wanted: Vec<usize> = (0..from.len())
            .filter(|at| match &from[*at] {
                (Some(read_on), _) => uid > *read_on,
                (None, start) => start.contains(&uid),
            })
            .collect();
        let targets: Vec<&Target> = wanted.iter().map(|at| &asks[*at].target).collect();
        match kinds(session, uid, own, &targets).await {
            Ok(kinds) => {
                for (at, kind) in wanted.into_iter().zip(kinds) {
                    news[at].extend(kind.map(|kind| WatchedMail { uid, kind }));
                }
                read_to = Some(uid);
            }
            Err(error) => {
                lost.lost(&lost_place, newest.uid_validity, uid);
                ended = Err(error);
                break;
            }
        }
    }
    for ((ask, (read_on, start)), news) in asks.iter().zip(from).zip(news) {
        // One that starts with nothing to read is at the newest already.
        let started = read_on.is_none() && start.is_empty();
        let uid = if started || (ended.is_ok() && all) {
            newest.uid
        } else if let (Some(read_on), Some(read_to)) = (read_on, read_to) {
            read_on.max(read_to)
        } else {
            // Nothing read for it, or it starts over at the next look.
            continue;
        };
        let read = Position {
            uid_validity: newest.uid_validity,
            uid,
        };
        found.push((ask.watch_id.clone(), Found { read, news }));
    }
    ended
}

/// The messages up to `newest` that may already answer the mail `id`: the ones
/// that name it, and the newest few.
async fn already_there<T>(
    session: &mut async_imap::Session<T>,
    id: &str,
    newest: u32,
) -> Result<Vec<u32>>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    if newest == 0 {
        // Some servers refuse a search of an empty folder.
        return Ok(Vec::new());
    }
    let query = format!("OR HEADER References \"{id}\" HEADER In-Reply-To \"{id}\"");
    let mut uids: BTreeSet<u32> = session
        .uid_search(&query)
        .await
        .map_err(|_| anyhow!("the search for replies failed"))?
        .into_iter()
        .collect();
    uids.extend(fetch::uids_above(session, newest.saturating_sub(LOOK_BACK)).await?);
    uids.retain(|uid| *uid <= newest);
    let older = uids.len().saturating_sub(MAX_START);
    Ok(uids.into_iter().skip(older).collect())
}

/// What the message `uid` is to each of `targets`.
async fn kinds<T>(
    session: &mut async_imap::Session<T>,
    uid: u32,
    own: &[String],
    targets: &[&Target],
) -> Result<Vec<Option<Kind>>>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let nothing = vec![None; targets.len()];
    if targets.is_empty() {
        return Ok(nothing);
    }
    let Some(headers) = mail::headers(session, uid).await? else {
        // Gone since the search, or the server refused, which its answer does
        // not say.
        return match session.uid_search(format!("UID {uid}")).await {
            Ok(there) if !there.contains(&uid) => Ok(nothing),
            _ => Err(anyhow!("the server sent no headers for uid {uid}")),
        };
    };
    if own.contains(&headers.from) {
        return Ok(nothing);
    }
    let mut kinds: Vec<Option<Kind>> = targets.iter().map(|to| to.matches(&headers)).collect();
    let replies = targets.iter().any(|to| matches!(to, Target::Reply(_)));
    if headers.origin == Origin::Bounce && replies {
        // Many reports name the mail they are about only in their text.
        let report = mail::report(session, uid).await?;
        for (kind, target) in kinds.iter_mut().zip(targets) {
            if let Target::Reply(id) = target
                && report.contains(&format!("<{id}>"))
            {
                *kind = Some(Kind::Bounce);
            }
        }
    }
    Ok(kinds)
}
