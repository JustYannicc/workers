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
//! gate, so nothing a caller sends leaves directly. The gate's ports are the worker's from the
//! moment the route is defined ([`listeners`]), so no other local process can take them first.

pub mod assignments;
pub mod config;
mod connect;
mod daemon;
pub mod decide;
pub mod direct;
pub mod exit_address;
mod fallback;
pub mod functions;
mod gate;
pub mod listeners;
pub mod proxy;
pub mod routes;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::task::JoinHandle;

use self::assignments::sync::LaunchFile;
use self::config::RouteConfig;
use self::decide::{OnlineSince, Status, choose, parse_status};
use self::fallback::{Fallbacks, Kind, Recovery};
use self::gate::{Gate, Upstream};
use self::listeners::{Listeners, Listening};
use crate::api::EngineCall;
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
    /// Why the route is not up.
    pub reason: Option<String>,
    /// The route's SOCKS5 proxy (`socks5h`: the route's node resolves names, through the exit
    /// node when it offers DNS).
    pub proxy: String,
    /// The route's HTTP proxy, when it has one.
    pub http_proxy: Option<String>,
    /// Whether the worker holds the route's ports and accepts on them now. It binds them as soon
    /// as the route is defined, so a program pointed at `proxy` reaches this worker's gate and
    /// nothing else; `reason` says why when it could not.
    pub listening: Listening,
    /// The exit node the route uses or is waiting for.
    pub exit_node: ExitNodeState,
    /// What caused the last change.
    pub cause: Cause,
    /// Unix seconds since `up` last changed.
    pub since: u64,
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

/// Publishes a change of a route (the `tailscale::egress::on-changed` event).
pub type Emit = Arc<dyn Fn(RouteState) + Send + Sync>;

struct Runtime {
    config: RouteConfig,
    child: Option<daemon::Daemon>,
    /// The daemon's own SOCKS5 port, behind the gate.
    inner_port: u16,
    /// The daemon's own HTTP proxy port, behind the HTTP gate.
    inner_http_port: Option<u16>,
    /// The route's state folder and daemon binary when it started; a change restarts it.
    dir: PathBuf,
    binary: String,
    gate: Arc<Gate>,
    /// The watch on the daemon's bus.
    tasks: Vec<JoinHandle<()>>,
    /// An exit node chosen with `tailscale::egress::use`, and until when.
    by_hand: Option<(String, Instant)>,
    /// The exit node this worker last set on the daemon.
    last_set: Option<String>,
    probe: Probe,
    next_start: Instant,
    failures: u32,
    last_login: Option<Instant>,
    online_since: OnlineSince,
}

