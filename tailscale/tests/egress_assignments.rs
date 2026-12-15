//! `tailscale::egress::assignments::*` against a stand-in engine: an assignment is the worker's
//! own setting, refused for itself, for a worker listed as unroutable and for a route that does
//! not exist; a pass writes the launcher's file and restarts each worker whose way out changed;
//! a route used with `on_down: direct` gets fallback gates that go straight out while it is
//! down. No daemon starts: the route has no auth key.

mod stand_in;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tailscale::config::WorkerConfig;
use tailscale::egress::Egress;
use tailscale::egress::assignments::file::{self, AssignmentsFile};
use tailscale::egress::assignments::functions::{
    self as assignments, AssignInput, ListAssignmentsInput, UnassignInput,
};
use tailscale::egress::config::RouteConfig;
use tailscale::egress::routes::{self, RemoveInput};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct Rig {
    egress: Egress,
    config: tailscale::config::SharedConfig,
    engine: stand_in::Shared,
    root: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn rig_with(route: RouteConfig) -> Rig {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("ts-assign-{}-{n}", std::process::id()));
    let mut config = WorkerConfig::default();
    config.egress.state_dir = root.join("routes").display().to_string();
    config.egress.routes.insert("home".into(), route);
    config.egress.unroutable.insert(
        "http".into(),
        "serves the host's loopback for others".into(),
    );
    config.validate().unwrap();
    let engine: stand_in::Shared = Arc::new(Mutex::new(stand_in::Engine::default()));
    engine.lock().unwrap().config = Some(config.to_json());
    let shared = config.into_shared();
    let egress = Egress::new(
        shared.clone(),
        stand_in::engine(engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(root.join("egress-assignments.json"));
    Rig {
        egress,
        config: shared,
        engine,
        root,
    }
}

fn home(socks5_port: u16, http_port: u16) -> RouteConfig {
    RouteConfig {
        exit_nodes: vec!["sk1".into()],
        socks5_port,
        http_port,
        ..RouteConfig::default()
    }
}

/// What the configuration worker now holds, as the worker reads it on its next change.
fn reload(rig: &Rig) {
    let stored = rig.engine.lock().unwrap().config.clone().unwrap();
    rig.config
        .store(Arc::new(WorkerConfig::from_json(&stored).unwrap()));
}

fn stored(rig: &Rig) -> serde_json::Value {
    rig.engine.lock().unwrap().config.clone().unwrap()
}

fn restarted(rig: &Rig) -> Vec<String> {
    std::mem::take(&mut rig.engine.lock().unwrap().restarted)
}

fn assign(worker: &str, route: &str, on_down: Option<&str>) -> AssignInput {
    serde_json::from_value(json!({ "worker": worker, "route": route, "on_down": on_down })).unwrap()
}

#[tokio::test]
async fn an_assignment_is_refused_for_this_worker_an_unroutable_one_and_a_missing_route() {
    let rig = rig_with(home(1055, 1056));
    let before = stored(&rig);
    for (input, says) in [
        (assign("tailscale", "home", None), "serves the routes"),
        (assign("http", "home", None), "listed in egress.unroutable"),
        (
            assign("scraper", "away", None),
            "egress route `away` does not exist",
        ),
    ] {
        let error = assignments::set(&rig.egress, input).await.unwrap_err();
        assert!(
            error.starts_with("invalid_request:") && error.contains(says),
            "{error}"
        );
    }
    let no_http = rig_with(home(1055, 0));
    let error = assignments::set(&no_http.egress, assign("scraper", "home", None))
        .await
        .unwrap_err();
    assert!(error.contains("no http_port"), "{error}");
    assert_eq!(stored(&rig), before, "nothing was saved");
}

#[tokio::test]
async fn assignments_are_listed_with_their_routes_and_a_route_in_use_stays() {
    let rig = rig_with(home(1055, 1056));
    let made = assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&made).unwrap(),
        json!({"worker": "scraper", "route": "home", "on_down": "fail", "route_exists": true, "state": "starting"})
    );
    // Direct: the route gets its fallback gates' ports, past the ones it holds.
    assignments::set(&rig.egress, assign("fetcher", "home", Some("direct")))
        .await
        .unwrap();
    let saved = stored(&rig);
    assert_eq!(
        saved["egress"]["routes"]["home"]["direct_socks5_port"],
        1057
    );
    assert_eq!(saved["egress"]["routes"]["home"]["direct_http_port"], 1058);
    assert_eq!(
        saved["egress"]["assignments"]["fetcher"]["on_down"],
        "direct"
    );
    reload(&rig);

    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(
        listed,
        json!({
            "assignments": [
                {"worker": "fetcher", "route": "home", "on_down": "direct", "route_exists": true, "state": "starting"},
                {"worker": "scraper", "route": "home", "on_down": "fail", "route_exists": true, "state": "starting"}
            ],
            "unroutable": [{"worker": "http", "reason": "serves the host's loopback for others"}]
        })
    );
    // Read once by a pass: down, since the route has no key and starts nothing.
    rig.egress.tick().await;
    let listed = assignments::list(&rig.egress, ListAssignmentsInput {});
    assert_eq!(
        serde_json::to_value(listed.assignments[0].state).unwrap(),
        "down"
    );

    let error = routes::remove(
        &rig.egress,
        RemoveInput {
            route: "home".into(),
            forget_key: false,
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("route_in_use:") && error.contains("fetcher, scraper"),
        "{error}"
    );

    let out = assignments::remove(
        &rig.egress,
        UnassignInput {
            worker: "scraper".into(),
        },
    )
    .await
    .unwrap();
    assert!(out.removed);
    assert!(
        stored(&rig)["egress"]["assignments"]
            .get("scraper")
            .is_none()
    );
    let error = assignments::remove(
        &rig.egress,
        UnassignInput {
            worker: "nobody".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("unknown_assignment:"), "{error}");
}

#[tokio::test]
async fn a_pass_writes_the_launchers_file_and_restarts_each_worker_it_moved() {
    let rig = rig_with(home(1055, 1056));
    let path = rig.egress.assignments_file().to_path_buf();
    rig.egress.tick().await;
    let written = file::read(&path).unwrap().unwrap();
    assert!(written.written_at > 0);
    assert!(written.assignments.is_empty());
    assert_eq!(written.routes["home"].socks5_port, 1055);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(restarted(&rig).is_empty(), "nothing was assigned");

    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    rig.egress.tick().await;
    assert_eq!(restarted(&rig), ["scraper"]);
    let written = file::read(&path).unwrap().unwrap();
    let (_, ports) = written.way_out("scraper").unwrap().unwrap();
    assert_eq!((ports.socks5_port, ports.http_port), (1055, 1056));

    rig.egress.tick().await;
    assert!(restarted(&rig).is_empty(), "nothing changed");

    assignments::set(&rig.egress, assign("fetcher", "home", Some("direct")))
        .await
        .unwrap();
    reload(&rig);
    rig.egress.tick().await;
    assert_eq!(restarted(&rig), ["fetcher"]);
    let written = file::read(&path).unwrap().unwrap();
    assert!(written.routes["home"].direct.is_some());

    assignments::remove(
        &rig.egress,
        UnassignInput {
            worker: "scraper".into(),
        },
    )
    .await
    .unwrap();
    reload(&rig);
    rig.egress.tick().await;
    assert_eq!(restarted(&rig), ["scraper"]);

    // A worker that starts again finds the file it left: nothing to restart.
    let again = Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(path.clone());
    again.tick().await;
    assert!(restarted(&rig).is_empty());
    let stamped: AssignmentsFile = file::read(&path).unwrap().unwrap();
    assert_eq!(stamped.assignments.len(), 1);
}

/// A server that answers each connection with `direct` and closes.
async fn site() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = stream.write_all(b"direct").await;
        }
    });
    port
}

