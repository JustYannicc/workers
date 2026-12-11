//! Egress routes end to end against stand-ins: a `tailscaled` that serves a SOCKS5 proxy
//! (`tests/egress_fakes/tailscaled`), a CLI that answers from a status file the test writes
//! (`tests/egress_fakes/tailscale`), the engine's secrets in memory, and the check page on
//! loopback. The gate between caller and daemon is the real one.

mod stand_in;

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

fn fakes() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/egress_fakes")
}

/// Waits up to five seconds for a stand-in to write `file`, then reads it.
async fn read_when_written(file: PathBuf) -> String {
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&file) {
            return text;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{} was never written", file.display());
}

fn free_port() -> u16 {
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

struct Rig {
    egress: Arc<Egress>,
    events: Arc<Mutex<Vec<RouteState>>>,
    dir: PathBuf,
    root: PathBuf,
    port: u16,
    engine: stand_in::Shared,
    _check: MockServer,
}

async fn rig(on_down: OnDown, exit_nodes: &[&str]) -> Rig {
    stand_in::allow_loopback();
    let check = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(ResponseTemplate::new(200).set_body_string("198.51.100.7\n"))
        .mount(&check)
        .await;
    let root =
        std::env::temp_dir().join(format!("ts-egress-{}-{}", std::process::id(), free_port()));
    let port = free_port();
    let mut config = WorkerConfig {
        tailscale_binary: fakes().join("tailscale").display().to_string(),
        ..WorkerConfig::default()
    };
    config.egress.tailscaled_binary = fakes().join("tailscaled").display().to_string();
    config.egress.state_dir = root.display().to_string();
    config.egress.check_url = format!("{}/ip", check.uri());
    config.egress.routes.insert(
        "home".into(),
        RouteConfig {
            exit_nodes: exit_nodes.iter().map(|n| n.to_string()).collect(),
            on_down,
            socks5_port: port,
            auth_key: "secret://HOME_EGRESS_KEY".into(),
            ..RouteConfig::default()
        },
    );
    config.validate().unwrap();
    let engine: stand_in::Shared = Arc::new(Mutex::new(stand_in::Engine::default()));
    engine.lock().unwrap().secrets.insert(
        "HOME_EGRESS_KEY".into(),
        ("tskey-auth-home-SECRET".into(), vec!["tailscale".into()]),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let egress = Arc::new(Egress::new(
        config.into_shared(),
        stand_in::engine(engine.clone()),
        Arc::new(move |state| sink.lock().unwrap().push(state)),
    ));
    Rig {
        egress,
        events,
        dir: root.join("home"),
        root,
        port,
        engine,
        _check: check,
    }
}

fn write_status(dir: &Path, peers: &[(&str, bool, bool)]) {
    let mut map = serde_json::Map::new();
    for (i, (name, online, in_use)) in peers.iter().enumerate() {
        map.insert(
            format!("nodekey:{i}"),
            json!({"HostName": name, "DNSName": format!("{name}.example.ts.net."),
                   "TailscaleIPs": [format!("100.64.0.{}", i + 1)],
                   "Online": online, "ExitNodeOption": true, "ExitNode": in_use}),
        );
    }
    std::fs::write(
        dir.join("status.json"),
        json!({"BackendState": "Running", "Peer": map}).to_string(),
    )
    .unwrap();
}

/// Whether the route's port carried a SOCKS5 greeting through to the daemon's proxy.
async fn gate_forwards(port: u16) -> bool {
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

fn status(rig: &Rig) -> RouteState {
    functions::status(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .unwrap()
}

#[tokio::test]
async fn a_route_signs_in_takes_its_exit_node_and_only_then_carries_traffic() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;

    // First pass: the daemon starts, its node is not signed in, the key goes in by file.
    rig.egress.tick().await;
    let args = read_when_written(rig.dir.join("tailscaled.args")).await;
    assert!(args.contains("--tun=userspace-networking"), "{args}");
    assert!(
        !args.contains(&format!("127.0.0.1:{}", rig.port)),
        "the daemon's proxy is not the route's port"
    );
    let up = std::fs::read_to_string(rig.dir.join("up.args")).unwrap();
    assert!(
        up.contains("--auth-key=file:") && !up.contains("SECRET"),
        "{up}"
    );
    assert_eq!(
        std::fs::read_to_string(rig.dir.join("up.key")).unwrap(),
        "tskey-auth-home-SECRET"
    );
    assert!(
        !rig.dir.join("auth-key").exists(),
        "the key file is removed"
    );
    assert!(!status(&rig).up);
    assert!(
        !gate_forwards(rig.port).await,
        "refused while not signed in"
    );

    // Signed in, the exit node is a peer but not in use yet: the route asks for it, still down.
    write_status(&rig.dir, &[("home", true, false)]);
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(set.contains("--exit-node=home"), "{set}");
    let state = status(&rig);
    assert!(!state.up);
    assert_eq!(
        state.reason.as_deref(),
        Some("exit node `home` is not in use yet")
    );
    assert!(
        !gate_forwards(rig.port).await,
        "refused until the exit node is in use"
    );

    // In use and online: up, and the gate forwards.
    write_status(&rig.dir, &[("home", true, true)]);
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(state.up, "{state:?}");
    assert_eq!(state.proxy, format!("socks5h://127.0.0.1:{}", rig.port));
    assert!(gate_forwards(rig.port).await);

    let verified = functions::verify(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap();
    assert!(verified.ok, "{verified:?}");
    assert_eq!(verified.address_seen.as_deref(), Some("198.51.100.7"));

    // The exit node goes offline: down, and the gate refuses. Nothing is sent directly.
    write_status(&rig.dir, &[("home", false, true)]);
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up);
    assert_eq!(state.reason.as_deref(), Some("exit node `home` is offline"));
    assert!(!gate_forwards(rig.port).await);
    let verified = functions::verify(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap();
    assert!(!verified.ok);

    // Every change was published, each once.
    let ups: Vec<bool> = rig.events.lock().unwrap().iter().map(|s| s.up).collect();
    assert_eq!(ups.first(), Some(&false));
    assert!(ups.contains(&true));
    assert_eq!(ups.last(), Some(&false));
    let _ = rig.engine;
}

#[tokio::test]
async fn fail_over_moves_to_the_next_exit_node() {
    let rig = rig(OnDown::FailOver, &["home", "hub"]).await;
    rig.egress.tick().await;
    write_status(&rig.dir, &[("home", false, true), ("hub", true, false)]);
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(set.contains("--exit-node=hub"), "{set}");
    write_status(&rig.dir, &[("home", false, false), ("hub", true, true)]);
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(state.up);
    assert_eq!(state.exit_node.name, "hub");
}

#[tokio::test]
async fn an_unknown_route_says_which_exist() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    let error = functions::status(
        &rig.egress,
        RouteInput {
            route: "office".into(),
        },
    )
    .unwrap_err();
    assert!(
        error.starts_with("unknown_route:") && error.contains("home"),
        "{error}"
    );
}
