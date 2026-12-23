//! Egress routes: a way out to the internet through a chosen exit node, for
//! the programs that are pointed at it, not the whole host.
//!
//! Each route runs a userspace `tailscaled` of its own (its own node on the
//! tailnet, its own state, no TUN, no root) with the route's exit node fixed.
//! Callers connect to the route's SOCKS5 port on loopback. That port is the
//! worker's gate, not the daemon's: it forwards a connection to the daemon's
//! own SOCKS5 listener only while the route is up (its daemon runs, its exit
//! node is in use and online) and refuses it otherwise. A daemon that has just
//! started, before its exit node takes effect, is never reachable through the
//! gate, so nothing a caller sends leaves directly.

pub mod config;
mod daemon;
pub mod decide;
mod exit_address;
pub mod functions;
mod gate;
pub mod mint;
pub mod routes;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

use self::config::RouteConfig;
use self::decide::{OnlineSince, choose, parse_status};
use self::gate::Gate;
use crate::api::{Api, EngineCall};
use crate::config::{SharedConfig, WorkerConfig};

/// Where a route stands, as `tailscale::egress::status` reports it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RouteState {
    /// Route name.
    pub route: String,
    /// Traffic through `proxy` leaves at the exit node now.
    pub up: bool,
    /// The route's own `tailscaled` runs (it starts nothing while its node has never joined
    /// and its auth key is missing).
    pub daemon: bool,
    /// The connected Tailscale account the route uses, by its name; none for the worker's own
    /// credential. Never in the `on-changed` event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Where the route stands, in one word.
    pub state: Phase,
    /// Why the route is not up, in words.
    pub reason: Option<String>,
    /// What a person has to do before the route can join, as a code that stays the same across
    /// versions; `reason` says it in words. None when nothing is asked of a person.
    pub reason_code: Option<ReasonCode>,
    /// The route's SOCKS5 proxy (`socks5h`: the route's node resolves names, through the exit
    /// node when it offers DNS).
    pub proxy: String,
    /// The route's HTTP proxy, when it has one.
    pub http_proxy: Option<String>,
    /// Whether this worker still holds the route's proxy ports.
    pub listening: Listening,
    /// The exit node the route uses or is waiting for.
    pub exit_node: ExitNodeState,
    /// What caused the last change.
    pub cause: Cause,
    /// Unix seconds since `up` last changed.
    pub since: u64,
}

/// Where a route stands, in one word: `egress::status`'s `state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Tailscale is not connected: the worker has no admin credential, so it cannot make the
    /// key the route's node joins with, and none is stored.
    NeedsAccount,
    /// Something a person has to change stops the route from joining or running (a scope, a
    /// tag, an approval, a port); `reason_code` says what.
    NotSetUp,
    /// The route is on its way up: its daemon starts, its node signs in, its exit node is being
    /// set, or the worker reads it again.
    Starting,
    /// The exit node is offline, unknown to the route's node, or does not offer itself.
    ExitOffline,
    /// The exit node looks online but probes through it fail.
    ProbeFailed,
    /// Traffic through the route's proxy leaves at the exit node.
    Up,
}

/// What a person has to do before a route can join, as a stable code. Each has one sentence
/// ([`ReasonCode::sentence`]), which the route's `reason` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
    /// No admin credential: Tailscale is not connected.
    NoAccount,
    /// Tailscale refused the connected account's credential.
    AccountRefused,
    /// The credential may not create auth keys (`auth_keys`).
    MissingScopeAuthKeys,
    /// The credential may not read or approve devices (`devices:core`).
    MissingScopeDevicesCore,
    /// The access policy's `tagOwners` does not have the route's tag.
    TagNotInPolicy,
    /// The credential may not give the route's tag.
    TagNotOwned,
    /// The route's device waits for approval, and the worker could not approve it.
    ApprovalNeeded,
    /// The route's node joined without exactly the route's tag.
    TagMissing,
    /// The route's key secret exists, and this worker may not read it.
    KeyUnreadable,
    /// The route's `auth_key` is not a `secret://` the worker can store a key in.
    KeyNotMintable,
    /// The secrets worker did not answer, so no key could be kept.
    SecretsUnavailable,
    /// Tailscale answered the key request in a way the worker did not expect.
    MintFailed,
    /// No admin credential, and this engine's connect refused the Tailscale service, so it
    /// cannot be connected on the Connections page yet.
    ConnectRefused,
    /// The route's `account` is not a name connect can hold.
    BadAccount,
    /// The route's `tailscaled` cannot be started: `egress.tailscaled_binary` is missing or not
    /// runnable.
    DaemonUnavailable,
    /// The route's `tailscaled` keeps stopping.
    DaemonCrashing,
    /// Tailscale refused the key the route's node signed in with.
    KeyRefused,
    /// The route's node keeps failing to sign in, for a reason other than its key.
    SignInFailing,
    /// Another worker process runs routes from the same state folder.
    StateFolderInUse,
    /// The worker's list of the keys it made cannot be read, and the route needs a key.
    KeyRecordsUnreadable,
}

