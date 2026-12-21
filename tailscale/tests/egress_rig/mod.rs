//! The egress rig: a `tailscaled` stand-in that serves a SOCKS5 proxy
//! (`tests/egress_fakes/tailscaled`), a CLI that answers from a status file the test writes
//! (`tests/egress_fakes/tailscale`), the engine's secrets in memory, the check page and the admin
//! API on loopback. The gate between caller and daemon is the real one.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::json;
use tailscale::config::WorkerConfig;
use tailscale::egress::config::{OnDown, RouteConfig};
use tailscale::egress::functions::{self, RouteInput};
use tailscale::egress::{Egress, RouteState};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub fn fakes() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/egress_fakes")
}

/// Waits up to five seconds for a stand-in to write `file`, then reads it.
pub async fn read_when_written(file: PathBuf) -> String {
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&file) {
            return text;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{} was never written", file.display());
}

/// A free port below the ephemeral range, which the worker's daemons draw their own ports
/// from: a route's port released during a restart must not be handed to another test.
pub fn route_port() -> u16 {
    static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let base = 20_000 + (std::process::id() % 500) as u16 * 20;
    loop {
        let port = base + NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 10_000;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub struct Rig {
    pub egress: Arc<Egress>,
    pub config: tailscale::config::SharedConfig,
    pub events: Arc<Mutex<Vec<RouteState>>>,
    pub dir: PathBuf,
    pub root: PathBuf,
    pub port: u16,
    pub engine: crate::stand_in::Shared,
    pub check: MockServer,
    /// The tailnet admin API: nothing answers until a test mounts it.
    pub admin: MockServer,
}

pub async fn rig(on_down: OnDown, exit_nodes: &[&str]) -> Rig {
    rig_with(on_down, exit_nodes, |_| {}).await
}

pub async fn rig_with(
    on_down: OnDown,
    exit_nodes: &[&str],
    configure: impl FnOnce(&mut RouteConfig),
) -> Rig {
    crate::stand_in::allow_loopback();
    let check = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(ResponseTemplate::new(200).set_body_string("198.51.100.7\n"))
        .mount(&check)
        .await;
    // A folder per rig: a port number freed by one test can be handed to the next.
    static RIGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let rig_number = RIGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("ts-egress-{}-{rig_number}", std::process::id()));
    let port = route_port();
    let mut config = WorkerConfig {
        tailscale_binary: fakes().join("tailscale").display().to_string(),
        ..WorkerConfig::default()
    };
    config.egress.tailscaled_binary = fakes().join("tailscaled").display().to_string();
    config.egress.state_dir = root.display().to_string();
    config.egress.check_url = format!("{}/ip", check.uri());
    // Never the real admin API: a stand-in on loopback, which answers what a test mounts.
    let admin = MockServer::start().await;
    config.api.base_url = admin.uri();
    let mut route = RouteConfig {
        exit_nodes: exit_nodes.iter().map(|n| n.to_string()).collect(),
        on_down,
        socks5_port: port,
        auth_key: "secret://HOME_EGRESS_KEY".into(),
        ..RouteConfig::default()
    };
    configure(&mut route);
    config.egress.routes.insert("home".into(), route);
    config.validate().unwrap();
    let engine: crate::stand_in::Shared = Arc::new(Mutex::new(crate::stand_in::Engine::default()));
    engine.lock().unwrap().secrets.insert(
        "HOME_EGRESS_KEY".into(),
        ("tskey-auth-home-SECRET".into(), vec!["tailscale".into()]),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let shared = config.into_shared();
    let egress = Arc::new(Egress::new(
        shared.clone(),
        crate::stand_in::engine(engine.clone()),
        Arc::new(move |state| sink.lock().unwrap().push(state)),
    ));
    Rig {
        egress,
        config: shared,
        events,
        dir: root.join("home"),
        root,
        port,
        engine,
        check,
        admin,
    }
}

/// Writes what the route's daemon reports, then gives its bus a moment to tell the worker.
pub async fn write_status(dir: &Path, peers: &[(&str, bool, bool)]) {
    let mut map = serde_json::Map::new();
    for (i, (name, online, in_use)) in peers.iter().enumerate() {
        map.insert(
            format!("nodekey:{i}"),
            json!({"HostName": name, "DNSName": format!("{name}.example.ts.net."),
                   "TailscaleIPs": [format!("100.64.0.{}", i + 1)],
                   "Online": online, "ExitNodeOption": true, "ExitNode": in_use}),
        );
    }
    write_state(
        dir,
        json!({"BackendState": "Running", "Self": {"ID": "nRoute", "Tags": ["tag:egress"]}, "Peer": map}),
    );
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
}

/// Replaces `status.json` in one step, so no reader sees half of it.
pub fn write_state(dir: &Path, state: serde_json::Value) {
    let next = dir.join("status.json.next");
    std::fs::write(&next, state.to_string()).unwrap();
    std::fs::rename(next, dir.join("status.json")).unwrap();
}

/// Whether the route's port carried a SOCKS5 greeting through to the daemon's proxy.
pub async fn gate_forwards(port: u16) -> bool {
    let Ok(mut stream) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else {
        return false;
    };
    if stream.write_all(&[5, 1, 0]).await.is_err() {
        return false;
    }
    let mut reply = [0u8; 2];
    matches!(
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            stream.read_exact(&mut reply)
        )
        .await,
        Ok(Ok(_))
    ) && reply == [5, 0]
}

pub fn status(rig: &Rig) -> RouteState {
    functions::status(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .unwrap()
}

/// Ticks until the route's state passes `done`, for up to ten seconds.
pub async fn tick_until(
    rig: &Rig,
    pause_ms: u64,
    done: impl Fn(&RouteState) -> bool,
) -> RouteState {
    for _ in 0..(10_000 / pause_ms) {
        rig.egress.tick().await;
        if let Some(state) = rig.egress.state("home")
            && done(&state)
        {
            return state;
        }
        tokio::time::sleep(std::time::Duration::from_millis(pause_ms)).await;
    }
    panic!(
        "the route never reached the state: {:?}",
        rig.egress.state("home")
    );
}

/// Signs the route in and brings it up through `home`, in use and online.
pub async fn bring_up(rig: &Rig, peers: &[(&str, bool, bool)]) {
    start(rig).await;
    write_status(&rig.dir, peers).await;
    rig.egress.tick().await;
}

/// Passes until the route's daemon has started, and returns its arguments. A pass that could
/// not start it is retried by the next, as the worker does: on macOS a process another test
/// starts at that moment can inherit a just-closed listener for a while.
pub async fn start(rig: &Rig) -> String {
    let started = rig.dir.join("tailscaled.args");
    // Started, and the worker follows its bus (a watch that begins closes the gate once).
    let watched = rig.dir.join("bus.connected");
    for _ in 0..100 {
        rig.egress.tick().await;
        for _ in 0..25 {
            if watched.exists()
                && let Ok(args) = std::fs::read_to_string(&started)
            {
                return args;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
    panic!("the daemon never started: {:?}", rig.egress.state("home"));
}
