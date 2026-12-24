//! The listener for a server without `IDLE`, against the IMAP stand-in: it
//! announces new mail on the interval, asks the server nothing while nothing
//! observes, passes over the mail of that time, and resumes after a dropped
//! connection.

#[path = "common/imap.rs"]
mod imap;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use email::events::Event;
use email::events::dispatcher::{Delivery, EventDispatcher};
use email::provider::imap::idle::Feed;
use email::provider::imap::lost_fetches::LostFetches;
use email::provider::imap::poll;
use email::provider::imap::resume::{Mark, MarkStore, Place, Stored};
use imap::{Mail, Server};

const INTERVAL_MS: u64 = 60_000;

/// The engine as the listener sees it, and its mark store.
#[derive(Default)]
struct World {
    observed: AtomicBool,
    announced: Mutex<Vec<u32>>,
    mark: Mutex<Option<Mark>>,
}

#[async_trait]
impl EventDispatcher for World {
    fn observed(&self) -> bool {
        self.observed.load(Ordering::SeqCst)
    }
    async fn dispatch(&self, event: Event) -> Delivery {
        if !self.observed() {
            return Delivery::Unobserved;
        }
        self.announced.lock().unwrap().push(event.uid);
        Delivery::Sent
    }
}

#[async_trait]
impl MarkStore for World {
    async fn load(&self, _place: &Place) -> Stored {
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
        let mut skipping = false;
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
                let interval = AtomicU64::new(INTERVAL_MS);
                let _ = poll::run(session, feed, &interval, &mut skipping).await;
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
    let (server, world) = (Server::new(false), Arc::new(World::default()));
    world.observed.store(true, Ordering::SeqCst);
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
    let (server, world) = (Server::new(false), Arc::new(World::default()));
    let listener = listen(&server, &world);
    pass(5_000).await;
    let asked = server.asked("");
    server.deliver(mail(1));
    pass(10 * INTERVAL_MS).await;
    assert_eq!(server.asked(""), asked, "the server is left alone");

    world.observed.store(true, Ordering::SeqCst);
    pass(5_000).await;
    assert!(world.announced().is_empty(), "nothing is replayed");
    server.deliver(mail(2));
    pass(INTERVAL_MS + 5_000).await;
    assert_eq!(world.announced(), vec![2]);
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_ends_while_nothing_observes_replays_nothing() {
    let (server, world) = (Server::new(false), Arc::new(World::default()));
    let listener = listen(&server, &world);
    pass(5_000).await;
    server.deliver(mail(1));
    server.folder().down = true;
    world.observed.store(true, Ordering::SeqCst);
    pass(5_000).await;
    server.folder().down = false;
    pass(5_000).await;
    assert!(world.announced().is_empty(), "{:?}", world.announced());
    listener.abort();
}

#[tokio::test(start_paused = true)]
async fn mail_that_arrives_while_the_server_is_down_is_announced_after() {
    let (server, world) = (Server::new(false), Arc::new(World::default()));
    world.observed.store(true, Ordering::SeqCst);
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