impl ReasonCode {
    /// The sentence a person reads, for a route whose tag is `tag`.
    pub fn sentence(self, tag: &str) -> String {
        match self {
            Self::NoAccount => "Tailscale is not connected. Connect your Tailscale account on the Connections page, and the route sets itself up.".to_string(),
            Self::AccountRefused => "Tailscale refused the connected account. Connect your Tailscale account again on the Connections page.".to_string(),
            Self::MissingScopeAuthKeys => "The connected Tailscale account may not create auth keys. Make a new OAuth client in Tailscale with the scope All (Read and Write), then connect it on the Connections page.".to_string(),
            Self::MissingScopeDevicesCore => "The connected Tailscale account may not approve devices. Make a new OAuth client in Tailscale with the scope All (Read and Write), then connect it on the Connections page.".to_string(),
            Self::TagNotInPolicy => format!("The tailnet's access policy has no {tag}. Add {tag} to tagOwners in the policy."),
            Self::TagNotOwned => format!("The connected Tailscale account may not use {tag}. Make a new OAuth client in Tailscale with the scope All (Read and Write), then connect it on the Connections page."),
            Self::ApprovalNeeded => "The route's device waits for approval in Tailscale. Approve it in the Tailscale admin console, or connect an OAuth client that has the scope All (Read and Write).".to_string(),
            Self::TagMissing => format!("The route stays off until its device reports exactly {tag}. Check the device and its tags in the Tailscale admin console."),
            Self::KeyUnreadable => "The route's auth key is stored, but this worker may not read it. Delete that secret, or add tailscale to its consumers.".to_string(),
            Self::KeyNotMintable => "The route's auth_key does not name a secret:// the worker can keep a key in. Clear it, or name a secret://.".to_string(),
            Self::SecretsUnavailable => "The secrets worker did not answer, so the route's key could not be kept. The route tries again shortly.".to_string(),
            Self::MintFailed => "Tailscale did not make the route's key as asked. The route tries again shortly.".to_string(),
            Self::DaemonUnavailable => "The route's tailscaled cannot be started on this machine. Install Tailscale here, or set egress.tailscaled_binary to a tailscaled that runs.".to_string(),
            Self::DaemonCrashing => "The route's tailscaled keeps stopping. Its log is tailscaled.log in the route's state folder.".to_string(),
            Self::KeyRefused => "Tailscale refused the route's auth key: it expired, was used or was revoked. A key the route made itself is replaced once Tailscale is connected; a key you stored needs a new one.".to_string(),
            Self::KeyRecordsUnreadable => "The worker's list of the keys it made (egress-keys.json in the routes' state folder) cannot be read, so this route makes no key. Repair the file or restore it from a backup.".to_string(),
            Self::StateFolderInUse => "Another tailscale worker runs egress routes from the same state folder, so this one starts none. Give each worker its own egress.state_dir, or stop the other.".to_string(),
            Self::SignInFailing => "The route's node keeps failing to sign in, for a reason other than its key. Its log is tailscaled.log in the route's state folder.".to_string(),
            Self::BadAccount => "The route's account is not a name a connected account can have. Use lowercase letters, digits and dashes (32 at most), or leave it empty for the worker's own account.".to_string(),
            Self::ConnectRefused => "Connect on this engine cannot hand the worker Tailscale tokens yet. Until it can, set api.oauth_client_id and api.oauth_client_secret (secret://NAME) in the tailscale worker's settings.".to_string(),
        }
    }
}

/// Why a route is not up: where it stands, the code a person acts on, and the words.
#[derive(Debug, Clone, PartialEq)]
pub struct Down {
    pub phase: Phase,
    pub code: Option<ReasonCode>,
    pub reason: String,
}

impl Down {
    /// On its way up, nothing asked of a person.
    pub fn starting(reason: impl Into<String>) -> Self {
        Self::at(Phase::Starting, reason)
    }

    pub fn at(phase: Phase, reason: impl Into<String>) -> Self {
        Self {
            phase,
            code: None,
            reason: reason.into(),
        }
    }

    /// A person has to act: the code's own sentence for the route's tag.
    pub fn coded(phase: Phase, code: ReasonCode, tag: &str) -> Self {
        Self {
            phase,
            code: Some(code),
            reason: code.sentence(tag),
        }
    }
}

/// Why a route's state last changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    /// The worker started the route.
    Started,
    /// The exit node in use went down (offline, or its node stopped answering).
    ExitNodeDown,
    /// The exit node came back and the route is up again.
    ExitNodeBack,
    /// The route moved to the next exit node in its list.
    SwitchedOver,
    /// The route returned to an earlier exit node after it had been back long enough.
    SwitchedBack,
    /// Probes through the exit node failed: it looks online but passes no traffic.
    ProbeFailed,
    /// Someone chose the exit node with `tailscale::egress::use`.
    ByHand,
    /// The route's exit node was changed outside this worker; the worker puts its choice back.
    Outside,
}

/// What `step` knew about a change, for its cause.
#[derive(Default, Clone, Copy)]
struct Hint {
    outside: bool,
    by_hand: bool,
    probe_failed: bool,
}

#[derive(Default)]
struct Probe {
    last: Option<Instant>,
    streak: u32,
    /// The exit node the last passing probe went through, since the daemon last started.
    passed_through: Option<String>,
    failed: decide::Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ExitNodeState {
    /// The exit node's name as the route's settings give it.
    pub name: String,
    /// Whether it is online.
    pub online: bool,
    /// Whether the route's node uses it now.
    pub in_use: bool,
}

/// A peer of a route's own node that offers itself as an exit node.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RouteExitNode {
    /// Its host name.
    pub name: String,
    /// Its MagicDNS name, without the final dot.
    pub dns_name: String,
    /// Its Tailscale addresses.
    pub addresses: Vec<String>,
    /// Whether it is online.
    pub online: bool,
    /// Whether the route's node uses it now.
    pub in_use: bool,
}

/// Publishes a change of a route (the `tailscale::egress::on-changed` event).
pub type Emit = Arc<dyn Fn(RouteState) + Send + Sync>;

/// Whether the worker holds a route's gate ports and accepts on them now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct Listening {
    /// The worker holds the route's SOCKS5 port (`proxy`) and accepts on it now. Until the route
    /// is up, what it accepts it refuses.
    pub socks: bool,
    /// The same for the route's HTTP proxy port (`http_proxy`); null when the route has none.
    pub http: Option<bool>,
}

// The tasks own their bound listeners. A configured port alone proves nothing.
struct BoundGate {
    gate: Arc<Gate>,
    config: RouteConfig,
    socks: tokio::task::AbortHandle,
    http: Option<tokio::task::AbortHandle>,
}

impl BoundGate {
    fn listening(&self) -> Listening {
        Listening {
            socks: !self.socks.is_finished(),
            http: self.http.as_ref().map(|task| !task.is_finished()),
        }
    }
}

fn listening(bound: Option<&BoundGate>, config: &RouteConfig) -> Listening {
    bound.map(BoundGate::listening).unwrap_or(Listening {
        socks: false,
        http: (config.http_port != 0).then_some(false),
    })
}

struct Runtime {
    config: RouteConfig,
    child: Option<Child>,
    /// The daemon's own SOCKS5 port, behind the gate.
    inner_port: u16,
    /// The daemon's own HTTP proxy port, behind the HTTP gate.
    inner_http_port: Option<u16>,
    /// The route's state folder and daemon binary when it started; a change restarts it.
    dir: PathBuf,
    binary: String,
    gate: Arc<Gate>,
    /// The gate's listeners and the watch on the daemon's bus.
    tasks: Vec<JoinHandle<()>>,
    /// An exit node chosen with `tailscale::egress::use`, and until when.
    by_hand: Option<(String, Instant)>,
    /// The exit node this worker last set on the daemon.
    last_set: Option<String>,
    probe: Probe,
    next_start: Instant,
    failures: u32,
    /// Times in a row the daemon started and then stopped without ever running.
    crashes: u32,
    /// The last start failed before the daemon ran at all (no such binary, not runnable).
    spawn_failed: bool,
    /// Sign-ins in a row that failed for a reason other than the key.
    sign_in_failures: u32,
    last_login: Option<Instant>,
    /// Why the last sign-in failed, said again while the next one waits.
    sign_in_failed: Option<Down>,
    online_since: OnlineSince,
}

