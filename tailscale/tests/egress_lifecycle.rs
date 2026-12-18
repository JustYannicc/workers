//! The worker binary's own end: started against the stand-in engine over its WebSocket, with
//! one egress route whose `tailscaled` is the stand-in daemon (`tests/egress_fakes`). A worker
//! sent SIGTERM (to its process alone, as a supervisor without process groups would) stops its
//! route's daemon before it exits; on Linux, a worker killed outright takes its daemon with it.

mod daemon_gone;
mod stand_in;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tailscale::config::WorkerConfig;
use tailscale::egress::config::RouteConfig;

fn fakes() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/egress_fakes")
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A running worker binary, its state folder, and its route's.
struct Worker {
    child: Child,
    root: PathBuf,
    dir: PathBuf,
    route_port: u16,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // A failed test leaves no worker, and (through the pidfile) no daemon, behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(pid) = daemon_gone::pid(&self.dir) {
            // SAFETY: kill(2) on a pid the worker recorded for its daemon.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Starts the worker binary against a stand-in engine with route `home`, and waits until the
/// route's daemon runs and has written down its arguments.
async fn worker(name: &str) -> (Worker, u32) {
    let root = std::env::temp_dir().join(format!("ts-lifecycle-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("home-dir")).unwrap();
    let route_port = free_port();
    let mut config = WorkerConfig {
        tailscale_binary: fakes().join("tailscale").display().to_string(),
        ..WorkerConfig::default()
    };
    config.egress.tailscaled_binary = fakes().join("tailscaled").display().to_string();
    config.egress.state_dir = root.join("routes").display().to_string();
    config.egress.routes.insert(
        "home".into(),
        RouteConfig {
            exit_nodes: vec!["home".into()],
            socks5_port: route_port,
            auth_key: "secret://HOME_EGRESS_KEY".into(),
            ..RouteConfig::default()
        },
    );
    config.validate().unwrap();
    let engine: stand_in::Shared = Arc::new(Mutex::new(stand_in::Engine {
        config: Some(config.to_json()),
        ..stand_in::Engine::default()
    }));
    engine.lock().unwrap().secrets.insert(
        "HOME_EGRESS_KEY".into(),
        ("tskey-auth-home-SECRET".into(), vec!["tailscale".into()]),
    );
    let url = stand_in::socket::serve(engine).await;
    let child = Command::new(env!("CARGO_BIN_EXE_tailscale"))
        .arg("--url")
        .arg(&url)
        .env("III_TAILSCALE_STATE_DIR", root.join("worker"))
        .env("HOME", root.join("home-dir"))
        .env("RUST_LOG", "warn,tailscale=info")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let dir = root.join("routes").join("home");
    let worker = Worker {
        child,
        root,
        dir,
        route_port,
    };
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(pid) = daemon_gone::pid(&worker.dir)
            && worker.dir.join("tailscaled.args").exists()
            && daemon_gone::alive(pid)
        {
            return (worker, pid);
        }
        assert!(Instant::now() < until, "the route's daemon never started");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits up to `limit` for the worker to exit.
async fn exits_within(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    None
}

fn signal(child: &Child, signal: libc::c_int) {
    // SAFETY: kill(2) on the worker's own pid (never a group), which the test has not reaped.
    assert_eq!(unsafe { libc::kill(child.id() as libc::pid_t, signal) }, 0);
}

fn assert_daemon_ports_free(dir: &Path, route_port: u16) {
    for port in daemon_gone::ports(dir) {
        daemon_gone::assert_free(port);
    }
    daemon_gone::assert_free(route_port);
}

#[tokio::test]
async fn a_worker_sent_sigterm_stops_its_route_daemon_before_it_exits() {
    let (mut worker, pid) = worker("sigterm").await;

    signal(&worker.child, libc::SIGTERM);
    let status = exits_within(&mut worker.child, Duration::from_secs(15))
        .await
        .expect("the worker exits");
    assert!(status.success(), "the worker exits cleanly: {status}");

    assert!(
        daemon_gone::gone_within(pid, Duration::from_secs(1)).await,
        "the route's daemon {pid} outlived the worker"
    );
    assert!(
        !worker.dir.join("tailscaled.pid").exists(),
        "the worker stopped the daemon itself and removed its pidfile"
    );
    assert_daemon_ports_free(&worker.dir, worker.route_port);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_worker_killed_outright_takes_its_route_daemon_with_it() {
    let (mut worker, pid) = worker("sigkill").await;

    signal(&worker.child, libc::SIGKILL);
    exits_within(&mut worker.child, Duration::from_secs(5))
        .await
        .expect("the worker is killed");

    assert!(
        daemon_gone::gone_within(pid, Duration::from_secs(2)).await,
        "the route's daemon {pid} outlived the killed worker"
    );
    assert_daemon_ports_free(&worker.dir, worker.route_port);
}
