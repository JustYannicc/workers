//! Egress routes end to end against stand-ins: a `tailscaled` that serves a SOCKS5 proxy
//! (`tests/egress_fakes/tailscaled`), a CLI that answers from a status file the test writes
//! (`tests/egress_fakes/tailscale`), the engine's secrets in memory, and the check page on
//! loopback. The gate between caller and daemon is the real one.
//!
//! Unix only: the stand-ins are scripts, and the gate follows the daemon over a Unix socket.

#![cfg(unix)]

mod daemon_gone;
mod stand_in;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::json;
use tailscale::config::WorkerConfig;
use tailscale::egress::config::{OnDown, RouteConfig};
use tailscale::egress::exit_address::ExpectedBy;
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

/// A free port below the ephemeral range, which the worker's daemons draw their own ports
/// from: a route's port released during a restart must not be handed to another test.
fn route_port() -> u16 {
    static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let base = 20_000 + (std::process::id() % 500) as u16 * 20;
    loop {
        let port = base + NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 10_000;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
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
    config: tailscale::config::SharedConfig,
    events: Arc<Mutex<Vec<RouteState>>>,
    dir: PathBuf,
    root: PathBuf,
    port: u16,
    engine: stand_in::Shared,
    check: MockServer,
}

async fn rig(on_down: OnDown, exit_nodes: &[&str]) -> Rig {
    rig_with(on_down, exit_nodes, |_| {}).await
}

async fn rig_with(
    on_down: OnDown,
    exit_nodes: &[&str],
    configure: impl FnOnce(&mut RouteConfig),
) -> Rig {
    stand_in::allow_loopback();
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
    let engine: stand_in::Shared = Arc::new(Mutex::new(stand_in::Engine::default()));
    engine.lock().unwrap().secrets.insert(
        "HOME_EGRESS_KEY".into(),
        ("tskey-auth-home-SECRET".into(), vec!["tailscale".into()]),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let shared = config.into_shared();
    let egress = Arc::new(
        Egress::new(
            shared.clone(),
            stand_in::engine(engine.clone()),
            Arc::new(move |state| sink.lock().unwrap().push(state)),
        )
        .with_assignments_file(root.join("egress-assignments.json")),
    );
    Rig {
        egress,
        config: shared,
        events,
        dir: root.join("home"),
        root,
        port,
        engine,
        check,
    }
}

/// Writes what the route's daemon reports, then gives its bus a moment to tell the worker.
async fn write_status(dir: &Path, peers: &[(&str, bool, bool)]) {
    let mut map = serde_json::Map::new();
    for (i, (name, online, in_use)) in peers.iter().enumerate() {
        map.insert(
            format!("nodekey:{i}"),
            json!({"HostName": name, "DNSName": format!("{name}.example.ts.net."),
                   "TailscaleIPs": [format!("100.64.0.{}", i + 1)],
                   "Online": online, "ExitNodeOption": true, "ExitNode": in_use}),
        );
    }
    write_state(dir, json!({"BackendState": "Running", "Peer": map}));
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
}

/// Replaces `status.json` in one step, so no reader sees half of it.
fn write_state(dir: &Path, state: serde_json::Value) {
    let next = dir.join("status.json.next");
    std::fs::write(&next, state.to_string()).unwrap();
    std::fs::rename(next, dir.join("status.json")).unwrap();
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
    let args = start(&rig).await;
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
    write_status(&rig.dir, &[("home", true, false)]).await;
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(set.contains("--exit-node=100.64.0.1"), "{set}");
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
    write_status(&rig.dir, &[("home", true, true)]).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(state.up, "{state:?}");
    assert_eq!(state.proxy, format!("socks5h://127.0.0.1:{}", rig.port));
    assert!(gate_forwards(rig.port).await);

    let verified = verify_seeing(&rig, "198.51.100.7").await;
    // No expected addresses, and the stand-in shows no endpoint for the exit node: the address
    // is seen, and proves nothing.
    assert!(!verified.ok, "{verified:?}");
    assert_eq!(verified.address_seen.as_deref(), Some("198.51.100.7"));
    assert_eq!(verified.expected_by, None);
    assert_eq!(
        verified.reason.as_deref(),
        Some(
            "cannot prove the exit address: no expected addresses and the tailnet shows no public endpoint for `home`"
        )
    );

    // The exit node goes offline: down, and the gate refuses. Nothing is sent directly.
    write_status(&rig.dir, &[("home", false, true)]).await;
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
    start(&rig).await;
    write_status(&rig.dir, &[("home", false, true), ("hub", true, false)]).await;
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(set.contains("--exit-node=100.64.0.2"), "{set}");
    write_status(&rig.dir, &[("home", false, false), ("hub", true, true)]).await;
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

use tailscale::egress::Cause;
use tailscale::egress::functions::UseInput;

/// Ticks until the route's state passes `done`, for up to ten seconds.
async fn tick_until(rig: &Rig, pause_ms: u64, done: impl Fn(&RouteState) -> bool) -> RouteState {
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
async fn bring_up(rig: &Rig, peers: &[(&str, bool, bool)]) {
    start(rig).await;
    write_status(&rig.dir, peers).await;
    rig.egress.tick().await;
}

/// Passes until the route's daemon has started, and returns its arguments. A pass that could
/// not start it is retried by the next, as the worker does: on macOS a process another test
/// starts at that moment can inherit a just-closed listener for a while.
async fn start(rig: &Rig) -> String {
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

#[tokio::test]
async fn with_probes_on_a_route_is_up_only_after_one_passes_and_a_dead_node_is_left() {
    let rig = rig_with(OnDown::FailOver, &["home", "hub"], |r| {
        r.probe_seconds = 1;
        r.probe_failures = 2;
    })
    .await;
    bring_up(&rig, &[("home", true, true), ("hub", true, false)]).await;
    // Up once a probe through home has passed (the stand-in's proxy may still be starting).
    tick_until(&rig, 100, |s| s.up).await;

    // home still looks online, but the check page stops answering through it.
    rig.check.reset().await;
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&rig.check)
        .await;
    let state = tick_until(&rig, 1100, |s| s.cause == Cause::ProbeFailed).await;
    assert!(!state.up);

    // The next pass moves to hub.
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(
        set.lines()
            .last()
            .unwrap()
            .contains("--exit-node=100.64.0.2"),
        "{set}"
    );
    assert_eq!(status(&rig).cause, Cause::SwitchedOver);
}

#[tokio::test]
async fn a_change_made_outside_the_worker_is_reported_and_put_back() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, false)]).await;
    write_status(&rig.dir, &[("home", true, true), ("hub", true, false)]).await;
    rig.egress.tick().await;
    assert!(status(&rig).up);

    // Someone points the route's daemon at hub.
    write_status(&rig.dir, &[("home", true, false), ("hub", true, true)]).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up);
    assert_eq!(state.cause, Cause::Outside);
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(
        set.lines()
            .last()
            .unwrap()
            .contains("--exit-node=100.64.0.1"),
        "put back: {set}"
    );
}

