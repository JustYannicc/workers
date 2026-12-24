//! The listener for a server without `IDLE`, against the IMAP stand-in: it
//! announces new mail on the interval, asks the server nothing while nothing
//! observes, passes over the mail of that time and no other, and resumes after
//! a dropped connection.

#[path = "common/imap.rs"]
mod imap;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use email::events::Event;
use email::events::dispatcher::{Delivery, EventDispatcher};
use email::provider::imap::connection::has_idle;
use email::provider::imap::idle::Feed;
use email::provider::imap::lost_fetches::LostFetches;
use email::provider::imap::poll::{self, Seen};
use email::provider::imap::resume::{Mark, MarkStore, Place, Stored};
use imap::{Mail, Server};

const INTERVAL_MS: u64 = 60_000;

/// The engine as the listener sees it, and its mark store.
#[derive(Default)]
struct World {
    observed: AtomicBool,
    /// The engine reports an observer only once somebody waits for it.
    reported_late: AtomicBool,
    /// The observer takes one event and is gone.
    takes_one: AtomicBool,
    announced: Mutex<Vec<u32>>,
    mark: Mutex<Option<Mark>>,
    interval_ms: AtomicU64,
}

#[async_trait]
impl EventDispatcher for World {
    fn observed(&self) -> bool {
        self.observed.load(Ordering::SeqCst)
    }
    async fn observers_known(&self) {
        if self.reported_late.load(Ordering::SeqCst) {
            self.observed.store(true, Ordering::SeqCst);
        }
    }
    async fn dispatch(&self, event: Event) -> Delivery {
        if !self.observed() {
            return Delivery::Unobserved;
        }
        self.announced.lock().unwrap().push(event.uid);
        if self.takes_one.load(Ordering::SeqCst) {
            self.observe(false);
        }
        Delivery::Sent
    }
}

#[async_trait]
impl MarkStore for World {
    async fn load(&self, _place: &Place, _uid_validity: u32) -> Stored {
        self.mark
            .lock()
            .unwrap()
            .map_or(Stored::Nothing, Stored::Mark)
    }
    async fn save(&self, _place: &Place, mark: Mark) {
        *self.mark.lock().unwrap() = Some(mark);
    }
}

impl World {
    fn new(observed: bool) -> Arc<Self> {
        Arc::new(Self {
            observed: AtomicBool::new(observed),
            interval_ms: AtomicU64::new(INTERVAL_MS),
            ..Self::default()
        })
    }
    fn observe(&self, observed: bool) {
        self.observed.store(observed, Ordering::SeqCst);
    }
    fn announced(&self) -> Vec<u32> {
        self.announced.lock().unwrap().clone()
    }
}

fn mail(uid: u32) -> Mail {
    Mail::new(uid, "sender@example.com", "Ticket", &[])
}

