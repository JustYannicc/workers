//! The address on 127.0.0.1 that a chat's agent gets instead of a key.
//!
//! One listener for the worker, one path for each chat. Every program on this
//! computer can reach it, so for each connection the system is asked which
//! process has the other end, before a byte is passed on. Only the chat's own
//! agent is let in, and the chat's key is added to what it sends to
//! `mcp-server`'s endpoint. The path only says which chat is meant: it is no
//! secret, and opens nothing for another process.

mod listen;
mod pass;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::net::Ipv4Addr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use iii_connection_owner::{Answer, Connection, Process, is_owned_by_one_of};
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tracing::instrument::WithSubscriber;

pub use self::listen::{LISTEN_FD, Listen};
use crate::ChatTools;

/// Where the door is used. It works on macOS too, and is off there.
const ON: [&str; 1] = ["linux"];
pub const OFF: &str = "iii's functions as tools (chat_tools) work on Linux only: here iii doesn't check which program a connection comes from, so they stay off";

/// The sentence for the log where the door is not used.
pub fn supported() -> Result<(), &'static str> {
    supported_on(std::env::consts::OS)
}

fn supported_on(system: &str) -> Result<(), &'static str> {
    if ON.contains(&system) {
        Ok(())
    } else {
        Err(OFF)
    }
}

/// Connections at once. More are closed unheard: a program that opens them
/// without end must not use up the worker's files.
const CONNECTIONS: usize = 256;
/// Processes are looked through for this many connections at once.
const LOOKS: usize = 8;
/// A connection that sends no request this long after it was made is closed.
const FIRST_REQUEST: Duration = Duration::from_secs(10);
/// How long it may take to say which processes a chat's agent has: one that is
/// just starting connects before its worker knows it.
const EXPECTED_WITHIN: Duration = Duration::from_secs(90);

