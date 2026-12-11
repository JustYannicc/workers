//! The IDLE listener against a scripted IMAP server over an in-memory stream:
//! on start it announces what arrived above the stored mark (oldest first,
//! capped), saves the mark after each event's call, retries a store that
//! does not answer, starts from `UIDNEXT - 1` when the mark is missing,
//! unreadable or its `UIDVALIDITY` is stale, picks up
//! mail that lands while it is busy before it idles, keeps mail nobody
//! receives for the next push, and keeps announcing live `EXISTS` pushes
//! afterwards.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use email::events::Event;
use email::events::dispatcher::{Delivery, EventDispatcher};
use email::provider::imap::idle::{self, Feed};
use email::provider::imap::resume::{Mark, MarkStore, Stored};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::{mpsc, watch};

const VALIDITY: u32 = 7;

/// What the listener did, in order: each `email::on-new-mail` call and each
/// mark it saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Call(u32),
    Save(u32),
}

type Journal = Arc<Mutex<Vec<Step>>>;

/// The engine as the listener sees it: a call goes out while something
/// observes `email::on-new-mail`, and nothing happens while nothing does.
struct Announced {
    journal: Journal,
    observed: Arc<AtomicBool>,
    added: watch::Sender<u64>,
    /// A UID whose call fails.
    fails: Option<u32>,
}

#[async_trait]
impl EventDispatcher for Announced {
    async fn dispatch(&self, event: Event) -> Delivery {
        if !self.observed.load(Ordering::SeqCst) {
            return Delivery::Unobserved;
        }
        if self.fails == Some(event.uid) {
            return Delivery::Failed;
        }
        self.journal.lock().unwrap().push(Step::Call(event.uid));
        Delivery::Sent
    }

    fn observers_added(&self) -> Option<watch::Receiver<u64>> {
        Some(self.added.subscribe())
    }
}

/// An in-memory store: answers `stored` until the first save, then the last
/// mark saved.
struct Marks {
    stored: Mutex<Stored>,
    /// How many loads answer `Unreadable` before the store answers.
    unreadable_first: usize,
    /// What `remember` kept: answered instead of `Unreadable`.
    remembered: Mutex<Option<Mark>>,
    loads: AtomicUsize,
    journal: Journal,
}

impl Marks {
    fn new(stored: Stored) -> Self {
        Self {
            stored: Mutex::new(stored),
            unreadable_first: 0,
            remembered: Mutex::new(None),
            loads: AtomicUsize::new(0),
            journal: Journal::default(),
        }
    }
}

#[async_trait]
impl MarkStore for Marks {
    async fn load(&self, account: &str, folder: &str) -> Stored {
        assert_eq!((account, folder), ("support", "INBOX"));
        if self.loads.fetch_add(1, Ordering::SeqCst) < self.unreadable_first {
            return match *self.remembered.lock().unwrap() {
                Some(mark) => Stored::Mark(mark),
                None => Stored::Unreadable,
            };
        }
        *self.stored.lock().unwrap()
    }
    async fn save(&self, _account: &str, _folder: &str, mark: Mark) {
        assert_eq!(mark.uid_validity, VALIDITY, "{mark:?}");
        *self.stored.lock().unwrap() = Stored::Mark(mark);
        self.journal.lock().unwrap().push(Step::Save(mark.uid));
    }
    // As the state store does: answered by later loads while the store
    // cannot be read.
    async fn remember(&self, _account: &str, _folder: &str, mark: Mark) {
        *self.remembered.lock().unwrap() = Some(mark);
    }
}

/// The folder a scripted server holds.
struct Folder {
    uids: Vec<u32>,
    /// Whether `SELECT` reports `UIDNEXT` (RFC 3501 says it must).
    uid_next: bool,
    /// While fetching the first UID, a message with the second lands and the
    /// server reports it as an untagged `EXISTS`, outside IDLE.
    lands_during_fetch: Option<(u32, u32)>,
    /// A UID whose fetch the server answers by closing the connection.
    close_on_fetch: Option<u32>,
}