#[tokio::test]
async fn an_exit_node_chosen_by_hand_holds_and_can_be_released() {
    let rig = rig(OnDown::FailOver, &["home", "hub"]).await;
    bring_up(&rig, &[("home", true, true), ("hub", true, false)]).await;
    assert!(status(&rig).up);

    let refused = functions::use_exit_node(
        &rig.egress,
        UseInput {
            route: "home".into(),
            exit_node: Some("office".into()),
            hold_minutes: None,
        },
    )
    .await
    .unwrap_err();
    assert!(refused.starts_with("invalid_request:"), "{refused}");

    let state = functions::use_exit_node(
        &rig.egress,
        UseInput {
            route: "home".into(),
            exit_node: Some("hub".into()),
            hold_minutes: Some(30),
        },
    )
    .await
    .unwrap();
    assert_eq!(state.exit_node.name, "hub");
    assert_eq!(state.cause, Cause::ByHand);
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(
        set.lines()
            .last()
            .unwrap()
            .contains("--exit-node=100.64.0.2"),
        "{set}"
    );
}

#[tokio::test]
async fn a_route_can_have_an_http_proxy_behind_the_same_gate() {
    let http_port = route_port();
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| r.http_port = http_port).await;
    let args = start(&rig).await;
    assert!(
        args.contains("--outbound-http-proxy-listen=127.0.0.1:"),
        "{args}"
    );
    assert!(!gate_forwards(http_port).await, "refused while down");
    write_status(&rig.dir, &[("home", true, true)]).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(
        state.http_proxy,
        Some(format!("http://127.0.0.1:{http_port}"))
    );
    assert!(gate_forwards(http_port).await);
    assert!(state.up);

    // The worker no longer holds the route's HTTP port (here: the settings name another one, not
    // bound yet): routed workers send through it, so the route is not up.
    let mut settings = (**rig.config.load()).clone();
    settings.egress.routes.get_mut("home").unwrap().http_port = route_port();
    rig.config.store(Arc::new(settings));
    let state = status(&rig);
    assert_eq!(state.listening.http, Some(false));
    assert!(!state.up, "{state:?}");
    assert_eq!(
        state.reason.as_deref(),
        Some("the worker does not hold the route's ports now")
    );
}