type Later<T> = Pin<Box<dyn Future<Output = T> + Send>>;
/// Calls a function on the worker's own connection, within
/// [`crate::CALL_TIMEOUT_MS`].
pub type Call = Arc<dyn Fn(&'static str, Value) -> Later<Result<Value, String>> + Send + Sync>;
/// The processes of a chat's agent, asked for each new connection. None: nobody
/// gets in.
pub type Expected = Arc<dyn Fn() -> Later<Vec<Process>> + Send + Sync>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The worker's listener. It serves until the worker ends.
#[derive(Clone)]
pub struct Door(Arc<Inner>);

struct Inner {
    port: u16,
    call: Call,
    chats: Mutex<HashMap<String, Arc<Chat>>>,
    looks: Semaphore,
    /// When a refusal was logged last.
    refused: Mutex<Option<Instant>>,
}

impl Door {
    /// Listens as `listen` says, in the tokio runtime this is called in.
    pub fn open(listen: Listen, call: Call) -> Result<Self, String> {
        let listener = listen.listener()?;
        let failed = |error: std::io::Error| format!("the listener can't be used: {error}");
        listener.set_nonblocking(true).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let listener = TcpListener::from_std(listener).map_err(failed)?;
        let inner = Arc::new(Inner {
            port,
            call,
            chats: Mutex::default(),
            looks: Semaphore::new(LOOKS),
            refused: Mutex::default(),
        });
        tokio::spawn(serve(inner.clone(), listener).with_current_subscriber());
        tracing::info!(port, "listening for the chats' agents");
        Ok(Self(inner))
    }

    pub fn port(&self) -> u16 {
        self.0.port
    }

    /// An address for the chat `session_id`, until the place is dropped: the one
    /// with `id`, which the agent already has, or a new one. Closed until
    /// [`Place::begin`]. `mark`: what each tool call has to carry in its `_meta`,
    /// for an agent that also calls tools because a project's files say so, and
    /// marks those of its model.
    pub fn place(
        &self,
        session_id: &str,
        id: Option<&str>,
        expected: Expected,
        mark: Option<&'static str>,
    ) -> Place {
        let id = id.map_or_else(random_id, str::to_string);
        let chat = Arc::new(Chat {
            session_id: session_id.to_string(),
            expected,
            mark,
            state: Mutex::default(),
            offering: tokio::sync::Mutex::default(),
            leaves_question: AtomicBool::new(false),
            seen: AtomicBool::new(false),
        });
        lock(&self.0.chats).insert(id.clone(), chat.clone());
        Place {
            door: self.0.clone(),
            id,
            chat,
        }
    }
}

fn random_id() -> String {
    let mut bytes = [0u8; 16];
    // Not a secret: without random bytes the time will do.
    if getrandom::fill(&mut bytes).is_err() {
        let now = std::time::SystemTime::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default();
        bytes = now.as_nanos().to_be_bytes();
    }
    crate::hex(&bytes)
}

/// What the door knows of one chat.
struct Chat {
    session_id: String,
    expected: Expected,
    mark: Option<&'static str>,
    state: Mutex<State>,
    /// Held while a key is made, so that two first requests make one.
    offering: tokio::sync::Mutex<()>,
    /// The agent doesn't ask the person about these tools.
    leaves_question: AtomicBool,
    /// Its agent was let in once: that is logged once.
    seen: AtomicBool,
}

#[derive(Default)]
struct State {
    open: bool,
    /// Counts the ends: a key made before the last one is not used.
    ends: u64,
    tools: Option<ChatTools>,
}

/// Why a request of the right agent is not passed on.
#[derive(Debug, PartialEq)]
#[allow(clippy::enum_variant_names)]
enum Closed {
    /// The chat was stopped, or its key refused, and no turn began since.
    NoTurn,
    /// Nobody would ask the person.
    NoGate,
    /// No endpoint, or a harness that takes no key: why, for the log.
    NoTools(String),
}

impl Chat {
    fn begin(&self) {
        lock(&self.state).open = true;
    }

    fn end(&self) {
        let mut state = lock(&self.state);
        state.open = false;
        state.ends += 1;
        state.tools = None;
    }

    /// The chat's key and where to use it. Made when there is none yet.
    async fn tools(&self, call: &Call) -> Result<ChatTools, Closed> {
        let have = || {
            let state = lock(&self.state);
            match (&state.tools, state.open) {
                (_, false) => Err(Closed::NoTurn),
                (Some(tools), true) => Ok(Some(tools.clone())),
                (None, true) => Ok(None),
            }
        };
        let tools = match have()? {
            Some(tools) => tools,
            None => {
                let _offering = self.offering.lock().await;
                match have()? {
                    Some(tools) => tools,
                    None => self.offer(call).await?,
                }
            }
        };
        if self.leaves_question.load(Ordering::SeqCst) && !tools.gated {
            return Err(Closed::NoGate);
        }
        Ok(tools)
    }

    async fn offer(&self, call: &Call) -> Result<ChatTools, Closed> {
        let ends = lock(&self.state).ends;
        let tools = crate::offer(&self.session_id, |function, payload| {
            call(function, payload)
        })
        .await
        .map_err(Closed::NoTools)?;
        {
            let mut state = lock(&self.state);
            if state.open && state.ends == ends {
                state.tools = Some(tools.clone());
                return Ok(tools);
            }
        }
        // Stopped meanwhile. The next key is only made after this.
        let end = crate::revoke(&self.session_id, |function, payload| {
            call(function, payload)
        });
        if let Err(error) = end.await {
            tracing::debug!(session = %self.session_id, %error, "a key that came too late was not ended");
        }
        Err(Closed::NoTurn)
    }

    /// The endpoint takes `tools`' key no more: it is not used again, and no
    /// other one is made before the next turn.
    fn refused_by_endpoint(&self, tools: &ChatTools) {
        let same = lock(&self.state)
            .tools
            .as_ref()
            .map(|now| now.key == tools.key);
        if same == Some(true) {
            self.end();
        }
    }

    /// The endpoint has another address now.
    fn moved(&self, tools: &ChatTools) {
        let mut state = lock(&self.state);
        if let Some(now) = state.tools.as_mut().filter(|now| now.key == tools.key) {
            now.url.clone_from(&tools.url);
        }
    }
}

/// A chat's address. Dropped, it is gone.
pub struct Place {
    door: Arc<Inner>,
    id: String,
    chat: Arc<Chat>,
}

impl Place {
    /// What the agent gets.
    pub fn url(&self) -> String {
        format!("http://{}{}{}", self.door.host(), pass::PATH, self.id)
    }

    /// Its part of the address, for an agent that outlives the worker.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// A turn of the chat begins: its agent may use the tools.
    pub fn begin(&self) {
        self.chat.begin();
    }

    /// The chat was stopped: nothing gets through until [`Self::begin`], and its
    /// key is never used again.
    pub fn end(&self) {
        self.chat.end();
    }

    /// Before the agent starts: whether there are tools to have, by a new key.
    /// `Ok(true)`: the approval gate decides about its calls, so the agent need
    /// not ask. The error is for the log.
    pub async fn renew(&self) -> Result<bool, String> {
        self.renewal().await
    }

    /// [`Self::renew`], for a place that is kept behind a lock.
    pub fn renewal(&self) -> impl Future<Output = Result<bool, String>> + Send + use<> {
        let (door, chat) = (self.door.clone(), self.chat.clone());
        chat.end();
        chat.begin();
        async move {
            match chat.tools(&door.call).await {
                Ok(tools) => Ok(tools.gated),
                Err(Closed::NoTools(why)) => Err(why),
                Err(Closed::NoTurn) => Err("the chat was stopped".into()),
                Err(Closed::NoGate) => Ok(false),
            }
        }
    }

    /// Whether the agent leaves the question about these tools to the approval
    /// gate. If it does, no call goes out with a key that no gate decides about.
    pub fn leaves_question(&self, to_the_gate: bool) {
        self.chat
            .leaves_question
            .store(to_the_gate, Ordering::SeqCst);
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.chat.end();
        let mut chats = lock(&self.door.chats);
        // A newer place may have the same address.
        if chats
            .get(&self.id)
            .is_some_and(|now| Arc::ptr_eq(now, &self.chat))
        {
            chats.remove(&self.id);
        }
    }
}

async fn serve(door: Arc<Inner>, listener: TcpListener) {
    let slots = Arc::new(Semaphore::new(CONNECTIONS));
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                // Out of files, say: they come back.
                tracing::debug!(%error, "a connection was not accepted");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            door.log_refused(None, "too many connections at once");
            continue;
        };
        let door = door.clone();
        tokio::spawn(
            async move {
                connection(door, stream).await;
                drop(slot);
            }
            .with_current_subscriber(),
        );
    }
}