impl Runtime {
    /// Closes the gate (cutting what it forwards) and stops the bus watch, waiting for it to end
    /// until `until` at most, and hands over the daemon for the caller to stop
    /// ([`daemon::stop_all`]). The gate's ports stay with [`Listeners`].
    async fn close(mut self, until: tokio::time::Instant) -> Option<daemon::Daemon> {
        self.gate.close();
        let tasks = std::mem::take(&mut self.tasks);
        for task in &tasks {
            task.abort();
        }
        for task in tasks {
            let _ = tokio::time::timeout_at(until, task).await;
        }
        self.child.take()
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

/// A running route's gate and the daemon's own proxy ports behind it.
struct Behind {
    gate: Arc<Gate>,
    socks5: u16,
    http: Option<u16>,
}

pub struct Egress {
    config: SharedConfig,
    engine: EngineCall,
    emit: Emit,
    runtimes: tokio::sync::Mutex<HashMap<String, Runtime>>,
    states: Arc<RwLock<BTreeMap<String, RouteState>>>,
    http: Mutex<Option<(u16, reqwest::Client)>>,
    /// Routes waiting for their auth key: when it was last looked for, and why it was not there.
    waiting: Mutex<HashMap<String, (Instant, String)>>,
    /// Each running route's gate: open while the route is up. Closing it, or dropping it with
    /// the route, also cuts every connection the gate forwards.
    gates: Arc<Mutex<HashMap<String, Behind>>>,
    /// The routes whose `tailscaled` runs.
    daemons: Mutex<std::collections::HashSet<String>>,
    /// The launcher's file of assignments, kept in step with the settings.
    launch: LaunchFile,
    /// Routes held back by the last pass, with why: a port of theirs is still kept for another
    /// route or gate.
    held: Mutex<BTreeMap<String, String>>,
    /// The fallback gates of routes used with `on_down: direct`.
    fallbacks: Fallbacks,
    /// Every defined route's gate ports, held whether or not the route runs.
    listeners: Listeners,
    /// Each route's count of recoveries, raised by its gate each time it goes from closed to
    /// open: the fallback gates cut what they sent straight out while it was closed.
    recoveries: Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<u64>>>>,
    /// Starts a pass now, after the settings changed.
    wake: tokio::sync::Notify,
    /// Held for the whole of a pass, so [`Egress::shutdown`] knows when one under way has ended.
    passes: tokio::sync::Mutex<()>,
    /// Set by [`Egress::shutdown`]: a pass under way ends at its next wait, and no pass runs and
    /// no daemon starts from then on.
    stopping: tokio::sync::watch::Sender<bool>,
    /// The loop [`Egress::spawn`] started, and the pass it runs now.
    looping: Mutex<Option<JoinHandle<()>>>,
    pass: Mutex<Option<tokio::task::AbortHandle>>,
    /// Starts the routes' daemons so they do not outlive the worker.
    spawner: daemon::Spawner,
}

/// How long [`Egress::shutdown`] waits for a cancelled pass to let go of the routes before it
/// stops every daemon the worker started by its pid instead ([`daemon::stop_listed`]). Then come
/// [`daemon::GRACE`] and [`daemon::REAP`] for the daemons, either way, so a shutdown takes at
/// most [`SHUTDOWN_BOUND`]: five seconds. The worker then gives its engine connection up to
/// [`crate::ENGINE_GOODBYE`] to close, so it exits within [`crate::STOP_BOUND`] of a stop
/// signal, six seconds, inside a supervisor's usual ten.
const PASS_END: Duration = Duration::from_secs(1);

/// How long a route stopped by a pass waits for its bus watch, aborted, to end.
const TASK_END: Duration = Duration::from_secs(1);

/// The longest [`Egress::shutdown`] takes: [`PASS_END`] for the passes to end, then
/// [`daemon::GRACE`] and [`daemon::REAP`] for the daemons.
pub const SHUTDOWN_BOUND: Duration = PASS_END
    .saturating_add(daemon::GRACE)
    .saturating_add(daemon::REAP);

/// How long the route daemons being stopped have, together, after SIGTERM before they are killed.
pub const DAEMON_GRACE: Duration = daemon::GRACE;

/// SIGKILLs every route daemon this worker started and has not reaped, and ends the process with
/// `code` at once: for a second stop signal, which does not wait for the orderly stop.
pub fn kill_daemons_and_exit(code: i32) -> ! {
    daemon::kill_listed_and_exit(code)
}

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
            config,
            engine,
            emit,
            runtimes: tokio::sync::Mutex::new(HashMap::new()),
            states: Arc::new(RwLock::new(BTreeMap::new())),
            http: Mutex::new(None),
            waiting: Mutex::new(HashMap::new()),
            gates: Arc::new(Mutex::new(HashMap::new())),
            daemons: Mutex::new(std::collections::HashSet::new()),
            launch: LaunchFile::new(assignments::file::path()),
            held: Mutex::new(BTreeMap::new()),
            fallbacks: Fallbacks::default(),
            listeners: Listeners::default(),
            recoveries: Mutex::new(HashMap::new()),
            wake: tokio::sync::Notify::new(),
            passes: tokio::sync::Mutex::new(()),
            stopping: tokio::sync::watch::channel(false).0,
            looping: Mutex::new(None),
            pass: Mutex::new(None),
            spawner: daemon::Spawner::default(),
        }
    }

    /// Writes the launcher's file at `path` instead of where the environment says.
    pub fn with_assignments_file(mut self, path: PathBuf) -> Self {
        self.launch.set_path(path);
        self
    }

    /// Asks Compose for restarts through `restart`, with its own timeout, instead of an ordinary
    /// engine call.
    pub fn with_restart(mut self, restart: assignments::sync::RestartCall) -> Self {
        self.launch.set_restart(restart);
        self
    }

    /// Raises `tailscale::egress::on-assignment-changed` through `emit` for every change that
    /// loosens a worker's routing.
    pub fn with_loosened(mut self, emit: assignments::loosened::Emit) -> Self {
        self.launch.set_loosened(emit);
        self
    }

    /// Notes who changed `worker`'s assignment to `after` (`None`: removed), once the change is
    /// stored, for the event exactly that change may raise.
    pub(crate) fn note_caller(
        &self,
        worker: &str,
        caller: Option<String>,
        after: Option<assignments::Assignment>,
    ) {
        self.launch.callers.note(worker, caller, after);
    }

    /// Where the launcher's file is written.
    pub fn assignments_file(&self) -> &Path {
        self.launch.path()
    }

    /// The workers whose way out changed and whose restart has not happened yet.
    pub fn pending_restarts(&self) -> Vec<String> {
        self.launch.pending()
    }

    /// The gate ports `route` may not be given in `role` now: those the assignments file gives
    /// another route or role, those retired from another route or role, and those running
    /// launchers relay to for another ([`assignments::retired`]). `Err`, naming why, while that
    /// cannot be known: then no port is handed out.
    pub fn reserved_ports(
        &self,
        route: &str,
        role: assignments::retired::Role,
    ) -> Result<std::collections::HashSet<u16>, String> {
        self.launch
            .reserved_ports(route, role)
            .map(|ports| ports.into_iter().collect())
    }

    /// Why `route` is held back from running, if it is ([`LaunchFile::held_back`]), as the last
    /// pass found.
    pub fn held_back(&self, route: &str) -> Option<String> {
        self.held.lock().unwrap().get(route).cloned()
    }

    /// Waits for the restarts a pass started, if any are under way.
    pub async fn restarts_settled(&self) {
        self.launch.settled().await;
    }

    /// Starts a pass now: the settings changed.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// A route's way through its daemon, for its own gates and its fallback gates.
    fn upstream(&self, route: &str, kind: Kind) -> Upstream {
        let gates = self.gates.clone();
        let route = route.to_string();
        Arc::new(move || {
            let gates = gates.lock().unwrap();
            let behind = gates.get(&route)?;
            let port = match kind {
                Kind::Socks5 => Some(behind.socks5),
                Kind::Http => behind.http,
            }?;
            Some((behind.gate.subscribe(), port))
        })
    }

    /// The route's count of recoveries, which its gate raises.
    fn recoveries(&self, route: &str) -> Arc<tokio::sync::watch::Sender<u64>> {
        self.recoveries
            .lock()
            .unwrap()
            .entry(route.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::watch::channel(0).0))
            .clone()
    }

    /// The route's count of recoveries, for its fallback gates.
    fn recovery(&self, route: &str) -> Recovery {
        self.recoveries(route).subscribe()
    }

    /// Whether the worker holds the route's ports now, at the ports its settings name.
    fn listening(&self, name: &str, route: &RouteConfig) -> Listening {
        self.listeners
            .listening(name, route.socks5_port, route.http_port)
    }

    pub fn state(&self, route: &str) -> Option<RouteState> {
        let mut state = self.states.read().unwrap().get(route).cloned()?;
        if let Some(config) = self.settings().egress.routes.get(route) {
            state.listening = self.listening(route, config);
        }
        // Routed workers send through the HTTP port as much as the SOCKS5 one.
        if state.up && (!state.listening.socks || state.listening.http == Some(false)) {
            state.up = false;
            state.reason = Some("the worker does not hold the route's ports now".to_string());
        }
        // Up with its gate closed: the bus closed it since the last pass, or passes stopped
        // renewing its lease. Either way nothing goes through it.
        if state.up
            && !self
                .gates
                .lock()
                .unwrap()
                .get(route)
                .is_some_and(|behind| behind.gate.is_open())
        {
            state.up = false;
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

    pub fn settings(&self) -> WorkerConfig {
        (**self.config.load()).clone()
    }

    /// Runs [`Egress::tick`] every `egress.check_seconds`, until [`Egress::shutdown`].
    pub fn spawn(self: &Arc<Self>) {
        if self.stopping() {
            return;
        }
        let egress = self.clone();
        let looping = tokio::spawn(async move {
            loop {
                // A pass that panics ends that pass, not the loop; gates it did not renew close
                // when their lease runs out.
                let pass = egress.clone();
                let running = tokio::spawn(async move { pass.tick().await });
                *egress.pass.lock().unwrap() = Some(running.abort_handle());
                let outcome = running.await;
                egress.pass.lock().unwrap().take();
                match outcome {
                    Err(error) if error.is_panic() => {
                        tracing::error!(%error, "an egress pass failed")
                    }
                    Err(_) => return,
                    Ok(()) => {}
                }
                let seconds = egress.config.load().egress.check_seconds.max(1);
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(seconds)) => {}
                    _ = egress.wake.notified() => {}
                }
            }
        });
        if let Some(previous) = self.looping.lock().unwrap().replace(looping) {
            previous.abort();
        }
    }

    /// Whether [`Egress::shutdown`] has begun.
    pub fn stopping(&self) -> bool {
        *self.stopping.borrow()
    }

    /// Stops every route for good, before the worker exits: the pass loop and any pass under
    /// way (whoever started it, cut at its next wait: a probe, a CLI call, an engine call), every
    /// route's gate and fallback gates (cutting what they forward), every bus watch, and every
    /// daemon (SIGTERM to all at once, SIGKILL to those still running after [`daemon::GRACE`],
    /// reaped, their pidfiles gone), and lets go of the gates' ports. It takes at most
    /// [`SHUTDOWN_BOUND`], whatever is running, a pass stuck outside an await included: then
    /// the daemons are stopped by their pids. No pass runs and no daemon starts after it. A
    /// second call does nothing.
    pub async fn shutdown(&self) {
        if !self
            .stopping
            .send_if_modified(|stopping| !std::mem::replace(stopping, true))
        {
            return;
        }
        // The loop, the passes and the routes' own tasks share PASS_END.
        let passes_end = tokio::time::Instant::now() + PASS_END;
        let looping = self.looping.lock().unwrap().take();
        if let Some(looping) = looping {
            looping.abort();
            let _ = tokio::time::timeout_at(passes_end, looping).await;
        }
        if let Some(pass) = self.pass.lock().unwrap().take() {
            pass.abort();
        }
        // Every pass has been told to stop; each lets go of the routes at its next wait.
        let routes = tokio::time::timeout_at(passes_end, async {
            let passes = self.passes.lock().await;
            (passes, self.runtimes.lock().await)
        })
        .await;
        let mut daemons = Vec::new();
        match routes {
            Ok((_passes, mut runtimes)) => {
                self.gates.lock().unwrap().clear();
                for (name, runtime) in runtimes.drain() {
                    self.daemons.lock().unwrap().remove(&name);
                    daemons.extend(runtime.close(passes_end).await);
                }
                daemon::stop_all(daemons).await;
            }
            Err(_) => {
                tracing::error!(
                    "an egress pass did not end in time; stopping every route daemon by its pid"
                );
                // The stuck pass still holds the routes, so nothing else closes their gates.
                for behind in std::mem::take(&mut *self.gates.lock().unwrap()).into_values() {
                    behind.gate.close();
                }
                daemon::stop_listed().await;
            }
        }
        // A pass stuck outside an await may hold the fallback gates' lock: they are then left
        // to go with the process, not waited for. The gates' tasks, aborted, are waited for
        // until the daemons' own bound at most, so the shutdown stays within SHUTDOWN_BOUND.
        let gates_end = passes_end + daemon::GRACE + daemon::REAP;
        self.fallbacks.shutdown(gates_end).await;
        self.listeners.shutdown(gates_end).await;
        tracing::info!("egress routes stopped");
    }

    /// One pass over every route: start what should run, stop what should not,
    /// read each daemon, steer its exit node, and publish what changed. A pass under way when
    /// [`Egress::shutdown`] begins ends at its next wait.
    pub async fn tick(&self) {
        let mut stopping = self.stopping.subscribe();
        tokio::select! {
            biased;
            _ = stopping.wait_for(|stopping| *stopping) => {}
            () = self.pass() => {}
        }
    }

    async fn pass(&self) {
        let _pass = self.passes.lock().await;
        if self.stopping() {
            return;
        }
        let mut settings = self.settings();
        // A route one of whose ports is still kept for another route or gate does not run this
        // pass, as if it were not in the settings, and says why.
        let held = self.launch.held_back(&settings.egress);
        let held_routes: Vec<(String, RouteConfig)> = held
            .keys()
            .filter_map(|name| settings.egress.routes.remove_entry(name))
            .collect();
        if !held.is_empty() {
            tracing::warn!(?held, "egress routes held back");
        }
        *self.held.lock().unwrap() = held.clone();
        self.launch
            .sync(&settings.egress, &held, &self.engine)
            .await;
        self.fallbacks
            .reconcile(
                &settings.egress,
                |route, kind| self.upstream(route, kind),
                |route| self.recovery(route),
            )
            .await;
        let mut runtimes = self.runtimes.lock().await;
        let restarted: Vec<String> = runtimes
            .iter()
            .filter(|(name, runtime)| {
                settings
                    .egress
                    .routes
                    .get(*name)
                    .map(RouteConfig::daemon_view)
                    != Some(runtime.config.daemon_view())
                    || runtime.dir != settings.egress.state_root().join(name)
                    || runtime.binary != settings.egress.tailscaled_binary
            })
            .map(|(name, _)| name.clone())
            .collect();
        let mut stopped = Vec::new();
        for name in &restarted {
            // Its gate closes before a new runtime opens another; its ports stay held.
            self.gates.lock().unwrap().remove(name);
            self.daemons.lock().unwrap().remove(name);
            if let Some(runtime) = runtimes.remove(name) {
                stopped.extend(runtime.close(tokio::time::Instant::now() + TASK_END).await);
            }
        }
        // All at once: one grace for them all, not one each.
        daemon::stop_all(stopped).await;
        // Every defined route's ports, before any route starts: held from now on, closed until
        // its gate opens. Ports of removed routes, or old ports of changed ones, go.
        self.listeners
            .reconcile(&settings.egress, |route, kind| self.upstream(route, kind))
            .await;
        {
            let mut states = self.states.write().unwrap();
            states.retain(|name, _| {
                settings.egress.routes.contains_key(name) || held.contains_key(name)
            });
            // A route whose settings changed starts over: down until its new daemon has its exit
            // node, so the new gate never forwards on the old daemon's word.
            for name in &restarted {
                if let Some(state) = states.get_mut(name)
                    && (state.up || state.daemon)
                {
                    // Its daemon went with its runtime.
                    state.daemon = false;
                    state.up = false;
                    state.reason =
                        Some("the route's settings changed; it is starting again".to_string());
                    state.since = now_unix();
                    (self.emit)(state.clone());
                }
            }
        }
        for (name, route) in &held_routes {
            self.publish(
                name,
                route,
                None,
                false,
                held.get(name).cloned(),
                Hint::default(),
            );
        }
        for (name, route) in &settings.egress.routes {
            if !runtimes.contains_key(name) {
                // A route whose ports are not all the worker's never opens; a later pass binds
                // them again.
                if let Some(reason) = self.listeners.failure(name) {
                    self.publish(name, route, None, false, Some(reason), Hint::default());
                    continue;
                }
                // A route whose node has never joined starts no daemon until its auth key is
                // there; its ports are held all the same.
                let joined = settings
                    .egress
                    .state_root()
                    .join(name)
                    .join("tailscaled.state")
                    .exists();
                if !joined && let Err(reason) = self.key_ready(name, route).await {
                    self.publish(name, route, None, false, Some(reason), Hint::default());
                    continue;
                }
                match self.start_runtime(&settings, name, route).await {
                    Ok(runtime) => {
                        runtimes.insert(name.clone(), runtime);
                    }
                    Err(reason) => {
                        self.publish(name, route, None, false, Some(reason), Hint::default());
                        continue;
                    }
                }
            }
            let runtime = runtimes.get_mut(name).expect("inserted above");
            self.step(&settings, name, runtime).await;
        }
    }

    /// Whether the route's auth key resolves, asked at most once a minute and logged only when
    /// the answer changes.
    async fn key_ready(&self, name: &str, route: &RouteConfig) -> Result<(), String> {
        let previous = self.waiting.lock().unwrap().get(name).cloned();
        if let Some((at, reason)) = &previous
            && at.elapsed() < KEY_RECHECK
        {
            return Err(reason.clone());
        }
        let outcome = if route.auth_key.is_empty() {
            Err(
                "the route's node has not joined and the route has no auth_key: nothing is started"
                    .to_string(),
            )
        } else {
            crate::api::secrets::resolve(&self.engine, &route.auth_key)
                .await
                .map(|_| ())
                .map_err(|_| {
                    format!(
                        "the route's node has not joined and its auth key {} is not available: nothing is started",
                        route.auth_key
                    )
                })
        };
        match outcome {
            Ok(()) => {
                self.waiting.lock().unwrap().remove(name);
                Ok(())
            }
            Err(reason) => {
                if previous.as_ref().map(|(_, r)| r) != Some(&reason) {
                    tracing::warn!(route = name, %reason, "egress route waits for its auth key");
                }
                self.waiting
                    .lock()
                    .unwrap()
                    .insert(name.to_string(), (Instant::now(), reason.clone()));
                Err(reason)
            }
        }
    }

    async fn start_runtime(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
    ) -> Result<Runtime, String> {
        if self.stopping() {
            return Err("the worker is stopping".to_string());
        }
        let no_port = |error: std::io::Error| format!("no port for the route's daemon: {error}");
        let inner_port = free_port().map_err(no_port)?;
        let inner_http_port = match route.http_port {
            0 => None,
            _ => Some(free_port().map_err(no_port)?),
        };
        // Closed until a pass finds the route up and its bus says the node runs.
        let dir = settings.egress.state_root().join(name);
        let gate = Gate::counting(self.recoveries(name));
        self.gates.lock().unwrap().insert(
            name.to_string(),
            Behind {
                gate: gate.clone(),
                socks5: inner_port,
                http: inner_http_port,
            },
        );
        let tasks = vec![tokio::spawn(gate::watch_bus(
            dir.join("tailscaled.sock"),
            gate.clone(),
        ))];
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
            last_login: None,
            online_since: OnlineSince::new(),
        })
    }

    async fn step(&self, settings: &WorkerConfig, name: &str, runtime: &mut Runtime) {
        let route = runtime.config.clone();
        let dir = runtime.dir.clone();
        // Taken before the daemon is read: a close by the bus watch after this point means
        // what is read below may be stale.
        let epoch = runtime.gate.epoch();
        if let Err(reason) = self.ensure_daemon(name, &dir, runtime).await {
            return self.publish(name, &route, None, false, Some(reason), Hint::default());
        }
        let socket = dir.join("tailscaled.sock");
        let status = match cli(settings, &socket, &["status", "--json"]).await {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .map(|v| parse_status(&v))
                .unwrap_or(Status {
                    backend_state: String::new(),
                    peers: vec![],
                }),
            // `status` exits non-zero while the node is not signed in; its JSON may still say so.
            Err(text) => serde_json::from_str::<Value>(&text)
                .map(|v| parse_status(&v))
                .unwrap_or(Status {
                    backend_state: String::new(),
                    peers: vec![],
                }),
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
            self.publish(
                name,
                &route,
                held.clone(),
                false,
                choice.reason,
                Hint::default(),
            );
            if status.backend_state == "NeedsLogin" {
                match self.sign_in(settings, &dir, &socket, name, runtime).await {
                    Ok(()) => {
                        // `up --reset` cleared the exit node; the next pass sets and probes it again.
                        runtime.last_set = None;
                        runtime.probe.passed_through = None;
                    }
                    Err(reason) => {
                        self.publish(name, &route, held, false, Some(reason), Hint::default())
                    }
                }
            }
            return;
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
        let (mut up, mut reason) = (choice.up, choice.reason);
        let mut probe_failed = false;
        if route.probe_seconds > 0 && up {
            probe_failed = self
                .probe(settings, &route, &choice.node, runtime, now)
                .await;
            if runtime.probe.passed_through.as_deref() != Some(choice.node.as_str()) {
                up = false;
                reason = Some(if probe_failed {
                    format!(
                        "exit node `{}` looks online but passes no traffic (the probe failed)",
                        choice.node
                    )
                } else {
                    format!("waiting for a probe through `{}` to pass", choice.node)
                });
            }
        }
        if up
            && !runtime.gate.open_if(
                epoch,
                gate::lease(settings.egress.check_seconds, settings.egress.routes.len()),
            )
        {
            up = false;
            reason = Some(if runtime.gate.watching() {
                "the route's node changed while it was read; reading it again".to_string()
            } else {
                "the worker does not follow the route daemon's IPN bus yet".to_string()
            });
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
            up,
            reason,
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
    ) -> Result<(), String> {
        if let Some(child) = runtime.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Ok(()),
                Ok(Some(exit)) => {
                    runtime.child = None;
                    self.daemons.lock().unwrap().remove(name);
                    runtime.failures += 1;
                    runtime.next_start = Instant::now() + backoff(runtime.failures);
                    return Err(format!(
                        "the route's daemon stopped ({exit}); starting it again"
                    ));
                }
                Err(error) => return Err(format!("the route's daemon cannot be read: {error}")),
            }
        }
        if Instant::now() < runtime.next_start {
            return Err("the route's daemon is waiting to start again".to_string());
        }
        if self.stopping() {
            return Err("the worker is stopping".to_string());
        }
        if !cfg!(unix) {
            return Err("egress routes need a Unix host: the gate follows the route's daemon over a Unix socket, so no daemon is started here".to_string());
        }
        create_private_dir(dir).map_err(|error| format!("the route's state folder: {error}"))?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("tailscaled.log"))
            .map_err(|error| format!("the route's log: {error}"))?;
        // A daemon left running by a worker that was killed holds the socket and the old proxy
        // port; stop it first, or the new one cannot start.
        daemon::stop_stale(dir).await;
        let mut command = Command::new(&runtime.binary);
        command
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
            .stderr(log);
        // Not `kill_on_drop`: a dropped [`daemon::Daemon`] kills its daemon itself.
        let child = self.spawner.spawn(dir, command).await.map_err(|error| {
            runtime.failures += 1;
            runtime.next_start = Instant::now() + backoff(runtime.failures);
            format!("could not start `{}`: {error}", runtime.binary)
        })?;
        runtime.child = Some(child);
        self.daemons.lock().unwrap().insert(name.to_string());
        // A new daemon has passed no probe yet.
        runtime.probe.passed_through = None;
        // Its socket appears after a moment; this tick reads whatever it answers.
        tokio::time::sleep(Duration::from_millis(300)).await;
        Ok(())
    }

    /// Signs the route's node in with its auth key, at most once a minute. The key reaches the
    /// CLI as a file readable by this user only, removed straight after.
    async fn sign_in(
        &self,
        settings: &WorkerConfig,
        dir: &Path,
        socket: &Path,
        name: &str,
        runtime: &mut Runtime,
    ) -> Result<(), String> {
        let route = &runtime.config;
        if route.auth_key.is_empty() {
            return Err("the route's node is not signed in: set its auth_key".to_string());
        }
        if runtime
            .last_login
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
        {
            return Err("the route's node is signing in".to_string());
        }
        runtime.last_login = Some(Instant::now());
        let key = crate::api::secrets::resolve(&self.engine, &route.auth_key).await?;
        let key_file = dir.join("auth-key");
        write_private(&key_file, &key).map_err(|error| format!("the route's key file: {error}"))?;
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
        result.map(|_| ()).map_err(|error| {
            format!(
                "the route's node could not sign in: {}",
                crate::api::secrets::scrub(&error)
            )
        })
    }

    fn publish(
        &self,
        name: &str,
        route: &RouteConfig,
        exit_node: Option<ExitNodeState>,
        up: bool,
        reason: Option<String>,
        hint: Hint,
    ) {
        let exit_node = exit_node.unwrap_or_else(|| ExitNodeState {
            name: route.exit_nodes[0].clone(),
            online: false,
            in_use: false,
        });
        // A pass opens the gate itself, checked against the bus (`Gate::open_if`); here it only
        // ever closes.
        if !up && let Some(behind) = self.gates.lock().unwrap().get(name) {
            behind.gate.shut();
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
            reason,
            proxy: proxy_url(route.socks5_port),
            http_proxy: (route.http_port != 0)
                .then(|| format!("http://127.0.0.1:{}", route.http_port)),
            listening: self.listening(name, route),
            exit_node,
            cause,
            since,
        };
        if previous == Some(&next) {
            return;
        }
        states.insert(name.to_string(), next.clone());
        drop(states);
        (self.emit)(next);
    }

    /// The public endpoints the route's own daemon shows for the exit node it uses now
    /// ([`exit_address::exit_endpoints`]).
    pub async fn exit_endpoints(&self, route: &str) -> Result<Vec<std::net::IpAddr>, String> {
        let settings = self.settings();
        let socket = settings
            .egress
            .state_root()
            .join(route)
            .join("tailscaled.sock");
        let text = cli(&settings, &socket, &["status", "--json"])
            .await
            .map_err(|error| error.chars().take(200).collect::<String>())?;
        let status = serde_json::from_str::<Value>(&text)
            .map_err(|error| format!("its status is not JSON: {error}"))?;
        Ok(exit_address::exit_endpoints(&status))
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
            .timeout(functions::check_timeout())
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