impl Folder {
    fn new(uids: Vec<u32>) -> Self {
        Self {
            uids,
            uid_next: true,
            lands_during_fetch: None,
            close_on_fetch: None,
        }
    }
}

/// A one-folder IMAP server: answers LOGIN, SELECT, UID SEARCH, UID FETCH and
/// IDLE, reports each IDLE it enters on `idling`, and appends a message and
/// pushes `EXISTS` for every UID sent on `arrive`.
async fn serve(
    stream: DuplexStream,
    folder: Folder,
    idling: mpsc::UnboundedSender<()>,
    mut arrive: watch::Receiver<Option<u32>>,
) {
    let Folder {
        mut uids,
        uid_next,
        mut lands_during_fetch,
        close_on_fetch,
    } = folder;
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let (tag, command) = line.split_once(' ').unwrap();
        let mut out = String::new();
        if command.starts_with("LOGIN") {
            out += &format!("{tag} OK LOGIN completed\r\n");
        } else if command == "NOOP" {
            out += &format!("{tag} OK NOOP completed\r\n");
        } else if command.starts_with("SELECT") {
            out += &format!(
                "* {} EXISTS\r\n* OK [UIDVALIDITY {VALIDITY}] ok\r\n",
                uids.len()
            );
            if uid_next {
                let next = uids.last().copied().unwrap_or(0) + 1;
                out += &format!("* OK [UIDNEXT {next}] ok\r\n");
            }
            out += &format!("{tag} OK [READ-WRITE] SELECT completed\r\n");
        } else if let Some(range) = command.strip_prefix("UID SEARCH UID ") {
            // `*` alone is the highest UID; some servers refuse it on an
            // empty folder.
            if range == "*" && uids.is_empty() {
                write
                    .write_all(format!("{tag} BAD empty mailbox\r\n").as_bytes())
                    .await
                    .unwrap();
                continue;
            }
            let from: u32 = match range {
                "*" => u32::MAX,
                range => range.trim_end_matches(":*").parse().unwrap(),
            };
            // RFC 3501: `n:*` always matches the highest UID.
            let mut hits: Vec<u32> = uids.iter().copied().filter(|u| *u >= from).collect();
            if hits.is_empty()
                && let Some(last) = uids.last()
            {
                hits.push(*last);
            }
            let hits: Vec<String> = hits.iter().map(u32::to_string).collect();
            out += &format!(
                "* SEARCH {}\r\n{tag} OK SEARCH completed\r\n",
                hits.join(" ")
            );
        } else if let Some(rest) = command.strip_prefix("UID FETCH ") {
            let uid: u32 = rest.split(' ').next().unwrap().parse().unwrap();
            if close_on_fetch == Some(uid) {
                return;
            }
            let seq = uids.iter().position(|u| *u == uid).unwrap() + 1;
            if let Some((during, landed)) = lands_during_fetch
                && during == uid
            {
                lands_during_fetch = None;
                uids.push(landed);
                out += &format!("* {} EXISTS\r\n", uids.len());
            }
            let header = format!(
                "Message-ID: <{uid}@mx.example.com>\r\nFrom: sender@example.com\r\nSubject: Ticket #{uid}\r\n\r\n"
            );
            out += &format!(
                "* {seq} FETCH (UID {uid} FLAGS () RFC822.HEADER {{{}}}\r\n{header})\r\n\
                 {tag} OK FETCH completed\r\n",
                header.len()
            );
        } else if command == "IDLE" {
            write.write_all(b"+ idling\r\n").await.unwrap();
            let _ = idling.send(());
            // Wait for a new message to push, or for DONE.
            tokio::select! {
                changed = arrive.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    let uid = arrive.borrow_and_update().unwrap();
                    uids.push(uid);
                    write
                        .write_all(format!("* {} EXISTS\r\n", uids.len()).as_bytes())
                        .await
                        .unwrap();
                    let done = lines.next_line().await.unwrap().unwrap();
                    assert_eq!(done, "DONE");
                }
                done = lines.next_line() => {
                    if !matches!(done, Ok(Some(ref d)) if d == "DONE") {
                        return;
                    }
                }
            }
            out += &format!("{tag} OK IDLE terminated\r\n");
        } else {
            out += &format!("{tag} BAD unexpected command\r\n");
        }
        write.write_all(out.as_bytes()).await.unwrap();
    }
}