/// One connection, and whom it was let in for.
struct Visit {
    connection: Result<Connection, iii_connection_owner::Why>,
    let_in: Mutex<Option<(Arc<Chat>, Process)>>,
    asked: AtomicBool,
}

async fn connection(door: Arc<Inner>, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let visit = Arc::new(Visit {
        connection: Connection::accepted(&stream),
        let_in: Mutex::default(),
        asked: AtomicBool::new(false),
    });
    let seen = visit.clone();
    let service = service_fn(move |request| {
        let (door, visit) = (door.clone(), visit.clone());
        async move {
            visit.asked.store(true, Ordering::Relaxed);
            Ok::<_, Infallible>(pass::answer(&door, &visit, request).await)
        }
    });
    let served =
        hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), service);
    tokio::pin!(served);
    tokio::select! {
        // What fails here is the connection's own end, and nobody's to act on.
        _ = &mut served => return,
        () = tokio::time::sleep(FIRST_REQUEST) => {}
    }
    if seen.asked.load(Ordering::Relaxed) {
        let _ = served.await;
    }
}

impl Inner {
    /// The one Host a request may name.
    fn host(&self) -> String {
        format!("{}:{}", Ipv4Addr::LOCALHOST, self.port)
    }

    /// Whether the connection is the chat's agent's own. Asked of the system once
    /// for a connection, and again if it then names another chat.
    async fn is_agent(&self, visit: &Visit, chat: &Arc<Chat>) -> bool {
        let known = lock(&visit.let_in).clone();
        if let Some((of, process)) = known
            && Arc::ptr_eq(&of, chat)
        {
            return process.is_running();
        }
        let connection = match &visit.connection {
            Ok(connection) => *connection,
            Err(why) => {
                self.log_refused(Some(chat), &why.to_string());
                return false;
            }
        };
        let expected = tokio::time::timeout(EXPECTED_WITHIN, (chat.expected)()).await;
        let expected = expected.unwrap_or_default();
        if expected.is_empty() {
            self.log_refused(Some(chat), "the chat's agent is not known to run");
            return false;
        }
        let Ok(_look) = self.looks.acquire().await else {
            return false;
        };
        let look = move || is_owned_by_one_of(&connection, &expected);
        match tokio::task::spawn_blocking(look).await {
            Ok(Answer::Yes(process)) => {
                if !chat.seen.swap(true, Ordering::Relaxed) {
                    tracing::info!(session = %chat.session_id, %process, "the chat's agent reaches iii's tools");
                }
                *lock(&visit.let_in) = Some((chat.clone(), process));
                true
            }
            Ok(Answer::No(owners)) => {
                let owners: Vec<String> = owners.iter().map(Process::to_string).collect();
                let why = format!("it is not its agent's alone: {}", owners.join(", "));
                self.log_refused(Some(chat), &why);
                false
            }
            Ok(Answer::Unknown(why)) => {
                self.log_refused(Some(chat), &format!("can't tell whose it is: {why}"));
                false
            }
            Err(_) => false,
        }
    }

    /// One line, at most one a second: anybody can make another one.
    fn log_refused(&self, chat: Option<&Arc<Chat>>, why: &str) {
        let mut last = lock(&self.refused);
        if last.is_some_and(|last| last.elapsed() < Duration::from_secs(1)) {
            return;
        }
        *last = Some(Instant::now());
        let session = chat.map_or("", |chat| chat.session_id.as_str());
        tracing::warn!(session, why, "a connection to iii's tools was refused");
    }
}