impl Runtime {
    /// Closes the gate (cutting what it forwards) and stops its listeners, waiting until their
    /// ports are free again. `kill_on_drop` stops the daemon with the child handle.
    async fn stop(mut self) {
        self.gate.close();
        for task in std::mem::take(&mut self.tasks) {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.gate.close();
        for task in &self.tasks {
            task.abort();
        }
    }
}

pub struct Egress {
    config: SharedConfig,
    engine: EngineCall,
    /// The tailnet admin API as the worker's own credential, for routes without an account.
    api: Arc<Api>,
    /// The admin API as each named account a route uses (`tailscale::<account>`).
    accounts: Mutex<HashMap<String, Arc<Api>>>,
    emit: Emit,
    runtimes: tokio::sync::Mutex<HashMap<String, Runtime>>,
    states: Arc<RwLock<BTreeMap<String, RouteState>>>,
    http: Mutex<Option<(u16, reqwest::Client)>>,
    /// Routes waiting for their auth key: when it was last looked for, and why it was not there.
    waiting: Mutex<HashMap<String, (Instant, Down)>>,
    /// Each route's last attempt to make its key or approve its device, and what came of it.
    mint_attempts: Mutex<HashMap<String, (Instant, Option<Down>)>>,
    /// Whether connect took the worker's Tailscale service.
    connect_row: Mutex<crate::connect::Row>,
    /// When keys that must go were last asked to be deleted again.
    last_delete_retry: Mutex<Option<Instant>>,
    /// Deletions are being asked again now.
    deleting: std::sync::atomic::AtomicBool,
    /// The routes' state folder and the lock on it this process holds while it runs them, so
    /// no other worker shares the folder and loses this one's records.
    state_lock: Mutex<Option<StateFolder>>,
    /// The last error locking the state folder, said once.
    lock_warned: Mutex<Option<String>>,
    records_warned: Mutex<Option<String>>,
    /// Each running route's gate: open while the route is up. Closing it, or dropping it with
    /// the route, also cuts every connection the gate forwards.
    gates: Mutex<HashMap<String, BoundGate>>,
    /// The routes whose `tailscaled` runs.
    daemons: Mutex<std::collections::HashSet<String>>,
}

/// Whether `tailscale up` failed because the control server refused the auth key. Its words for
/// an expired, revoked, used or wrong key all start `backend error: invalid key:` ("API key does
/// not exist" for an expired key, tailscale/tailscale#9514; "API key <id> not valid" for one
/// revoked in the admin console, #9715; "unable to validate API key").
pub fn refuses_key(error: &str) -> bool {
    error.to_ascii_lowercase().contains("invalid key:")
}

/// The file in the routes' state folder whose lock says which process runs them.
const STATE_LOCK: &str = ".egress.lock";

struct StateFolder {
    #[cfg(not(unix))]
    path: PathBuf,
    file: std::fs::File,
}

impl StateFolder {
    fn matches(&self, folder: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let Ok(current) = folder.join(STATE_LOCK).metadata() else {
                return false;
            };
            self.file
                .metadata()
                .is_ok_and(|held| (held.dev(), held.ino()) == (current.dev(), current.ino()))
        }
        #[cfg(not(unix))]
        {
            self.path == folder && self.file.metadata().is_ok()
        }
    }
}

/// Times in a row a route's daemon may stop before it counts as not set up.
const CRASH_LOOP: u32 = 3;

/// How often a route that cannot start yet looks for its auth key again.
const KEY_RECHECK: Duration = Duration::from_secs(60);

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn proxy_url(port: u16) -> String {
    format!("socks5h://127.0.0.1:{port}")
}

impl Egress {
    pub fn new(config: SharedConfig, engine: EngineCall, emit: Emit) -> Self {
        Self {
            api: Arc::new(Api::new(config.clone(), engine.clone())),
            accounts: Mutex::new(HashMap::new()),
            config,
            engine,
            emit,
            runtimes: tokio::sync::Mutex::new(HashMap::new()),
            states: Arc::new(RwLock::new(BTreeMap::new())),
            http: Mutex::new(None),
            waiting: Mutex::new(HashMap::new()),
            mint_attempts: Mutex::new(HashMap::new()),
            connect_row: Mutex::new(crate::connect::Row::Unknown),
            last_delete_retry: Mutex::new(None),
            deleting: std::sync::atomic::AtomicBool::new(false),
            state_lock: Mutex::new(None),
            lock_warned: Mutex::new(None),
            records_warned: Mutex::new(None),
            gates: Mutex::new(HashMap::new()),
            daemons: Mutex::new(std::collections::HashSet::new()),
        }
    }

    pub fn state(&self, route: &str) -> Option<RouteState> {
        let mut state = self.states.read().unwrap().get(route).cloned()?;
        let settings = self.config.load();
        let config = settings.egress.routes.get(route)?;
        let gates = self.gates.lock().unwrap();
        let bound = gates.get(route).filter(|bound| &bound.config == config);
        state.listening = listening(bound, config);
        if state.up
            && (!state.listening.socks
                || state.listening.http == Some(false)
                || !bound.is_some_and(|b| b.gate.is_open()))
        {
            state.up = false;
            state.state = Phase::Starting;
            state.reason_code = None;
            state.reason = Some(
                "the route's gate is closed: its node changed, or the worker has not read it lately"
                    .to_string(),
            );
        }
        Some(state)
    }

    /// The engine calls the worker makes (settings, secrets).
    pub fn engine(&self) -> &EngineCall {
        &self.engine
    }