/// Connects anew whenever the listener's session ends, as its supervisor does.
fn listen(server: &Server, world: &Arc<World>) -> tokio::task::JoinHandle<()> {
    let (server, world) = (server.clone(), world.clone());
    tokio::spawn(async move {
        let mut seen = Seen::default();
        loop {
            let (client, stream) = tokio::io::duplex(64 * 1024);
            let serving = server.clone();
            tokio::spawn(async move { serving.serve(stream).await });
            if let Ok(session) = async_imap::Client::new(client).login("user", "pass").await {
                let feed = Feed {
                    dispatcher: world.clone(),
                    marks: world.clone(),
                    place: Place {
                        account: "support".into(),
                        host: "imap.example.com".into(),
                        port: 993,
                        login: "help".into(),
                        folder: "INBOX".into(),
                    },
                    max_catch_up: Arc::new(AtomicUsize::new(100)),
                    lost_fetches: Arc::new(LostFetches::default()),
                };
                let _ = poll::run(session, feed, &world.interval_ms, &mut seen).await;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

/// Lets `ms` of the paused clock pass.
async fn pass(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(start_paused = true)]
async fn new_mail_is_announced_on_the_interval_while_observed() {
    let (server, world) = (Server::new(false), World::new(true));
    server.deliver(mail(1));
    let listener = listen(&server, &world);
    pass(5_000).await;
    assert!(world.announced().is_empty(), "mail from before is not news");

    server.deliver(mail(2));
    server.deliver(mail(3));
    pass(INTERVAL_MS / 2).await;
    assert!(world.announced().is_empty(), "not before the interval");
    pass(INTERVAL_MS).await;
    assert_eq!(world.announced(), vec![2, 3]);
    pass(3 * INTERVAL_MS).await;
    assert_eq!(world.announced(), vec![2, 3], "once each");
    assert_eq!(server.asked("IDLE"), 0);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn nothing_is_asked_while_nothing_observes_and_that_mail_is_passed_over() {
    let (server, world) = (Server::new(false), World::new(false));
    let listener = listen(&server, &world);
    pass(5_000).await;
    let asked = server.asked("");
    server.deliver(mail(1));
    pass(10 * INTERVAL_MS).await;
    assert_eq!(server.asked(""), asked, "the server is left alone");

    world.observe(true);
    pass(5_000).await;
    assert!(world.announced().is_empty(), "nothing is replayed");
    server.deliver(mail(2));
    pass(INTERVAL_MS + 5_000).await;
    assert_eq!(world.announced(), vec![2]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_ends_while_nothing_observes_replays_nothing() {
    let (server, world) = (Server::new(false), World::new(false));
    let listener = listen(&server, &world);
    pass(5_000).await;
    server.deliver(mail(1));
    server.folder().down = true;
    world.observe(true);
    pass(5_000).await;
    server.folder().down = false;
    pass(5_000).await;
    assert!(world.announced().is_empty(), "{:?}", world.announced());
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn mail_that_arrives_while_the_server_is_down_is_announced_after() {
    let (server, world) = (Server::new(false), World::new(true));
    let listener = listen(&server, &world);
    pass(5_000).await;
    server.folder().down = true;
    server.deliver(mail(1));
    pass(2 * INTERVAL_MS).await;
    assert!(world.announced().is_empty());
    server.folder().down = false;
    pass(INTERVAL_MS).await;
    assert_eq!(world.announced(), vec![1]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_ends_at_any_command_replays_and_loses_nothing() {
    for ends_at in 1..=8 {
        let (server, world) = (Server::new(false), World::new(false));
        let listener = listen(&server, &world);
        pass(5_000).await;
        server.deliver(mail(1));
        server.folder().ends_at = Some(ends_at);
        world.observe(true);
        pass(INTERVAL_MS / 2).await;
        server.deliver(mail(2));
        pass(3 * INTERVAL_MS).await;
        assert_eq!(world.announced(), vec![2], "ended at command {ends_at}");
        assert_eq!(server.folder().ends_at, None, "it did end");
        listener.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_start_catches_up_before_the_engine_has_reported_the_observers() {
    let (server, world) = (Server::new(false), World::new(false));
    *world.mark.lock().unwrap() = Some(Mark {
        uid_validity: 7,
        uid: 1,
    });
    world.reported_late.store(true, Ordering::SeqCst);
    server.deliver(mail(1));
    server.deliver(mail(2));
    let listener = listen(&server, &world);
    pass(5_000).await;
    assert_eq!(world.announced(), vec![2]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn mail_from_before_the_observer_left_is_announced_when_one_is_back() {
    // `0`: the connection never ends.
    for ends_at in 0..=8 {
        let (server, world) = (Server::new(false), World::new(true));
        let listener = listen(&server, &world);
        pass(5_000).await;
        server.deliver(mail(1));
        pass(10_000).await;
        server.folder().ends_at = (ends_at > 0).then_some(ends_at);
        world.observe(false);
        pass(5_000).await;
        server.deliver(mail(2));
        pass(INTERVAL_MS).await;
        assert!(world.announced().is_empty(), "nobody is there");

        world.observe(true);
        pass(5_000).await;
        assert_eq!(world.announced(), vec![1], "ended at command {ends_at}");
        server.deliver(mail(3));
        pass(INTERVAL_MS + 5_000).await;
        assert_eq!(world.announced(), vec![1, 3], "ended at command {ends_at}");
        assert_eq!(server.folder().ends_at, None, "it did end");
        listener.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn an_observer_that_takes_one_mail_of_a_look_gets_the_others_later() {
    let (server, world) = (Server::new(false), World::new(true));
    world.takes_one.store(true, Ordering::SeqCst);
    let listener = listen(&server, &world);
    pass(5_000).await;
    for uid in 1..=3 {
        server.deliver(mail(uid));
    }
    pass(INTERVAL_MS + 5_000).await;
    assert_eq!(world.announced(), vec![1]);
    server.deliver(mail(4));
    pass(INTERVAL_MS).await;

    world.observe(true);
    pass(5_000).await;
    assert_eq!(world.announced(), vec![1, 2]);
    server.deliver(mail(5));
    pass(INTERVAL_MS).await;
    world.observe(true);
    pass(5_000).await;
    assert_eq!(world.announced(), vec![1, 2, 3]);

    // The mail of both times in between is passed over.
    world.takes_one.store(false, Ordering::SeqCst);
    world.observe(true);
    pass(5_000).await;
    assert_eq!(world.announced(), vec![1, 2, 3]);
    server.deliver(mail(6));
    pass(INTERVAL_MS + 5_000).await;
    assert_eq!(world.announced(), vec![1, 2, 3, 6]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn a_reconnect_that_ends_at_select_replays_nothing() {
    let (server, world) = (Server::new(false), World::new(false));
    let listener = listen(&server, &world);
    pass(5_000).await;
    server.deliver(mail(1));
    // The silent connection is gone; the next one ends after its login.
    server.folder().ends_at = Some(1);
    server.folder().then_ends_at = Some(2);
    world.observe(true);
    pass(INTERVAL_MS / 2).await;
    assert_eq!(server.folder().ends_at, None, "both did end");
    assert!(world.announced().is_empty(), "{:?}", world.announced());
    server.deliver(mail(2));
    pass(INTERVAL_MS + 5_000).await;
    assert_eq!(world.announced(), vec![2]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn a_shorter_interval_applies_to_the_wait_that_runs() {
    let (server, world) = (Server::new(false), World::new(true));
    let listener = listen(&server, &world);
    pass(5_000).await;
    server.deliver(mail(1));
    world.interval_ms.store(10_000, Ordering::SeqCst);
    pass(10_000).await;
    assert_eq!(world.announced(), vec![1]);
    listener.abort();
}

#[tokio::test]
async fn a_connection_that_ends_at_capability_is_not_a_server_without_idle() {
    let asked = |server: Server| async move {
        let (client, stream) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move { server.serve(stream).await });
        let client = async_imap::Client::new(client);
        let Ok(mut session) = client.login("user", "pass").await else {
            panic!("no login");
        };
        has_idle(&mut session, Duration::from_secs(5)).await
    };
    assert!(asked(Server::new(true)).await.unwrap());
    assert!(!asked(Server::new(false)).await.unwrap());
    let ending = Server::new(false);
    // The login is the first command.
    ending.folder().ends_at = Some(2);
    let error = asked(ending).await.unwrap_err().to_string();
    assert!(error.contains("E614"), "{error}");
}