struct Run {
    journal: Journal,
    observed: Arc<AtomicBool>,
    added: watch::Sender<u64>,
    marks: Arc<Marks>,
    idling: mpsc::UnboundedReceiver<()>,
    arrive: watch::Sender<Option<u32>>,
    listener: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl Run {
    /// Starts a listener on a folder holding `uids`, with `stored` in its mark
    /// store, and waits until it idles.
    async fn start(folder: Folder, stored: Stored, max_catch_up: usize) -> Self {
        Self::start_with(folder, Arc::new(Marks::new(stored)), max_catch_up).await
    }

    async fn start_with(folder: Folder, marks: Arc<Marks>, max_catch_up: usize) -> Self {
        Self::start_observed(folder, marks, max_catch_up, true).await
    }

    async fn start_observed(
        folder: Folder,
        marks: Arc<Marks>,
        max_catch_up: usize,
        observed: bool,
    ) -> Self {
        let mut run = Self::launch(folder, marks, max_catch_up, observed, None).await;
        tokio::time::timeout(Duration::from_secs(60), run.idling.recv())
            .await
            .expect("the listener idles");
        run
    }

    /// Starts a listener without waiting for it to idle; the call of `fails`
    /// fails.
    async fn launch(
        folder: Folder,
        marks: Arc<Marks>,
        max_catch_up: usize,
        observed: bool,
        fails: Option<u32>,
    ) -> Self {
        let observed = Arc::new(AtomicBool::new(observed));
        let (added, _) = watch::channel(0_u64);
        let (client, server) = tokio::io::duplex(64 * 1024);
        let (idling_tx, idling) = mpsc::unbounded_channel();
        let (arrive, arrive_rx) = watch::channel(None);
        tokio::spawn(serve(server, folder, idling_tx, arrive_rx));

        let session = async_imap::Client::new(client)
            .login("user", "password")
            .await
            .map_err(|(e, _)| e)
            .unwrap();
        let journal = marks.journal.clone();
        let feed = Feed {
            dispatcher: Arc::new(Announced {
                journal: journal.clone(),
                observed: observed.clone(),
                added: added.clone(),
                fails,
            }),
            marks: marks.clone(),
            account: "support".into(),
            folder: "INBOX".into(),
            max_catch_up: Arc::new(AtomicUsize::new(max_catch_up)),
        };
        let listener = tokio::spawn(idle::run(session, feed));
        Self {
            journal,
            observed,
            added,
            marks,
            idling,
            arrive,
            listener,
        }
    }

    fn steps(&self) -> Vec<Step> {
        self.journal.lock().unwrap().clone()
    }

    fn announced(&self) -> Vec<u32> {
        let steps = self.steps();
        steps
            .iter()
            .filter_map(|s| match s {
                Step::Call(uid) => Some(*uid),
                Step::Save(_) => None,
            })
            .collect()
    }

    fn saved(&self) -> Vec<u32> {
        let steps = self.steps();
        steps
            .iter()
            .filter_map(|s| match s {
                Step::Save(uid) => Some(*uid),
                Step::Call(_) => None,
            })
            .collect()
    }

    fn loads(&self) -> usize {
        self.marks.loads.load(Ordering::SeqCst)
    }

    /// Something starts observing: the listener is told and idles again.
    async fn observe(&mut self) {
        self.observed.store(true, Ordering::SeqCst);
        self.added.send_modify(|n| *n += 1);
        tokio::time::timeout(Duration::from_secs(60), self.idling.recv())
            .await
            .expect("the listener idles again");
    }

    /// Delivers `uid` while the listener idles and waits until it idles again.
    async fn arrive(&mut self, uid: u32) {
        self.arrive.send(Some(uid)).unwrap();
        tokio::time::timeout(Duration::from_secs(60), self.idling.recv())
            .await
            .expect("the listener idles again");
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

fn mark(uid_validity: u32, uid: u32) -> Stored {
    Stored::Mark(Mark { uid_validity, uid })
}

#[tokio::test]
async fn resumes_from_the_stored_mark_then_keeps_announcing_live_mail() {
    let mut run = Run::start(
        Folder::new(vec![40, 41, 42, 43, 44, 45]),
        mark(VALIDITY, 41),
        500,
    )
    .await;
    use Step::{Call, Save};
    assert_eq!(
        run.steps(),
        vec![
            Call(42),
            Save(42),
            Call(43),
            Save(43),
            Call(44),
            Save(44),
            Call(45),
            Save(45)
        ],
        "oldest first, each mark saved after its call"
    );

    run.arrive(46).await;
    assert_eq!(run.announced(), vec![42, 43, 44, 45, 46]);
    assert_eq!(run.saved(), vec![42, 43, 44, 45, 46]);
}

#[tokio::test]
async fn a_long_outage_announces_only_the_newest_messages() {
    let run = Run::start(
        Folder::new(vec![40, 41, 42, 43, 44, 45]),
        mark(VALIDITY, 40),
        2,
    )
    .await;
    assert_eq!(run.announced(), vec![44, 45]);
    assert_eq!(
        run.saved(),
        vec![43, 44, 45],
        "skipped ones are passed over first"
    );
}

#[tokio::test]
async fn nothing_to_catch_up_announces_nothing() {
    let run = Run::start(Folder::new(vec![40, 41]), mark(VALIDITY, 41), 500).await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(run.saved(), Vec::<u32>::new());
}

#[tokio::test]
async fn a_changed_uidvalidity_starts_from_uidnext() {
    let mut run = Run::start(Folder::new(vec![40, 41, 42]), mark(VALIDITY + 1, 10), 500).await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(run.saved(), vec![42], "the new UIDVALIDITY is stored");

    run.arrive(43).await;
    assert_eq!(run.announced(), vec![43]);
}

#[tokio::test]
async fn without_a_stored_mark_it_starts_from_uidnext_and_stores_it() {
    let run = Run::start(Folder::new(vec![40, 41, 42]), Stored::Nothing, 500).await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(run.saved(), vec![42]);
}

#[tokio::test]
async fn mail_landing_during_catch_up_is_announced_before_idling() {
    let mut folder = Folder::new(vec![40, 41, 42, 43]);
    folder.lands_during_fetch = Some((42, 44));
    let run = Run::start(folder, mark(VALIDITY, 41), 500).await;
    assert_eq!(run.announced(), vec![42, 43, 44]);
    assert_eq!(run.saved(), vec![42, 43, 44]);
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_store_starts_from_uidnext() {
    let mut run = Run::start(Folder::new(vec![40, 41, 42]), Stored::Unreadable, 500).await;
    assert_eq!(run.loads(), 8, "read again before giving up");
    assert_eq!(run.announced(), Vec::<u32>::new());
    run.arrive(43).await;
    assert_eq!(run.announced(), vec![43]);
    assert_eq!(
        run.saved(),
        vec![43],
        "the primed mark is not written over one state could not return"
    );
}

#[tokio::test]
async fn without_uidnext_it_starts_from_the_highest_uid() {
    let mut folder = Folder::new(vec![40, 41, 42]);
    folder.uid_next = false;
    let mut run = Run::start(folder, Stored::Nothing, 500).await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(run.saved(), vec![42]);
    run.arrive(43).await;
    assert_eq!(run.announced(), vec![43]);
}

#[tokio::test(start_paused = true)]
async fn a_store_that_answers_on_a_retry_is_resumed_from() {
    let mut marks = Marks::new(mark(VALIDITY, 41));
    marks.unreadable_first = 2;
    let run = Run::start_with(Folder::new(vec![40, 41, 42, 43]), Arc::new(marks), 500).await;
    assert_eq!(run.loads(), 3);
    assert_eq!(run.announced(), vec![42, 43]);
    assert_eq!(run.saved(), vec![42, 43]);
}

#[tokio::test]
async fn a_reconnect_resumes_from_what_the_last_session_saved() {
    let marks = Arc::new(Marks::new(mark(VALIDITY, 41)));
    let mut first = Run::start_with(Folder::new(vec![40, 41, 42]), marks.clone(), 500).await;
    first.arrive(43).await;
    drop(first);

    // The folder gained 44 and 45 while the listener was away.
    let second = Run::start_with(Folder::new(vec![40, 41, 42, 43, 44, 45]), marks, 500).await;
    assert_eq!(
        second.announced(),
        vec![42, 43, 44, 45],
        "nothing announced twice"
    );
    assert_eq!(second.saved(), vec![42, 43, 44, 45]);
}

#[tokio::test]
async fn without_uidnext_an_empty_folder_starts_from_zero() {
    let mut folder = Folder::new(vec![]);
    folder.uid_next = false;
    let mut run = Run::start(folder, Stored::Nothing, 500).await;
    assert_eq!(run.saved(), vec![0]);
    run.arrive(1).await;
    assert_eq!(run.announced(), vec![1]);
}

#[tokio::test]
async fn mail_nobody_receives_keeps_the_mark_and_goes_out_with_the_next_push() {
    // As after an engine restart: the listener catches up before any observer
    // is back.
    let mut run = Run::start_observed(
        Folder::new(vec![40, 41, 42, 43]),
        Arc::new(Marks::new(mark(VALIDITY, 41))),
        500,
        false,
    )
    .await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(
        run.saved(),
        Vec::<u32>::new(),
        "the mark is not moved past them"
    );

    run.observed.store(true, Ordering::SeqCst);
    run.arrive(44).await;
    assert_eq!(run.announced(), vec![42, 43, 44]);
    assert_eq!(run.saved(), vec![42, 43, 44]);
}

#[tokio::test]
async fn an_observer_arriving_wakes_the_listener_for_what_it_missed() {
    let mut run = Run::start_observed(
        Folder::new(vec![40, 41, 42]),
        Arc::new(Marks::new(mark(VALIDITY, 40))),
        500,
        false,
    )
    .await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    run.observe().await;
    assert_eq!(run.announced(), vec![41, 42], "no push needed");
}

#[tokio::test]
async fn a_backlog_kept_while_nobody_observes_is_capped_too() {
    // Nothing to cap at the start; the backlog builds while the listener runs.
    let mut run = Run::start_observed(
        Folder::new(vec![40, 41]),
        Arc::new(Marks::new(mark(VALIDITY, 40))),
        2,
        false,
    )
    .await;
    for uid in [42, 43, 44, 45] {
        run.arrive(uid).await;
    }
    assert_eq!(run.announced(), Vec::<u32>::new());
    run.observe().await;
    assert_eq!(run.announced(), vec![44, 45], "the newest, as at a start");
    assert_eq!(
        run.saved(),
        vec![41, 42, 43, 44, 45],
        "while it waits, the backlog is kept to its newest two"
    );
}

#[tokio::test]
async fn live_mail_is_never_capped() {
    // `0` turns catch-up off, not the event.
    let mut run = Run::start(Folder::new(vec![40, 41]), mark(VALIDITY, 41), 0).await;
    run.arrive(42).await;
    run.arrive(43).await;
    assert_eq!(run.announced(), vec![42, 43]);
}

#[tokio::test]
async fn a_connection_gone_mid_catch_up_ends_the_listener_to_reconnect() {
    let folder = Folder {
        close_on_fetch: Some(42),
        ..Folder::new(vec![40, 41, 42, 43])
    };
    let run = Run::launch(
        folder,
        Arc::new(Marks::new(mark(VALIDITY, 41))),
        500,
        true,
        None,
    )
    .await;
    let listener = tokio::time::timeout(Duration::from_secs(60), async move {
        let mut run = run;
        (&mut run.listener).await.unwrap()
    })
    .await
    .expect("the listener ends");
    assert!(listener.is_err(), "the supervisor reconnects on an error");
}

#[tokio::test]
async fn a_call_that_fails_is_passed_over() {
    let mut run = Run::launch(
        Folder::new(vec![40, 41, 42, 43]),
        Arc::new(Marks::new(mark(VALIDITY, 41))),
        500,
        true,
        Some(42),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(60), run.idling.recv())
        .await
        .expect("the listener idles");
    assert_eq!(run.announced(), vec![43]);
    assert_eq!(run.saved(), vec![42, 43], "the mark moves past it");
}

#[tokio::test(start_paused = true)]
async fn after_the_hold_mail_nobody_observes_is_passed_over() {
    let mut run = Run::start_observed(
        Folder::new(vec![40, 41]),
        Arc::new(Marks::new(mark(VALIDITY, 40))),
        500,
        false,
    )
    .await;
    assert_eq!(run.saved(), Vec::<u32>::new(), "held after the start");
    tokio::time::advance(Duration::from_secs(61)).await;
    run.arrive(42).await;
    assert_eq!(run.announced(), Vec::<u32>::new());
    assert_eq!(
        run.saved(),
        vec![41, 42],
        "passed over, as live mail always was"
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_kept_in_memory_while_state_is_down_is_resumed_from() {
    let marks = Arc::new(Marks {
        unreadable_first: usize::MAX,
        ..Marks::new(Stored::Unreadable)
    });
    let first = Run::start_with(Folder::new(vec![40, 41, 42]), marks.clone(), 500).await;
    assert_eq!(
        first.saved(),
        Vec::<u32>::new(),
        "nothing written to the store"
    );
    drop(first);

    // A reconnect while the store is still down: 43 and 44 arrived meanwhile.
    let second = Run::start_with(Folder::new(vec![40, 41, 42, 43, 44]), marks, 500).await;
    assert_eq!(second.announced(), vec![43, 44]);
}

#[tokio::test]
async fn an_idle_the_server_ends_ends_the_listener_to_reconnect() {
    let mut run = Run::start(Folder::new(vec![40, 41]), mark(VALIDITY, 41), 500).await;
    // The server goes away while the listener idles.
    let (gone, _) = watch::channel(None);
    drop(std::mem::replace(&mut run.arrive, gone));
    let ended = tokio::time::timeout(Duration::from_secs(60), &mut run.listener)
        .await
        .expect("the listener ends")
        .unwrap();
    assert!(ended.is_err(), "the supervisor reconnects on an error");
}

#[tokio::test(start_paused = true)]
async fn a_held_backlog_is_passed_over_when_the_hold_ends_without_a_push() {
    let mut run = Run::start_observed(
        Folder::new(vec![40, 41, 42]),
        Arc::new(Marks::new(mark(VALIDITY, 40))),
        500,
        false,
    )
    .await;
    assert_eq!(run.saved(), Vec::<u32>::new(), "held");
    // No push: the hold ends on its own and the listener idles again.
    tokio::time::timeout(Duration::from_secs(120), run.idling.recv())
        .await
        .expect("the listener wakes when the hold ends");
    assert_eq!(run.saved(), vec![41, 42], "passed over");
    // A late observer is not handed the stale backlog: only new mail.
    run.observed.store(true, Ordering::SeqCst);
    run.added.send_modify(|n| *n += 1);
    run.arrive(43).await;
    assert_eq!(run.announced(), vec![43]);
}