    /// Holds an exclusive lock on the routes' state folder for as long as this process runs its
    /// routes. `Err(Some(code))` when another process holds it.
    fn hold_state_folder(&self, settings: &WorkerConfig) -> Result<(), Option<ReasonCode>> {
        let root = settings.egress.state_root();
        let warn = |error: &dyn std::fmt::Display| {
            let text = error.to_string();
            let mut said = self.lock_warned.lock().unwrap();
            if said.as_deref() != Some(text.as_str()) {
                tracing::warn!(error = %text, "the routes' state folder cannot be locked");
                *said = Some(text);
            }
            None
        };
        create_private_dir(&root).map_err(|error| warn(&error))?;
        // By the folder itself, however its setting spells it: the same folder is never locked
        // a second time by this process.
        let folder = std::fs::canonicalize(&root).map_err(|error| warn(&error))?;
        let mut held = self.state_lock.lock().unwrap();
        if held.as_ref().is_some_and(|lock| lock.matches(&folder)) {
            *self.lock_warned.lock().unwrap() = None;
            return Ok(());
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join(STATE_LOCK))
            .map_err(|error| warn(&error))?;
        match file.try_lock() {
            Ok(()) => {
                // The folder of the settings now; one held before (the folder changed) goes.
                *held = Some(StateFolder {
                    #[cfg(not(unix))]
                    path: folder,
                    file,
                });
                *self.lock_warned.lock().unwrap() = None;
                Ok(())
            }
            Err(std::fs::TryLockError::WouldBlock) => Err(Some(ReasonCode::StateFolderInUse)),
            Err(std::fs::TryLockError::Error(error)) => Err(warn(&error)),
        }
    }

    /// Keep the lock from being replaced between checking ownership and renaming a key file.
    fn with_state_folder<T>(
        &self,
        settings: &WorkerConfig,
        change: impl FnOnce(&Path) -> T,
    ) -> Option<T> {
        let folder = std::fs::canonicalize(settings.egress.state_root()).ok()?;
        let held = self.state_lock.lock().unwrap();
        held.as_ref().filter(|lock| lock.matches(&folder))?;
        Some(change(&folder))
    }

    /// Lets go of the routes' state folder, as a process that ends does.
    #[doc(hidden)]
    pub fn release_state_folder(&self) {
        *self.state_lock.lock().unwrap() = None;
    }

    /// What came of the worker's registration with connect.
    pub fn set_connect_row(&self, row: crate::connect::Row) {
        *self.connect_row.lock().unwrap() = row;
    }

    /// The tailnet admin API as a route's account: its own provider when it names one, else
    /// the worker's own credential. Accounts never share a token.
    pub fn api_for(&self, route: &RouteConfig) -> Arc<Api> {
        let Some(provider) = route.provider() else {
            return self.api.clone();
        };
        self.accounts
            .lock()
            .unwrap()
            .entry(route.account.clone())
            .or_insert_with(|| {
                Arc::new(Api::for_provider(
                    self.config.clone(),
                    self.engine.clone(),
                    provider,
                ))
            })
            .clone()
    }

    pub fn settings(&self) -> WorkerConfig {
        (**self.config.load()).clone()
    }

    /// Runs [`Egress::tick`] every `egress.check_seconds`, for the life of the worker.
    pub fn spawn(self: &Arc<Self>) {
        let egress = self.clone();
        tokio::spawn(async move {
            loop {
                // A pass that panics ends that pass, not the loop; gates it did not renew close
                // when their lease runs out.
                let pass = egress.clone();
                if let Err(error) = tokio::spawn(async move { pass.tick().await }).await {
                    tracing::error!(%error, "an egress pass failed");
                }
                let seconds = egress.config.load().egress.check_seconds.max(1);
                tokio::time::sleep(Duration::from_secs(seconds)).await;
            }
        });
    }