#[tokio::test]
async fn a_route_without_its_key_starts_nothing_and_asks_once_a_minute() {
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| {
        r.auth_key = "secret://NOT_THERE".into();
    })
    .await;
    rig.egress.tick().await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up);
    assert!(!state.daemon, "no daemon runs");
    assert!(
        state
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("nothing is started"),
        "{state:?}"
    );
    assert!(
        !rig.dir.join("tailscaled.args").exists(),
        "no daemon was started"
    );
    // Its port is the worker's already, and refuses.
    assert!(state.listening.socks, "{state:?}");
    assert_eq!(state.listening.http, None, "the route has no HTTP gate");
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", rig.port)).is_err(),
        "no other process can take the route's port"
    );
    assert!(!gate_forwards(rig.port).await, "refused");
    let asked = rig
        .engine
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(f, _)| f == "secrets::resolve")
        .count();
    assert_eq!(asked, 1, "the key is looked for once, not on every pass");
}

#[tokio::test]
async fn a_route_whose_settings_change_goes_down_before_it_comes_back() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);

    let mut changed = (**rig.config.load()).clone();
    changed
        .egress
        .routes
        .get_mut("home")
        .unwrap()
        .expect_addresses = vec!["198.51.100.7".into()];
    rig.config.store(Arc::new(changed));
    rig.egress.tick().await;

    let events = rig.events.lock().unwrap().clone();
    let last_up = events.iter().rposition(|e| e.up).unwrap();
    let down = events
        .iter()
        .skip(last_up.saturating_sub(1))
        .find(|e| !e.up);
    let restarted = events.iter().any(|e| {
        !e.up && e.reason.as_deref() == Some("the route's settings changed; it is starting again")
    });
    assert!(
        restarted,
        "the restart is published as down first: {down:?}"
    );
}

