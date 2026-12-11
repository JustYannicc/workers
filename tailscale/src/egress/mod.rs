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
pub mod decide;
pub mod functions;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

use self::config::RouteConfig;
use self::decide::{OnlineSince, Status, choose, parse_status};
use crate::api::EngineCall;
use crate::config::{SharedConfig, WorkerConfig};

/// Where a route stands, as `tailscale::egress::status` reports it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RouteState {
    /// Route name.
    pub route: String,
    /// Traffic through `proxy` leaves at the exit node now.
    pub up: bool,
    /// Why the route is not up.
    pub reason: Option<String>,
    /// The route's SOCKS5 proxy (`socks5h`: names resolve through the exit node too).
    pub proxy: String,
    /// The exit node the route uses or is waiting for.
    pub exit_node: ExitNodeState,
    /// Unix seconds since `up` last changed.
    pub since: u64,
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
    child: Option<Child>,
    /// The daemon's own SOCKS5 port, behind the gate.
    inner_port: u16,
    gate: Option<JoinHandle<()>>,
    next_start: Instant,
    failures: u32,
    last_login: Option<Instant>,
    online_since: OnlineSince,
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(gate) = self.gate.take() {
            gate.abort();
        }
        // `kill_on_drop` stops the daemon with the child handle.
    }
}