    /// One pass over every route: start what should run, stop what should not,
    /// read each daemon, steer its exit node, and publish what changed.
    pub async fn tick(&self) {
        let settings = self.settings();
        if !settings.egress.routes.is_empty()
            && let Err(refusal) = self.hold_state_folder(&settings)
        {
            // Another worker runs routes from this folder: nothing starts here.
            let mut runtimes = self.runtimes.lock().await;
            for (_, runtime) in runtimes.drain() {
                runtime.stop().await;
            }
            self.gates.lock().unwrap().clear();
            self.daemons.lock().unwrap().clear();
            for (name, route) in &settings.egress.routes {
                let down = match &refusal {
                    Some(code) => Down::coded(Phase::NotSetUp, *code, &route.tag),
                    None => Down::at(Phase::NotSetUp, "the routes' state folder cannot be locked"),
                };
                self.publish(name, route, None, Some(down), Hint::default());
            }
            return;
        }
        self.retry_deletes(&settings, false).await;
        let mut runtimes = self.runtimes.lock().await;
        let restarted: Vec<String> = runtimes
            .iter()
            .filter(|(name, runtime)| {
                settings.egress.routes.get(*name) != Some(&runtime.config)
                    || runtime.dir != settings.egress.state_root().join(name)
                    || runtime.binary != settings.egress.tailscaled_binary
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in &restarted {
            // Its gate closes and its ports are free before a new runtime binds them.
            self.gates.lock().unwrap().remove(name);
            self.daemons.lock().unwrap().remove(name);
            if let Some(runtime) = runtimes.remove(name) {
                runtime.stop().await;
            }
        }
        {
            let mut states = self.states.write().unwrap();
            states.retain(|name, _| settings.egress.routes.contains_key(name));
            // A route whose settings changed starts over: down until its new daemon has its exit
            // node, so the new gate never forwards on the old daemon's word.
            for name in &restarted {
                if let Some(state) = states.get_mut(name)
                    && (state.up || state.daemon)
                {
                    // Its daemon went with its runtime.
                    state.daemon = false;
                    state.listening = Listening::default();
                    state.up = false;
                    state.state = Phase::Starting;
                    state.reason_code = None;
                    state.reason =
                        Some("the route's settings changed; it is starting again".to_string());
                    state.since = now_unix();
                    (self.emit)(RouteState {
                        account: None,
                        ..state.clone()
                    });
                }
            }
        }
        for (name, route) in &settings.egress.routes {
            if !runtimes.contains_key(name) {
                if !route.account.is_empty() && !config::valid_account(&route.account) {
                    self.publish(
                        name,
                        route,
                        None,
                        Some(Down::coded(
                            Phase::NotSetUp,
                            ReasonCode::BadAccount,
                            &route.tag,
                        )),
                        Hint::default(),
                    );
                    continue;
                }
                // A route whose node has never joined starts nothing (no daemon, no ports) until
                // its auth key is there.
                let joined = settings
                    .egress
                    .state_root()
                    .join(name)
                    .join("tailscaled.state")
                    .exists();
                if !joined && let Err(down) = self.key_ready(&settings, name, route).await {
                    self.publish(name, route, None, Some(down), Hint::default());
                    continue;
                }
                match self.start_runtime(&settings, name, route).await {
                    Ok(runtime) => {
                        runtimes.insert(name.clone(), runtime);
                    }
                    Err(reason) => {
                        self.publish(
                            name,
                            route,
                            None,
                            Some(Down::at(Phase::NotSetUp, reason)),
                            Hint::default(),
                        );
                        continue;
                    }
                }
            }
            let runtime = runtimes.get_mut(name).expect("inserted above");
            self.step(&settings, name, runtime).await;
        }
    }

    /// Whether the route has a key its node can join with, asked at most once a minute and
    /// logged only when the answer changes. Without one, the route makes it ([`mint`]).
    async fn key_ready(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
    ) -> Result<(), Down> {
        let previous = self.waiting.lock().unwrap().get(name).cloned();
        if let Some((at, down)) = &previous
            && at.elapsed() < KEY_RECHECK
        {
            return Err(down.clone());
        }
        match self.ensure_key(settings, name, route).await {
            Ok(()) => {
                self.waiting.lock().unwrap().remove(name);
                Ok(())
            }
            Err(down) => {
                if previous.as_ref().map(|(_, d)| &d.reason) != Some(&down.reason) {
                    tracing::warn!(route = name, reason = %down.reason, "egress route waits for its auth key");
                }
                self.waiting
                    .lock()
                    .unwrap()
                    .insert(name.to_string(), (Instant::now(), down.clone()));
                Err(down)
            }
        }
    }

    async fn start_runtime(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
    ) -> Result<Runtime, String> {
        let bind = |port: u16| async move {
            TcpListener::bind(("127.0.0.1", port))
                .await
                .map_err(|error| format!("the route's port {port} is not free: {error}"))
        };
        let listener = bind(route.socks5_port).await?;
        let http_listener = match route.http_port {
            0 => None,
            port => Some(bind(port).await?),
        };
        let no_port = |error: std::io::Error| format!("no port for the route's daemon: {error}");
        let inner_port = free_port().map_err(no_port)?;
        let inner_http_port = match http_listener {
            Some(_) => Some(free_port().map_err(no_port)?),
            None => None,
        };
        // Closed until a pass finds the route up and its bus says the node runs.
        let dir = settings.egress.state_root().join(name);
        let gate = Gate::new();
        let socks = tokio::spawn(gate::serve(listener, inner_port, gate.clone()));
        let http = http_listener
            .zip(inner_http_port)
            .map(|(listener, inner)| tokio::spawn(gate::serve(listener, inner, gate.clone())));
        self.gates.lock().unwrap().insert(
            name.to_string(),
            BoundGate {
                gate: gate.clone(),
                config: route.clone(),
                socks: socks.abort_handle(),
                http: http.as_ref().map(JoinHandle::abort_handle),
            },
        );
        let mut tasks = vec![
            socks,
            tokio::spawn(gate::watch_bus(dir.join("tailscaled.sock"), gate.clone())),
        ];
        tasks.extend(http);
        Ok(Runtime {
            config: route.clone(),
            child: None,
            inner_port,
            inner_http_port,
            dir,
            binary: settings.egress.tailscaled_binary.clone(),
            gate,
            tasks,
            by_hand: None,
            last_set: None,
            probe: Probe::default(),
            next_start: Instant::now(),
            failures: 0,
            crashes: 0,
            spawn_failed: false,
            sign_in_failures: 0,
            last_login: None,
            sign_in_failed: None,
            online_since: OnlineSince::new(),
        })
    }

    async fn step(&self, settings: &WorkerConfig, name: &str, runtime: &mut Runtime) {
        let route = runtime.config.clone();
        let dir = runtime.dir.clone();
        // Taken before the daemon is read: a close by the bus watch after this point means
        // what is read below may be stale.
        let epoch = runtime.gate.epoch();
        if let Err(down) = self.ensure_daemon(name, &dir, runtime).await {
            return self.publish(name, &route, None, Some(down), Hint::default());
        }
        let socket = dir.join("tailscaled.sock");
        let status = match cli(settings, &socket, &["status", "--json"]).await {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .map(|v| parse_status(&v))
                .unwrap_or_default(),
            // `status` exits non-zero while the node is not signed in; its JSON may still say so.
            Err(text) => serde_json::from_str::<Value>(&text)
                .map(|v| parse_status(&v))
                .unwrap_or_default(),
        };
        if status.backend_state != "Running" {
            // Down at once, before anything else: a node that is not running, or one signing in
            // again (which leaves it with no exit node until the next pass), dials directly.
            let choice = choose(
                &route,
                &status,
                runtime.last_set.as_deref(),
                &mut runtime.online_since,
                Instant::now(),
                None,
                &runtime.probe.failed,
            );
            let held = Some(ExitNodeState {
                name: choice.node.clone(),
                online: false,
                in_use: false,
            });
            let mut down = Down::at(
                choice.phase,
                choice
                    .reason
                    .unwrap_or_else(|| "the route's node is not running".into()),
            );
            if status.backend_state == "NeedsMachineAuth" {
                down = match self.approve(settings, name, &route, &status).await {
                    Ok(()) => Down::starting("the route's device was approved; it starts"),
                    Err(down) => down,
                };
            }
            self.publish(name, &route, held.clone(), Some(down), Hint::default());
            if status.backend_state == "NeedsLogin" {
                match self.sign_in(settings, &dir, &socket, name, runtime).await {
                    Ok(()) => {
                        // `up --reset` cleared the exit node; the next pass sets and probes it again.
                        runtime.last_set = None;
                        runtime.probe.passed_through = None;
                    }
                    Err(down) => self.publish(name, &route, held, Some(down), Hint::default()),
                }
            }
            return;
        }
        // Running: the daemon is not crash-looping.
        runtime.failures = 0;
        runtime.crashes = 0;
        // Check the node's current tags on every pass, including after a restart.
        if let Err(down) = self.joined(settings, name, &route, &status) {
            return self.publish(name, &route, None, Some(down), Hint::default());
        }
        let current = status
            .peers
            .iter()
            .find(|p| p.in_use)
            .and_then(|p| route.exit_nodes.iter().find(|n| p.is(n)).cloned());
        let now = Instant::now();
        if runtime
            .by_hand
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
        {
            runtime.by_hand = None;
        }
        // An exit node in use that this worker did not set: someone else changed it.
        // Any peer, in the route's list or not, counts.
        let outside = match (&runtime.last_set, status.peers.iter().find(|p| p.in_use)) {
            (Some(set), Some(peer)) => !peer.is(set),
            _ => false,
        };
        let by_hand = runtime.by_hand.as_ref().map(|(node, _)| node.clone());
        // After an outside change, steer from the worker's own last choice, so it is put back
        // even when the outside choice is one of the route's own exit nodes.
        let steer_from = if outside {
            runtime.last_set.clone()
        } else {
            current.clone()
        };
        let choice = choose(
            &route,
            &status,
            steer_from.as_deref(),
            &mut runtime.online_since,
            now,
            by_hand.as_deref(),
            &runtime.probe.failed,
        );
        if status.backend_state == "Running" && current.as_deref() != Some(choice.node.as_str()) {
            let peer = decide::find_peer(&status, &choice.node);
            // Point the node at the chosen exit node only when it can take it: setting an exit
            // node the node does not know fails. Until then the route stays down.
            if let Some(peer) = peer.filter(|p| p.exit_option) {
                // By its Tailscale address: the CLI does not know a peer by its OS host name.
                let flag = format!(
                    "--exit-node={}",
                    peer.addresses.first().unwrap_or(&choice.node)
                );
                match cli(
                    settings,
                    &socket,
                    &["set", &flag, "--exit-node-allow-lan-access=false"],
                )
                .await
                {
                    Ok(_) => runtime.last_set = Some(choice.node.clone()),
                    Err(error) => {
                        tracing::warn!(route = name, %error, "could not set the route's exit node")
                    }
                }
            }
        }
        if current.as_deref() == Some(choice.node.as_str()) {
            // The node uses what the worker chose (taken over from a daemon that kept its exit
            // node across a restart of this worker, or a fail-over to where an outside change
            // already went): that is the worker's choice now.
            runtime.last_set = current.clone();
        }
        let mut down = choice.reason.map(|reason| Down::at(choice.phase, reason));
        let mut probe_failed = false;
        if route.probe_seconds > 0 && down.is_none() {
            probe_failed = self
                .probe(settings, &route, &choice.node, runtime, now)
                .await;
            if runtime.probe.passed_through.as_deref() != Some(choice.node.as_str()) {
                down = Some(if probe_failed {
                    Down::at(
                        Phase::ProbeFailed,
                        format!(
                            "exit node `{}` looks online but passes no traffic (the probe failed)",
                            choice.node
                        ),
                    )
                } else {
                    Down::starting(format!(
                        "waiting for a probe through `{}` to pass",
                        choice.node
                    ))
                });
            }
        }
        if down.is_none()
            && !runtime.gate.open_if(
                epoch,
                gate::lease(settings.egress.check_seconds, settings.egress.routes.len()),
            )
        {
            down = Some(Down::starting(if runtime.gate.watching() {
                "the route's node changed while it was read; reading it again"
            } else {
                "the worker does not follow the route daemon's IPN bus yet"
            }));
        }
        let peer = decide::find_peer(&status, &choice.node);
        self.publish(
            name,
            &route,
            Some(ExitNodeState {
                name: choice.node.clone(),
                online: peer.is_some_and(|p| p.online),
                in_use: peer.is_some_and(|p| p.in_use),
            }),
            down,
            Hint {
                outside,
                by_hand: by_hand.is_some(),
                probe_failed,
            },
        );
    }

    /// Fetches the check page through the route's daemon when a probe is due. Returns whether
    /// this probe made the exit node count as down.
    async fn probe(
        &self,
        settings: &WorkerConfig,
        route: &RouteConfig,
        node: &str,
        runtime: &mut Runtime,
        now: Instant,
    ) -> bool {
        let probe = &mut runtime.probe;
        let due = probe.passed_through.as_deref() != Some(node)
            || probe.last.is_none_or(|at| {
                now.duration_since(at) >= Duration::from_secs(route.probe_seconds)
            });
        if !due {
            return false;
        }
        probe.last = Some(now);
        let passed = match reqwest::Proxy::all(proxy_url(runtime.inner_port)).and_then(|proxy| {
            reqwest::Client::builder()
                .proxy(proxy)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()
        }) {
            Ok(client) => client
                .get(&settings.egress.check_url)
                .send()
                .await
                .is_ok_and(|answer| answer.status().is_success()),
            Err(_) => false,
        };
        if passed {
            probe.streak = 0;
            probe.passed_through = Some(node.to_string());
            probe.failed.remove(node);
            return false;
        }
        probe.streak += 1;
        if probe.streak >= route.probe_failures {
            probe.streak = 0;
            probe.passed_through = None;
            probe.failed.insert(node.to_string(), now);
            return true;
        }
        false
    }

    /// The exit nodes the route's own node sees, from its own daemon: on its own tailnet, which
    /// for a route on another account is not the host's. Empty, with why, while its daemon does
    /// not run or answer.
    pub async fn route_exit_nodes(&self, name: &str) -> Result<Vec<RouteExitNode>, String> {
        if !self.daemons.lock().unwrap().contains(name) {
            return Err("the route's node is not running yet".to_string());
        }
        let settings = self.settings();
        let socket = settings
            .egress
            .state_root()
            .join(name)
            .join("tailscaled.sock");
        let text = cli(&settings, &socket, &["status", "--json"])
            .await
            .unwrap_or_else(|text| text);
        let status = serde_json::from_str::<Value>(&text)
            .map(|v| parse_status(&v))
            .map_err(|_| "the route's node did not answer".to_string())?;
        if status.backend_state != "Running" {
            return Err("the route's node is not signed in yet".to_string());
        }
        Ok(status
            .peers
            .into_iter()
            .filter(|p| p.exit_option)
            .map(|p| RouteExitNode {
                name: p.host_name,
                dns_name: p.dns_name.trim_end_matches('.').to_string(),
                addresses: p.addresses,
                online: p.online,
                in_use: p.in_use,
            })
            .collect())
    }

    /// Forgets when each route's node last signed in, so the next pass signs it in again.
    #[doc(hidden)]
    pub async fn forget_sign_in_waits(&self) {
        for runtime in self.runtimes.lock().await.values_mut() {
            runtime.last_login = None;
        }
    }

    /// Uses `node` for the route until `until`, whatever its order says; `None` hands the
    /// route back to its settings.
    pub async fn set_by_hand(
        &self,
        route: &str,
        node: Option<(String, Instant)>,
    ) -> Result<(), String> {
        let mut runtimes = self.runtimes.lock().await;
        let runtime = runtimes.get_mut(route).ok_or_else(|| {
            format!(
                "starting: route `{route}` has not been started yet; ask again in a few seconds"
            )
        })?;
        if let Some((name, _)) = &node
            && !runtime.config.exit_nodes.contains(name)
        {
            return Err(format!(
                "invalid_request: `{name}` is not one of route `{route}`'s exit nodes ({})",
                runtime.config.exit_nodes.join(", ")
            ));
        }
        runtime.by_hand = node;
        Ok(())
    }

    /// Starts the route's daemon when it is not running, with a growing pause after failures.
    async fn ensure_daemon(
        &self,
        name: &str,
        dir: &Path,
        runtime: &mut Runtime,
    ) -> Result<(), Down> {
        let tag = runtime.config.tag.clone();
        if let Some(child) = runtime.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Ok(()),
                Ok(Some(exit)) => {
                    runtime.child = None;
                    self.daemons.lock().unwrap().remove(name);
                    runtime.failures += 1;
                    runtime.crashes += 1;
                    runtime.next_start = Instant::now() + backoff(runtime.failures);
                    tracing::warn!(route = name, %exit, crashes = runtime.crashes, "the route's daemon stopped");
                    // Started and stopped this often in a row without ever running: it will not,
                    // until a person looks.
                    return Err(if runtime.crashes >= CRASH_LOOP {
                        Down::coded(Phase::NotSetUp, ReasonCode::DaemonCrashing, &tag)
                    } else {
                        Down::starting(format!(
                            "the route's daemon stopped ({exit}); starting it again"
                        ))
                    });
                }
                Err(error) => {
                    return Err(Down::starting(format!(
                        "the route's daemon cannot be read: {error}"
                    )));
                }
            }
        }
        if Instant::now() < runtime.next_start {
            return Err(if runtime.spawn_failed {
                Down::coded(Phase::NotSetUp, ReasonCode::DaemonUnavailable, &tag)
            } else if runtime.crashes >= CRASH_LOOP {
                Down::coded(Phase::NotSetUp, ReasonCode::DaemonCrashing, &tag)
            } else {
                Down::starting("the route's daemon is waiting to start again")
            });
        }
        create_private_dir(dir).map_err(|error| {
            Down::at(
                Phase::NotSetUp,
                format!("the route's state folder: {error}"),
            )
        })?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("tailscaled.log"))
            .map_err(|error| Down::at(Phase::NotSetUp, format!("the route's log: {error}")))?;
        // A daemon left running by a worker that was killed holds the socket and the old proxy
        // port; stop it first, or the new one cannot start.
        daemon::stop_stale(dir).await;
        let child = Command::new(&runtime.binary)
            .arg("--tun=userspace-networking")
            .arg(format!("--statedir={}", dir.display()))
            .arg(format!(
                "--socket={}",
                dir.join("tailscaled.sock").display()
            ))
            .arg(format!("--port={}", runtime.config.wireguard_port))
            .arg(format!("--socks5-server=127.0.0.1:{}", runtime.inner_port))
            .args(
                runtime
                    .inner_http_port
                    .map(|port| format!("--outbound-http-proxy-listen=127.0.0.1:{port}")),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                runtime.failures += 1;
                runtime.spawn_failed = true;
                runtime.next_start = Instant::now() + backoff(runtime.failures);
                tracing::warn!(route = name, binary = %runtime.binary, %error, "the route's daemon could not be started");
                Down::coded(Phase::NotSetUp, ReasonCode::DaemonUnavailable, &tag)
            })?;
        runtime.spawn_failed = false;
        if let Some(pid) = child.id() {
            daemon::remember(dir, pid);
        }
        runtime.child = Some(child);
        self.daemons.lock().unwrap().insert(name.to_string());
        // A new daemon has passed no probe yet.
        runtime.probe.passed_through = None;
        // Its socket appears after a moment; this tick reads whatever it answers.
        tokio::time::sleep(Duration::from_millis(300)).await;
        Ok(())
    }

    /// Signs the route's node in with its auth key, at most once a minute, making the key first
    /// when the route has none it can use. The key reaches the CLI as a file readable by this
    /// user only, removed straight after.
    async fn sign_in(
        &self,
        settings: &WorkerConfig,
        dir: &Path,
        socket: &Path,
        name: &str,
        runtime: &mut Runtime,
    ) -> Result<(), Down> {
        let route = runtime.config.clone();
        if runtime
            .last_login
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
        {
            return Err(runtime
                .sign_in_failed
                .clone()
                .unwrap_or_else(|| Down::starting("the route's node is signing in")));
        }
        self.ensure_key(settings, name, &route).await?;
        runtime.last_login = Some(Instant::now());
        let key = crate::api::secrets::resolve(&self.engine, &route.key_reference(name))
            .await
            .map_err(|error| Down::at(Phase::NotSetUp, crate::api::secrets::scrub(&error)))?;
        let key_file = dir.join("auth-key");
        write_private(&key_file, &key)
            .map_err(|error| Down::starting(format!("the route's key file: {error}")))?;
        let hostname = if route.hostname.is_empty() {
            format!("iii-egress-{name}")
        } else {
            route.hostname.clone()
        };
        let result = cli(
            settings,
            socket,
            &[
                "up",
                // Every setting `up` does not name goes back to its default, as `up` requires
                // once the worker has set the exit node; the next pass sets it again.
                "--reset",
                &format!("--auth-key=file:{}", key_file.display()),
                &format!("--hostname={hostname}"),
                "--accept-dns=true",
                "--accept-routes=false",
                "--shields-up",
            ],
        )
        .await;
        let _ = std::fs::remove_file(&key_file);
        let outcome = self.signed_in(
            settings,
            name,
            &route,
            &key,
            result,
            runtime.sign_in_failures,
        );
        runtime.sign_in_failures = match &outcome {
            Err(down) if down.code != Some(ReasonCode::KeyRefused) => runtime.sign_in_failures + 1,
            _ => 0,
        };
        runtime.sign_in_failed = outcome.clone().err();
        outcome
    }

    /// What a sign-in's `up` came to.
    fn signed_in(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
        key: &str,
        result: Result<String, String>,
        failed_before: u32,
    ) -> Result<(), Down> {
        let Err(error) = result else {
            return Ok(());
        };
        let error = crate::api::secrets::scrub(&error);
        tracing::warn!(route = name, %error, "the route's node could not sign in");
        if refuses_key(&error) {
            // A key the worker made is spent, and the next attempt makes another; a key of the
            // person's needs them.
            self.key_refused(settings, name, key);
            return Err(Down::coded(
                Phase::NotSetUp,
                ReasonCode::KeyRefused,
                &route.tag,
            ));
        }
        // The daemon or the CLI, not the key: tried again, and a person is asked once it keeps
        // failing.
        Err(if failed_before + 1 >= CRASH_LOOP {
            Down::coded(Phase::NotSetUp, ReasonCode::SignInFailing, &route.tag)
        } else {
            Down::starting(format!("the route's node could not sign in: {error}"))
        })
    }

    fn publish(
        &self,
        name: &str,
        route: &RouteConfig,
        exit_node: Option<ExitNodeState>,
        down: Option<Down>,
        hint: Hint,
    ) {
        let up = down.is_none();
        let exit_node = exit_node.unwrap_or_else(|| ExitNodeState {
            name: route.exit_nodes[0].clone(),
            online: false,
            in_use: false,
        });
        // A pass opens the gate itself, checked against the bus (`Gate::open_if`); here it only
        // ever closes.
        if !up && let Some(bound) = self.gates.lock().unwrap().get(name) {
            bound.gate.shut();
        }
        let mut states = self.states.write().unwrap();
        let previous = states.get(name);
        let since = match previous {
            Some(p) if p.up == up => p.since,
            _ => now_unix(),
        };
        let order = |node: &str| route.exit_nodes.iter().position(|n| n == node);
        let cause = match previous {
            None => Cause::Started,
            Some(p) if p.exit_node.name != exit_node.name => {
                if hint.outside {
                    Cause::Outside
                } else if hint.by_hand {
                    Cause::ByHand
                } else if order(&exit_node.name) < order(&p.exit_node.name) {
                    Cause::SwitchedBack
                } else {
                    Cause::SwitchedOver
                }
            }
            Some(p) if p.up && !up => {
                if hint.probe_failed {
                    Cause::ProbeFailed
                } else if hint.outside {
                    Cause::Outside
                } else {
                    Cause::ExitNodeDown
                }
            }
            Some(p) if !p.up && up => Cause::ExitNodeBack,
            Some(_) if hint.outside => Cause::Outside,
            Some(p) => p.cause,
        };
        let next = RouteState {
            route: name.to_string(),
            up,
            daemon: self.daemons.lock().unwrap().contains(name),
            // A bad name is not repeated back; the reason says what is wrong with it.
            account: Some(route.account.clone())
                .filter(|a| !a.is_empty() && config::valid_account(a)),
            state: down.as_ref().map_or(Phase::Up, |d| d.phase),
            reason_code: down.as_ref().and_then(|d| d.code),
            reason: down.map(|d| d.reason),
            listening: listening(self.gates.lock().unwrap().get(name), route),
            proxy: proxy_url(route.socks5_port),
            http_proxy: (route.http_port != 0)
                .then(|| format!("http://127.0.0.1:{}", route.http_port)),
            exit_node,
            cause,
            since,
        };
        if previous == Some(&next) {
            return;
        }
        states.insert(name.to_string(), next.clone());
        drop(states);
        // The account is the person's own label: on the page and in status, never in the event.
        (self.emit)(RouteState {
            account: None,
            ..next
        });
    }

    async fn exit_endpoints(
        &self,
        name: &str,
        exit: &str,
    ) -> Result<Vec<std::net::IpAddr>, String> {
        let settings = self.settings();
        let socket = settings
            .egress
            .state_root()
            .join(name)
            .join("tailscaled.sock");
        let text = cli(&settings, &socket, &["status", "--json"])
            .await
            .map_err(|_| "route daemon unavailable".to_string())?;
        let raw: Value =
            serde_json::from_str(&text).map_err(|_| "invalid daemon status".to_string())?;
        let status = parse_status(&raw);
        if status.backend_state != "Running"
            || !settings
                .egress
                .routes
                .get(name)
                .is_some_and(|route| status.has_route_tag(&route.tag))
            || status.peers.iter().filter(|p| p.in_use).count() != 1
            || !decide::find_peer(&status, exit)
                .is_some_and(|p| p.online && p.exit_option && p.in_use)
        {
            return Err("the selected exit node is no longer in use".into());
        }
        // Without the map only the connection's own address can prove the exit.
        let netmap = cli(&settings, &socket, &["debug", "netmap"])
            .await
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        Ok(exit_address::exit_endpoints(&raw, netmap.as_ref()))
    }

    /// A client that sends everything through the route's gate.
    pub fn client_for(&self, port: u16) -> Result<reqwest::Client, String> {
        let mut cached = self.http.lock().unwrap();
        if let Some((p, client)) = cached.as_ref()
            && *p == port
        {
            return Ok(client.clone());
        }
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(proxy_url(port)).map_err(|e| format!("api_error: {e}"))?)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("api_error: {e}"))?;
        *cached = Some((port, client.clone()));
        Ok(client)
    }
}