#[tokio::test]
async fn a_daemon_left_by_a_killed_worker_is_stopped_before_the_next_start() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    std::fs::create_dir_all(&rig.dir).unwrap();
    let mut stale = std::process::Command::new(fakes().join("tailscaled"))
        .arg(format!("--statedir={}", rig.dir.display()))
        .arg(format!("--socks5-server=127.0.0.1:{}", free_port()))
        .spawn()
        .unwrap();
    std::fs::write(rig.dir.join("tailscaled.pid"), stale.id().to_string()).unwrap();
    read_when_written(rig.dir.join("tailscaled.args")).await;
    std::fs::remove_file(rig.dir.join("tailscaled.args")).unwrap();

    rig.egress.tick().await;
    let mut stopped = false;
    for _ in 0..40 {
        if stale.try_wait().unwrap().is_some() {
            stopped = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(stopped, "the stale daemon was stopped");
    let pid = std::fs::read_to_string(rig.dir.join("tailscaled.pid")).unwrap();
    assert_ne!(
        pid.trim(),
        stale.id().to_string(),
        "the new daemon's pid is recorded"
    );
}

#[tokio::test]
async fn shutdown_stops_the_daemon_frees_every_port_and_starts_nothing_after() {
    let (http, direct_socks5, direct_http) = (route_port(), route_port(), route_port());
    let rig = rig_with(OnDown::FailClosed, &["home"], |route| {
        route.http_port = http;
        route.direct_socks5_port = direct_socks5;
        route.direct_http_port = direct_http;
    })
    .await;
    start(&rig).await;
    let pid = daemon_gone::pid(&rig.dir).expect("the daemon's pid is kept");
    let inner = daemon_gone::ports(&rig.dir);
    assert_eq!(inner.len(), 2, "the daemon's SOCKS5 and HTTP proxies");
    assert!(daemon_gone::alive(pid));
    for port in [rig.port, http, direct_socks5, direct_http] {
        assert!(daemon_gone::listened_on(port), "the worker holds {port}");
    }

    rig.egress.shutdown().await;
    assert!(rig.egress.stopping());
    assert!(!daemon_gone::alive(pid), "the daemon is stopped and reaped");
    assert!(
        !rig.dir.join("tailscaled.pid").exists(),
        "its pidfile goes, so the next start has nothing to stop"
    );
    for port in inner {
        daemon_gone::assert_free(port);
    }
    for port in [rig.port, http, direct_socks5, direct_http] {
        daemon_gone::assert_free(port);
    }

    // A second call does nothing, and a pass after it starts no daemon and binds no port.
    std::fs::remove_file(rig.dir.join("tailscaled.args")).unwrap();
    rig.egress.shutdown().await;
    rig.egress.tick().await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !rig.dir.join("tailscaled.args").exists(),
        "no daemon started"
    );
    assert!(!rig.dir.join("tailscaled.pid").exists());
    assert!(!daemon_gone::listened_on(rig.port), "no gate port bound");
    assert!(!status(&rig).up);
}

/// From now on the route's CLI takes `seconds` over every `status`, and says when one has begun
/// (`status.waiting`), as a CLI whose daemon does not answer would.
fn slow_cli(rig: &Rig, seconds: u32) {
    use std::os::unix::fs::PermissionsExt;
    let script = rig.root.join("slow-tailscale");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nFAKE_TAILSCALE_STATUS_DELAY={seconds} exec '{}' \"$@\"\n",
            fakes().join("tailscale").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut next = (*rig.config.load_full()).clone();
    next.tailscale_binary = script.display().to_string();
    rig.config.store(Arc::new(next));
}

#[tokio::test]
async fn shutdown_cuts_short_a_pass_a_function_started() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    let pid = daemon_gone::pid(&rig.dir).expect("the daemon's pid is kept");
    // A pass `egress::use` starts, held up by a CLI call longer than a supervisor waits.
    slow_cli(&rig, 30);
    let egress = rig.egress.clone();
    let using = tokio::spawn(async move {
        functions::use_exit_node(
            &egress,
            UseInput {
                route: "home".into(),
                exit_node: None,
                hold_minutes: None,
            },
        )
        .await
    });
    read_when_written(rig.dir.join("status.waiting")).await;

    let began = std::time::Instant::now();
    rig.egress.shutdown().await;
    let took = began.elapsed();
    assert!(
        took < std::time::Duration::from_secs(5),
        "the shutdown waited on the function's pass: {took:?}"
    );
    tokio::time::timeout(std::time::Duration::from_secs(1), using)
        .await
        .expect("the function's call returns once its pass is cut short")
        .unwrap()
        .unwrap();
    assert!(!daemon_gone::alive(pid), "the daemon is stopped and reaped");
    assert!(!rig.dir.join("tailscaled.pid").exists());
    daemon_gone::assert_free(rig.port);
}

/// Opens a connection through the route's gate and has the daemon's proxy greet it.
async fn open_through_gate(port: u16) -> tokio::net::TcpStream {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    stream.write_all(&[5, 1, 0]).await.unwrap();
    let mut reply = [0u8; 2];
    stream.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply, [5, 0], "the gate forwarded the greeting");
    stream
}

/// Whether the far end closed `stream` within two seconds.
async fn closed(stream: &mut tokio::net::TcpStream) -> bool {
    let mut byte = [0u8; 1];
    matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), stream.read(&mut byte)).await,
        Ok(Ok(0)) | Ok(Err(_))
    )
}