pub struct Egress {
    config: SharedConfig,
    engine: EngineCall,
    emit: Emit,
    runtimes: tokio::sync::Mutex<HashMap<String, Runtime>>,
    states: Arc<RwLock<BTreeMap<String, RouteState>>>,
    http: Mutex<Option<(u16, reqwest::Client)>>,
}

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
        }
    }

    pub fn state(&self, route: &str) -> Option<RouteState> {
        self.states.read().unwrap().get(route).cloned()
    }

    pub fn settings(&self) -> WorkerConfig {
        (**self.config.load()).clone()
    }

    /// Runs [`Egress::tick`] every `egress.check_seconds`, for the life of the worker.
    pub fn spawn(self: &Arc<Self>) {
        let egress = self.clone();
        tokio::spawn(async move {
            loop {
                egress.tick().await;
                let seconds = egress.config.load().egress.check_seconds.max(1);
                tokio::time::sleep(Duration::from_secs(seconds)).await;
            }
        });
    }

    /// One pass over every route: start what should run, stop what should not,
    /// read each daemon, steer its exit node, and publish what changed.
    pub async fn tick(&self) {
        let settings = self.settings();
        let mut runtimes = self.runtimes.lock().await;
        runtimes.retain(|name, runtime| settings.egress.routes.get(name) == Some(&runtime.config));
        self.states
            .write()
            .unwrap()
            .retain(|name, _| settings.egress.routes.contains_key(name));
        for (name, route) in &settings.egress.routes {
            if !runtimes.contains_key(name) {
                match self.start_runtime(name, route).await {
                    Ok(runtime) => {
                        runtimes.insert(name.clone(), runtime);
                    }
                    Err(reason) => {
                        self.publish(name, route, None, false, Some(reason));
                        continue;
                    }
                }
            }
            let runtime = runtimes.get_mut(name).expect("inserted above");
            self.step(&settings, name, runtime).await;
        }
    }

    async fn start_runtime(&self, name: &str, route: &RouteConfig) -> Result<Runtime, String> {
        let listener = TcpListener::bind(("127.0.0.1", route.socks5_port))
            .await
            .map_err(|error| {
                format!(
                    "the route's port {} is not free: {error}",
                    route.socks5_port
                )
            })?;
        let inner_port =
            free_port().map_err(|error| format!("no port for the route's daemon: {error}"))?;
        let gate = tokio::spawn(gate(
            listener,
            name.to_string(),
            inner_port,
            self.states.clone(),
        ));
        Ok(Runtime {
            config: route.clone(),
            child: None,
            inner_port,
            gate: Some(gate),
            next_start: Instant::now(),
            failures: 0,
            last_login: None,
            online_since: OnlineSince::new(),
        })
    }

    async fn step(&self, settings: &WorkerConfig, name: &str, runtime: &mut Runtime) {
        let route = runtime.config.clone();
        let dir = settings.egress.state_root().join(name);
        if let Err(reason) = self.ensure_daemon(settings, &dir, runtime).await {
            return self.publish(name, &route, None, false, Some(reason));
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
        if status.backend_state == "NeedsLogin"
            && let Err(reason) = self.sign_in(settings, &dir, &socket, name, runtime).await
        {
            return self.publish(name, &route, None, false, Some(reason));
        }
        let current = status
            .peers
            .iter()
            .find(|p| p.in_use)
            .and_then(|p| route.exit_nodes.iter().find(|n| p.is(n)).cloned());
        let choice = choose(
            &route,
            &status,
            current.as_deref(),
            &mut runtime.online_since,
            Instant::now(),
        );
        if status.backend_state == "Running" && current.as_deref() != Some(choice.node.as_str()) {
            let peer = status.peers.iter().find(|p| p.is(&choice.node));
            // Point the node at the chosen exit node only when it can take it: setting an exit
            // node the node does not know fails. Until then the route stays down.
            if peer.is_some_and(|p| p.exit_option) {
                let flag = format!("--exit-node={}", choice.node);
                if let Err(error) = cli(
                    settings,
                    &socket,
                    &["set", &flag, "--exit-node-allow-lan-access=false"],
                )
                .await
                {
                    tracing::warn!(route = name, %error, "could not set the route's exit node");
                }
            }
        }
        let peer = status.peers.iter().find(|p| p.is(&choice.node));
        self.publish(
            name,
            &route,
            Some(ExitNodeState {
                name: choice.node.clone(),
                online: peer.is_some_and(|p| p.online),
                in_use: peer.is_some_and(|p| p.in_use),
            }),
            choice.up,
            choice.reason,
        );
    }

    /// Starts the route's daemon when it is not running, with a growing pause after failures.
    async fn ensure_daemon(
        &self,
        settings: &WorkerConfig,
        dir: &Path,
        runtime: &mut Runtime,
    ) -> Result<(), String> {
        if let Some(child) = runtime.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Ok(()),
                Ok(Some(exit)) => {
                    runtime.child = None;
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
        create_private_dir(dir).map_err(|error| format!("the route's state folder: {error}"))?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("tailscaled.log"))
            .map_err(|error| format!("the route's log: {error}"))?;
        let child = Command::new(&settings.egress.tailscaled_binary)
            .arg("--tun=userspace-networking")
            .arg(format!("--statedir={}", dir.display()))
            .arg(format!(
                "--socket={}",
                dir.join("tailscaled.sock").display()
            ))
            .arg("--port=0")
            .arg(format!("--socks5-server=127.0.0.1:{}", runtime.inner_port))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                runtime.failures += 1;
                runtime.next_start = Instant::now() + backoff(runtime.failures);
                format!(
                    "could not start `{}`: {error}",
                    settings.egress.tailscaled_binary
                )
            })?;
        runtime.child = Some(child);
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
    ) {
        let exit_node = exit_node.unwrap_or_else(|| ExitNodeState {
            name: route.exit_nodes[0].clone(),
            online: false,
            in_use: false,
        });
        let mut states = self.states.write().unwrap();
        let previous = states.get(name);
        let since = match previous {
            Some(p) if p.up == up => p.since,
            _ => now_unix(),
        };
        let next = RouteState {
            route: name.to_string(),
            up,
            reason,
            proxy: proxy_url(route.socks5_port),
            exit_node,
            since,
        };
        if previous == Some(&next) {
            return;
        }
        states.insert(name.to_string(), next.clone());
        drop(states);
        (self.emit)(next);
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

/// Forwards each connection to the daemon's own proxy while the route is up; refuses it otherwise.
async fn gate(
    listener: TcpListener,
    route: String,
    inner_port: u16,
    states: Arc<RwLock<BTreeMap<String, RouteState>>>,
) {
    loop {
        let Ok((mut client, _)) = listener.accept().await else {
            continue;
        };
        let up = states.read().unwrap().get(&route).is_some_and(|s| s.up);
        if !up {
            drop(client);
            continue;
        }
        tokio::spawn(async move {
            if let Ok(mut inner) = TcpStream::connect(("127.0.0.1", inner_port)).await {
                let _ = tokio::io::copy_bidirectional(&mut client, &mut inner).await;
            }
        });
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