#[tokio::test]
async fn a_route_used_with_direct_leaves_straight_out_while_it_is_down_and_its_own_gates_do_not() {
    let (socks5, http) = (free_port(), free_port());
    let rig = rig_with(home(socks5, http));
    assignments::set(&rig.egress, assign("fetcher", "home", Some("direct")))
        .await
        .unwrap();
    let saved = stored(&rig);
    // The picked ports are below the system's ephemeral range and may be taken on this host:
    // give the fallback gates free ones instead.
    let mut value = saved.clone();
    let (direct_socks5, direct_http) = (free_port(), free_port());
    value["egress"]["routes"]["home"]["direct_socks5_port"] = json!(direct_socks5);
    value["egress"]["routes"]["home"]["direct_http_port"] = json!(direct_http);
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    rig.egress.tick().await;

    let target = site().await;
    let mut stream = TcpStream::connect(("127.0.0.1", direct_socks5))
        .await
        .unwrap();
    stream.write_all(&[5, 1, 0]).await.unwrap();
    let mut greeting = [0u8; 2];
    stream.read_exact(&mut greeting).await.unwrap();
    let mut request = vec![5, 1, 0, 1, 127, 0, 0, 1];
    request.extend_from_slice(&target.to_be_bytes());
    stream.write_all(&request).await.unwrap();
    let mut reply = [0u8; 10];
    stream.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply[1], 0, "connected");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert_eq!(answer, "direct");

    let mut stream = TcpStream::connect(("127.0.0.1", direct_http))
        .await
        .unwrap();
    let connect = format!("CONNECT 127.0.0.1:{target} HTTP/1.1\r\n\r\n");
    stream.write_all(connect.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(
        answer.starts_with("HTTP/1.1 200") && answer.ends_with("direct"),
        "{answer}"
    );

    // The route's own gate is closed: its port is held and carries nothing while the route is
    // down.
    assert!(refused(socks5).await);

    // No worker uses it with direct any more: the fallback gates keep their ports and refuse.
    assignments::remove(
        &rig.egress,
        UnassignInput {
            worker: "fetcher".into(),
        },
    )
    .await
    .unwrap();
    reload(&rig);
    rig.egress.tick().await;
    assert!(refused(direct_socks5).await);
    assert!(refused(direct_http).await);
}

/// Whether a connection to `port` is closed without a byte, the way a closed gate refuses it.
async fn refused(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)).await else {
        return true;
    };
    let _ = stream.write_all(&[5, 1, 0]).await;
    let mut byte = [0u8; 1];
    matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), stream.read(&mut byte)).await,
        Ok(Ok(0) | Err(_))
    )
}