#[tokio::test]
async fn a_connection_already_open_is_cut_when_the_route_goes_down() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);
    let mut open = open_through_gate(rig.port).await;

    // The exit node goes offline: the connection made while it was up must not go on.
    write_status(&rig.dir, &[("home", false, true)]).await;
    rig.egress.tick().await;
    assert!(!status(&rig).up);
    assert!(closed(&mut open).await, "the open connection was cut");
    assert!(!gate_forwards(rig.port).await);
}

#[tokio::test]
async fn a_node_that_must_sign_in_again_is_down_before_it_does() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);
    let mut open = open_through_gate(rig.port).await;

    // Its key expired, or its device was removed: the node needs to sign in again.
    write_state(&rig.dir, json!({"BackendState": "NeedsLogin"}));
    // The bus closes the gate at once, before any pass reads the daemon.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(
        closed(&mut open).await,
        "the open connection was cut by the bus"
    );
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up);
    assert_eq!(state.exit_node.name, "home", "still the route's exit node");
    assert!(closed(&mut open).await, "the open connection was cut");
    assert!(!gate_forwards(rig.port).await);
}

#[tokio::test]
async fn an_outside_switch_to_another_of_the_routes_nodes_is_put_back() {
    let rig = rig(OnDown::FailOver, &["home", "hub"]).await;
    bring_up(&rig, &[("home", true, false), ("hub", true, false)]).await;
    write_status(&rig.dir, &[("home", true, true), ("hub", true, false)]).await;
    rig.egress.tick().await;
    assert!(status(&rig).up, "{:?}", status(&rig));

    // Someone points the route's daemon at hub, which is in the route's own list.
    write_status(&rig.dir, &[("home", true, false), ("hub", true, true)]).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up, "not up on a choice the worker did not make");
    assert_eq!(state.cause, Cause::Outside);
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(
        set.lines()
            .last()
            .unwrap()
            .contains("--exit-node=100.64.0.1"),
        "put back: {set}"
    );
}

#[tokio::test]
async fn an_exit_node_change_cuts_connections_before_the_next_pass() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);
    let mut open = open_through_gate(rig.port).await;

    // Something points the route's daemon elsewhere; no pass runs.
    write_status(&rig.dir, &[("home", true, false), ("hub", true, true)]).await;
    assert!(closed(&mut open).await, "cut on the daemon's word alone");
    assert!(!gate_forwards(rig.port).await);
}

#[tokio::test]
async fn a_changed_state_folder_restarts_the_route_there() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);

    let moved = rig.root.join("moved");
    let mut next = (*rig.config.load_full()).clone();
    next.egress.state_dir = moved.display().to_string();
    rig.config.store(Arc::new(next));
    rig.egress.tick().await;
    assert!(!status(&rig).up, "down until the new daemon is up");
    let args = moved.join("home").join("tailscaled.args");
    // As the worker does, later passes retry a start that found its port held: on macOS a
    // process another test starts at that moment can inherit the old listener for a while.
    for _ in 0..100 {
        if args.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        rig.egress.tick().await;
    }
    assert!(args.exists(), "not restarted: {:?}", status(&rig));
}

#[tokio::test]
async fn an_exit_node_that_stops_offering_its_routes_closes_the_gate_at_once() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);
    let mut open = open_through_gate(rig.port).await;

    // Still in use and online, but its exit routes are gone (unapproved, or turned off): the
    // daemon would dial directly. No pass runs.
    write_state(
        &rig.dir,
        json!({"BackendState": "Running", "Peer": {"nodekey:0": {
            "HostName": "home", "DNSName": "home.example.ts.net.", "TailscaleIPs": ["100.64.0.1"],
            "Online": true, "ExitNodeOption": false, "ExitNode": true}}}),
    );
    assert!(closed(&mut open).await, "cut on the bus's word");
    assert!(!gate_forwards(rig.port).await);
    rig.egress.tick().await;
    assert!(!status(&rig).up, "and a pass keeps it down");
}