/// Runs the CLI against one route's daemon. `Err` carries what it printed.
async fn cli(settings: &WorkerConfig, socket: &Path, args: &[&str]) -> Result<String, String> {
    let output = tokio::time::timeout(
        Duration::from_millis(settings.command_timeout_ms),
        Command::new(&settings.tailscale_binary)
            .arg(format!("--socket={}", socket.display()))
            .args(args)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "the Tailscale CLI timed out".to_string())?
    .map_err(|error| format!("could not run the Tailscale CLI: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if output.status.success() {
        Ok(stdout)
    } else if !stdout.trim().is_empty() {
        Err(stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn backoff(failures: u32) -> Duration {
    Duration::from_secs((1u64 << failures.min(6)).min(60))
}

fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private(path: &PathBuf, value: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(value.as_bytes())
}

#[cfg(test)]
mod refusal_tests {
    use super::refuses_key;

    #[test]
    fn only_a_refused_key_reads_as_one() {
        for refused in [
            "backend error: invalid key: API key does not exist",
            "backend error: invalid key: API key kAbc123CNTRL not valid",
            "backend error: invalid key: unable to validate API key",
        ] {
            assert!(refuses_key(refused), "{refused}");
        }
        for other in [
            "failed to connect to local tailscaled; it doesn't appear to be running",
            "timeout waiting for Tailscale service to enter a Running state",
            "the Tailscale CLI timed out",
        ] {
            assert!(!refuses_key(other), "{other}");
        }
    }
}