#[tokio::test]
async fn an_exit_node_named_by_its_host_name_is_set_by_its_address() {
    let rig = rig(OnDown::FailClosed, &["raspberrypi"]).await;
    start(&rig).await;
    // Renamed in the admin console: its MagicDNS name is not its OS host name, and the CLI
    // knows it only by the MagicDNS name or an address.
    write_state(
        &rig.dir,
        json!({"BackendState": "Running", "Peer": {"nodekey:0": {
            "HostName": "raspberrypi", "DNSName": "home-router.example.ts.net.",
            "TailscaleIPs": ["100.64.0.9", "fd7a:115c:a1e0::9"],
            "Online": true, "ExitNodeOption": true, "ExitNode": false}}}),
    );
    rig.egress.tick().await;
    let set = std::fs::read_to_string(rig.dir.join("set.args")).unwrap();
    assert!(
        set.lines()
            .last()
            .unwrap()
            .contains("--exit-node=100.64.0.9"),
        "{set}"
    );
}

#[tokio::test]
async fn a_route_daemon_takes_the_wireguard_port_it_was_given_and_says_it_runs() {
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| r.wireguard_port = 41642).await;
    let args = start(&rig).await;
    assert!(args.contains("--port=41642"), "{args}");
    rig.egress.tick().await;
    assert!(status(&rig).daemon, "the route's daemon runs");
}

#[tokio::test]
async fn a_route_whose_port_another_process_holds_never_opens_until_it_is_freed() {
    let http_port = route_port();
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| r.http_port = http_port).await;
    let squatter = std::net::TcpListener::bind(("127.0.0.1", http_port)).unwrap();
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up && !state.daemon, "{state:?}");
    assert_eq!(
        state.reason,
        Some(format!("port {http_port} is held by another process"))
    );
    assert!(state.listening.socks, "the free port is held all the same");
    assert_eq!(state.listening.http, Some(false));
    assert!(!rig.dir.join("tailscaled.args").exists(), "no daemon");

    // Freed: a later pass takes it, and the route starts.
    drop(squatter);
    start(&rig).await;
    write_status(&rig.dir, &[("home", true, true)]).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(state.up, "{state:?}");
    assert_eq!(state.listening.http, Some(true));
    assert!(gate_forwards(http_port).await);
}

#[tokio::test]
async fn a_route_whose_port_changes_lets_go_of_the_old_one() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);
    let old = rig.port;
    let moved = route_port();
    let mut next = (*rig.config.load_full()).clone();
    next.egress.routes.get_mut("home").unwrap().socks5_port = moved;
    rig.config.store(Arc::new(next));
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up, "down until the new daemon is up");
    assert!(state.listening.socks, "the new port is held");
    assert_eq!(state.proxy, format!("socks5h://127.0.0.1:{moved}"));
    // As in `a_changed_state_folder_restarts_the_route_there`: a process another test starts
    // at that moment can inherit the old listener for a while.
    let mut free = false;
    for _ in 0..100 {
        if std::net::TcpListener::bind(("127.0.0.1", old)).is_ok() {
            free = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(free, "the old port is free");
}

/// This machine's own public address, as the check page answers a fetch without the route.
const OWN_ADDRESS: &str = "192.0.2.200";

/// What `verify` says for the route, with the check page answering `address` through the route
/// and [`OWN_ADDRESS`] straight from this machine.
async fn verify_seeing(rig: &Rig, address: &str) -> functions::VerifyOutput {
    verify_seeing_direct(rig, address, Some(OWN_ADDRESS)).await
}

/// What `verify` says when the check page answers `address` to the fetch through the route (it
/// comes first) and `direct` to the fetch straight from this machine (`None`: it fails).
async fn verify_seeing_direct(
    rig: &Rig,
    address: &str,
    direct: Option<&str>,
) -> functions::VerifyOutput {
    rig.check.reset().await;
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{address}\n")))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&rig.check)
        .await;
    let then = match direct {
        Some(direct) => ResponseTemplate::new(200).set_body_string(format!("{direct}\n")),
        None => ResponseTemplate::new(503),
    };
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(then)
        .mount(&rig.check)
        .await;
    functions::verify(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn verify_holds_the_seen_address_against_the_routes_list() {
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| {
        r.expect_addresses = vec!["198.51.100.7".into(), "198.51.100.9".into()];
    })
    .await;
    bring_up(&rig, &[("home", true, true)]).await;
    assert!(status(&rig).up);

    let verified = verify_seeing(&rig, "198.51.100.7").await;
    assert!(verified.ok, "{verified:?}");
    assert_eq!(verified.expected_by, Some(ExpectedBy::List));
    assert_eq!(verified.reason, None);
    assert_eq!(verified.direct_address.as_deref(), Some(OWN_ADDRESS));

    // The exit node leaves from this machine's own address: listed, and still not proven.
    let verified = verify_seeing_direct(&rig, "198.51.100.7", Some("198.51.100.7")).await;
    assert!(!verified.ok, "{verified:?}");
    assert_eq!(verified.direct_address.as_deref(), Some("198.51.100.7"));
    assert_eq!(
        verified.reason.as_deref(),
        Some(functions::SAME_AS_DIRECT),
        "the exit node cannot be told apart"
    );

    // The fetch without the route fails: that alone fails nothing, and says so.
    let verified = verify_seeing_direct(&rig, "198.51.100.7", None).await;
    assert!(verified.ok, "{verified:?}");
    assert_eq!(verified.direct_address, None);
    assert!(
        verified
            .direct_note
            .as_deref()
            .is_some_and(|note| note.contains("could not be fetched straight")),
        "{verified:?}"
    );

    // An IPv6 address through the route is never held against this machine's IPv4 one: the
    // check page here has only an IPv4 address, so there is nothing to compare.
    let verified = verify_seeing(&rig, "2001:db8::7").await;
    assert_eq!(verified.direct_address, None, "{verified:?}");
    assert_eq!(
        verified.direct_note.as_deref(),
        Some(
            "the route's address is IPv6 and check_url has no IPv6 address to fetch it over from this machine, so the two cannot be compared"
        )
    );

    let verified = verify_seeing(&rig, "198.51.100.8").await;
    assert!(!verified.ok);
    assert_eq!(verified.expected_by, Some(ExpectedBy::List));
    assert_eq!(verified.address_seen.as_deref(), Some("198.51.100.8"));
    assert_eq!(
        verified.reason.as_deref(),
        Some(
            "`198.51.100.8` is not one of the addresses this route expects (198.51.100.7, 198.51.100.9)"
        )
    );
}

#[tokio::test]
async fn without_a_list_verify_holds_the_seen_address_against_the_exit_nodes_endpoints() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    start(&rig).await;
    // The exit node in use, as the route's own node sees it: a public endpoint among private
    // and Tailscale ones.
    write_state(
        &rig.dir,
        json!({"BackendState": "Running", "Peer": {"nodekey:0": {
            "HostName": "home", "DNSName": "home.example.ts.net.", "TailscaleIPs": ["100.64.0.1"],
            "Online": true, "ExitNodeOption": true, "ExitNode": true,
            "CurAddr": "1.2.3.4:41641",
            "Addrs": ["192.168.1.20:41641", "1.2.3.4:41641", "[fd7a:115c:a1e0::1]:41641"]}}}),
    );
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    rig.egress.tick().await;
    assert!(status(&rig).up, "{:?}", status(&rig));

    let verified = verify_seeing(&rig, "1.2.3.4").await;
    assert!(verified.ok, "{verified:?}");
    assert_eq!(verified.expected_by, Some(ExpectedBy::Tailnet));

    // The hub and the exit node share one public address: the tailnet's endpoint matches, and
    // proves nothing.
    let verified = verify_seeing_direct(&rig, "1.2.3.4", Some("::ffff:1.2.3.4")).await;
    assert!(!verified.ok, "{verified:?}");
    assert_eq!(verified.reason.as_deref(), Some(functions::SAME_AS_DIRECT));

    let verified = verify_seeing(&rig, "5.6.7.8").await;
    assert!(!verified.ok);
    assert_eq!(verified.expected_by, Some(ExpectedBy::Tailnet));
    assert_eq!(
        verified.reason.as_deref(),
        Some("`5.6.7.8` is not a public endpoint the tailnet shows for `home` (1.2.3.4)")
    );

    // A private endpoint of the exit node proves nothing.
    let verified = verify_seeing(&rig, "192.168.1.20").await;
    assert!(!verified.ok, "{verified:?}");
}
