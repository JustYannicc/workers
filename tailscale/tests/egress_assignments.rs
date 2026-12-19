//! `tailscale::egress::assignments::*` against a stand-in engine: an assignment is the worker's
//! own setting, refused for itself, for a worker listed as unroutable and for a route that does
//! not exist; a pass writes the launcher's file and restarts each worker whose way out changed,
//! again on later passes until the restart happens; an assignment whose route went away is kept
//! and marked, not a failed load; a route used with `on_down: direct` gets fallback gates that
//! go straight out, to public addresses only, while it is down. No daemon starts: the route has
//! no auth key.

mod stand_in;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
        exit_nodes: vec!["exit-1".into()],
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

/// A pass, and the restarts it started.
async fn pass(rig: &Rig) {
    rig.egress.tick().await;
    rig.egress.restarts_settled().await;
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
        json!({"worker": "scraper", "route": "home", "on_down": "fail", "allow_direct": [],
               "route_exists": true, "state": "starting", "error": null,
               "restart_pending": false, "traffic": null, "running": null})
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
                {"worker": "fetcher", "route": "home", "on_down": "direct", "allow_direct": [],
                 "route_exists": true, "state": "starting", "error": null,
                 "restart_pending": false, "traffic": null, "running": null},
                {"worker": "scraper", "route": "home", "on_down": "fail", "allow_direct": [],
                 "route_exists": true, "state": "starting", "error": null,
                 "restart_pending": false, "traffic": null, "running": null}
            ],
            "unroutable": [{"worker": "http", "reason": "serves the host's loopback for others"}],
            "refused": [],
            "clamped": []
        })
    );
    // Read once by a pass: down, since the route has no key and starts nothing.
    pass(&rig).await;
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
    pass(&rig).await;
    let written = file::read(&path).unwrap().unwrap();
    assert!(written.written_at > 0);
    assert!(
        written.assignments.is_empty(),
        "written with no assignment too"
    );
    assert_eq!(
        written.state_root,
        rig.root.join("routes").canonicalize().unwrap(),
        "the routes' state folder, made and named whole"
    );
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
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);
    let written = file::read(&path).unwrap().unwrap();
    let ports = written.way_out("scraper").unwrap().unwrap().ports;
    assert_eq!((ports.socks5_port, ports.http_port), (1055, 1056));

    pass(&rig).await;
    assert!(restarted(&rig).is_empty(), "nothing changed");

    assignments::set(&rig.egress, assign("fetcher", "home", Some("direct")))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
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
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);

    // A worker that starts again finds the file it left: nothing to restart.
    let again = Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(path.clone());
    again.tick().await;
    again.restarts_settled().await;
    assert!(restarted(&rig).is_empty());
    let stamped: AssignmentsFile = file::read(&path).unwrap().unwrap();
    assert_eq!(stamped.assignments.len(), 1);
}

/// Its launcher waits for a file that records the folder it finds, so the file written again
/// restarts it. Prints the CI proof's markers (`netns-run-check:`, `netns-run-passed:`).
#[tokio::test]
async fn a_state_folder_recorded_as_another_restarts_every_routed_worker() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);
    let path = rig.egress.assignments_file().to_path_buf();
    let before = file::read(&path).unwrap().unwrap();
    // The routes' state folder made again: another inode, so another `state_root_id`.
    let routes = rig.root.join("routes");
    std::fs::rename(&routes, rig.root.join("routes-before")).unwrap();
    std::fs::create_dir(&routes).unwrap();
    pass(&rig).await;
    let after = file::read(&path).unwrap().unwrap();
    assert_eq!(after.state_root, before.state_root);
    assert_ne!(
        after.state_root_id, before.state_root_id,
        "the file was written again"
    );
    println!("netns-run-check: state-id-restart");
    assert_eq!(
        restarted(&rig),
        ["scraper"],
        "the routed worker is restarted with the file it now needs"
    );
    pass(&rig).await;
    assert!(restarted(&rig).is_empty(), "nothing changed since");
    println!("netns-run-passed: a_state_folder_recorded_as_another_restarts_every_routed_worker");
}

/// The tailscale worker as it starts again on the same file: a new process, which has written
/// nothing yet.
async fn started_again(rig: &Rig) {
    let again = Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(rig.egress.assignments_file().to_path_buf());
    again.tick().await;
    again.restarts_settled().await;
}

/// An older tailscale worker wrote an unroutable worker's entry with its `error` and no
/// `error_kind`, so that worker's `--unrouted` launcher refused it. The worker that writes the
/// kind restarts it. Prints the CI proof's markers.
#[tokio::test]
async fn an_unrouted_refusal_cleared_by_an_errors_kind_restarts_its_worker() {
    use tailscale::egress::assignments::traffic;
    let rig = rig_with(home(1055, 1056));
    // `http` is listed in egress.unroutable; an assignment kept from before it was.
    let mut value = stored(&rig);
    value["egress"]["assignments"]["http"] = json!({ "route": "home" });
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    pass(&rig).await;
    restarted(&rig);
    let path = rig.egress.assignments_file().to_path_buf();
    // Read as JSON, so this test builds against the worker before the kind too, for the proof.
    let as_json = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    };
    let mut old = as_json();
    assert_eq!(old["assignments"]["http"]["error_kind"], "unroutable");
    // As the older worker wrote it (this user's, 0600), and what the launcher then recorded.
    old["assignments"]["http"]
        .as_object_mut()
        .unwrap()
        .remove("error_kind");
    std::fs::write(&path, old.to_string()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    traffic::refused(
        &path,
        "http",
        "http is started with --unrouted, but the file has an assignment for it, which cannot be followed",
    )
    .unwrap();
    started_again(&rig).await;
    assert_eq!(as_json()["assignments"]["http"]["error_kind"], "unroutable");
    println!("netns-run-check: refusal-kind-restart");
    assert_eq!(
        restarted(&rig),
        ["http"],
        "the worker the new file lets start is restarted"
    );
    println!("netns-run-passed: an_unrouted_refusal_cleared_by_an_errors_kind_restarts_its_worker");
}

/// What an unassigned worker's `--unrouted` launcher records when the file the wrap names is
/// there and is one it refuses to read (here: not 0600).
#[cfg(unix)]
fn refused_for_an_unreadable_file(rig: &Rig) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = rig.egress.assignments_file();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let why = format!(
        "{} has mode 0644, not 0600; cache is started with --unrouted --assignments naming that file, so it is not started without knowing whether it is assigned a route",
        path.display()
    );
    tailscale::egress::assignments::traffic::refused(path, "cache", &why).unwrap();
    why
}

/// An unassigned worker's launcher refusal shows in `assignments::list`. Prints the CI proof's
/// markers.
#[cfg(unix)]
#[tokio::test]
async fn an_unassigned_workers_launcher_refusal_is_listed() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    let why = refused_for_an_unreadable_file(&rig);
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    println!("netns-run-check: refusal-listed");
    assert_eq!(
        listed["refused"],
        json!([{ "worker": "cache", "error": why }]),
        "an unassigned worker's refusal is not listed: {listed}"
    );
    // A launcher that starts it clears it.
    tailscale::egress::assignments::traffic::not_running(rig.egress.assignments_file(), "cache");
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["refused"], json!([]));
    println!("netns-run-passed: an_unassigned_workers_launcher_refusal_is_listed");
}

/// A file a launcher refuses to read made an unassigned worker's `--unrouted` launcher refuse
/// it. The tailscale worker that writes the file again restarts it. Prints the CI proof's
/// markers.
#[cfg(unix)]
#[tokio::test]
async fn an_unrouted_refusal_of_an_unreadable_file_restarts_its_worker_once_it_is_rewritten() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    refused_for_an_unreadable_file(&rig);
    started_again(&rig).await;
    let path = rig.egress.assignments_file();
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "written again");
    println!("netns-run-check: refusal-unreadable-restart");
    assert_eq!(
        restarted(&rig),
        ["cache"],
        "the worker the new file lets start is restarted"
    );
    // A pass that writes nothing new asks no restart again.
    pass(&rig).await;
    assert!(restarted(&rig).is_empty());
    // Nor does the tailscale worker started once more, with the refusal still recorded (no
    // launcher has run yet) and the file readable: that refusal had its restart.
    started_again(&rig).await;
    assert!(
        restarted(&rig).is_empty(),
        "asked again for the same refusal"
    );
    println!(
        "netns-run-passed: an_unrouted_refusal_of_an_unreadable_file_restarts_its_worker_once_it_is_rewritten"
    );
}

/// Sets the assignments file's mode, as a person would with `chmod`.
#[cfg(unix)]
fn chmod(rig: &Rig, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        rig.egress.assignments_file(),
        std::fs::Permissions::from_mode(mode),
    )
    .unwrap();
}

/// A refusal repaired by hand (`chmod 600`), with nothing written: restarted on the next pass.
/// Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn an_unrouted_refusal_repaired_by_hand_restarts_its_worker() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    refused_for_an_unreadable_file(&rig);
    chmod(&rig, 0o600);
    pass(&rig).await;
    println!("netns-run-check: refusal-hand-repair");
    assert_eq!(
        restarted(&rig),
        ["cache"],
        "the worker the repaired file lets start is restarted"
    );
    pass(&rig).await;
    assert!(restarted(&rig).is_empty());
    println!("netns-run-passed: an_unrouted_refusal_repaired_by_hand_restarts_its_worker");
}

/// The tailscale worker stopped before Compose answered the restart a rewritten file asked
/// for: the next one started finds a readable file and the refusal, and asks again. Prints the
/// CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_refusal_restart_lost_with_the_tailscale_worker_is_asked_again_by_the_next() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    refused_for_an_unreadable_file(&rig);
    rig.engine.lock().unwrap().restart_fails = true;
    started_again(&rig).await;
    assert!(restarted(&rig).is_empty());
    rig.engine.lock().unwrap().restart_fails = false;
    started_again(&rig).await;
    println!("netns-run-check: refusal-restart-lost");
    assert_eq!(
        restarted(&rig),
        ["cache"],
        "the restart lost with the tailscale worker is asked again"
    );
    println!(
        "netns-run-passed: a_refusal_restart_lost_with_the_tailscale_worker_is_asked_again_by_the_next"
    );
}

/// A file made 0644 while the tailscale worker runs, with its settings unchanged, is written
/// again on the next pass. Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_file_a_launcher_refuses_is_written_again_while_the_settings_are_unchanged() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    chmod(&rig, 0o644);
    pass(&rig).await;
    let mode = std::fs::metadata(rig.egress.assignments_file())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    println!("netns-run-check: damaged-rewritten");
    assert_eq!(mode, 0o600, "the file is left as a launcher refuses it");
    pass(&rig).await;
    assert!(restarted(&rig).is_empty());
    println!(
        "netns-run-passed: a_file_a_launcher_refuses_is_written_again_while_the_settings_are_unchanged"
    );
}

/// Writes a refusal record for `name` by hand, as any process of this user could.
fn planted(rig: &Rig, name: &str) {
    let dir = rig
        .egress
        .assignments_file()
        .parent()
        .unwrap()
        .join("egress-traffic");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.json")),
        json!({ "refused": "planted" }).to_string(),
    )
    .unwrap();
}

/// Only valid worker names, never this worker's own, are restarted for a refusal. Prints the
/// CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_refusal_restarts_only_a_valid_worker_name_other_than_its_own() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    refused_for_an_unreadable_file(&rig);
    for name in ["", "-dash", "two words", "tailscale"] {
        planted(&rig, name);
    }
    started_again(&rig).await;
    println!("netns-run-check: refusal-names");
    assert_eq!(
        restarted(&rig),
        ["cache"],
        "restarted names that are no worker, or this worker itself"
    );
    println!("netns-run-passed: a_refusal_restarts_only_a_valid_worker_name_other_than_its_own");
}

/// Moves the route's SOCKS5 port to `port` by hand and runs a pass.
async fn socks5_moved(rig: &Rig, port: u16) {
    let mut value = stored(rig);
    value["egress"]["routes"]["home"]["socks5_port"] = json!(port);
    rig.engine.lock().unwrap().config = Some(value);
    reload(rig);
    pass(rig).await;
}

/// A restart a refusal alone asked for (of a worker Compose does not have) holds no gate port
/// the file retires meanwhile. Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_refusal_restart_holds_no_retired_port() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    rig.engine.lock().unwrap().restart_fails = true;
    chmod(&rig, 0o644);
    tailscale::egress::assignments::traffic::refused(
        rig.egress.assignments_file(),
        "ghost",
        "a file it could not read",
    )
    .unwrap();
    socks5_moved(&rig, 2055).await;
    socks5_moved(&rig, 3055).await;
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    let retired = written
        .retired_ports
        .iter()
        .find(|r| r.port == 2055)
        .expect("2055 is retired");
    println!("netns-run-check: refusal-no-ports");
    assert!(
        !retired.workers.contains(&"ghost".to_string()),
        "a refusal's restart holds a retired port: {:?}",
        retired.workers
    );
    println!("netns-run-passed: a_refusal_restart_holds_no_retired_port");
}

/// A restart a refusal alone asked for, failing every time, is given up after three tries.
/// Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_refusal_restart_that_keeps_failing_is_given_up() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    rig.engine.lock().unwrap().restart_fails = true;
    chmod(&rig, 0o644);
    tailscale::egress::assignments::traffic::refused(
        rig.egress.assignments_file(),
        "ghost",
        "a file it could not read",
    )
    .unwrap();
    socks5_moved(&rig, 2055).await;
    assert_eq!(asked(&rig), ["ghost"]);
    for pause in [10, 20] {
        tokio::time::advance(Duration::from_secs(pause)).await;
        pass(&rig).await;
        assert_eq!(asked(&rig), ["ghost"], "after {pause} s");
    }
    println!("netns-run-check: refusal-given-up");
    assert!(
        !rig.egress.pending_restarts().contains(&"ghost".to_string()),
        "still pending after three failures: {:?}",
        rig.egress.pending_restarts()
    );
    tokio::time::advance(Duration::from_secs(300)).await;
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "asked again");
    println!("netns-run-passed: a_refusal_restart_that_keeps_failing_is_given_up");
}

#[tokio::test(start_paused = true)]
async fn a_restart_that_fails_stays_pending_and_is_tried_again_after_a_pause() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    rig.engine.lock().unwrap().restart_fails = true;
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert!(restarted(&rig).is_empty());
    assert_eq!(rig.egress.pending_restarts(), ["scraper"]);
    let listed = assignments::list(&rig.egress, ListAssignmentsInput {});
    assert!(listed.assignments[0].restart_pending);
    assert_eq!(asked(&rig), ["scraper"]);

    // The file is written already: only the restart is left. The next pass waits 10 s after
    // the failure, then asks again; after a second failure it waits 20 s.
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "not within 10 s of the failure");
    tokio::time::advance(Duration::from_secs(10)).await;
    pass(&rig).await;
    assert_eq!(asked(&rig), ["scraper"]);
    tokio::time::advance(Duration::from_secs(10)).await;
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "the pause doubled");
    tokio::time::advance(Duration::from_secs(10)).await;
    rig.engine.lock().unwrap().restart_fails = false;
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);
    assert!(rig.egress.pending_restarts().is_empty());
    pass(&rig).await;
    assert!(restarted(&rig).is_empty(), "restarted once");
}

fn asked(rig: &Rig) -> Vec<String> {
    std::mem::take(&mut rig.engine.lock().unwrap().restart_asked)
}

#[tokio::test(start_paused = true)]
async fn a_slow_restart_is_not_asked_again_while_it_runs_and_has_a_timeout_of_its_own() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    // Compose takes 30 s to stop and start the worker: far past an ordinary call's 5 s, within
    // the restart's own 60 s.
    rig.engine.lock().unwrap().restart_takes = Some(Duration::from_secs(30));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    for _ in 0..5 {
        rig.egress.tick().await;
        tokio::time::advance(Duration::from_secs(5)).await;
    }
    rig.egress.restarts_settled().await;
    assert_eq!(asked(&rig), ["scraper"], "asked once while it ran");
    assert_eq!(restarted(&rig), ["scraper"]);
    assert!(rig.egress.pending_restarts().is_empty());

    // One that takes longer than the restart's timeout fails, and is not asked again at once.
    assignments::remove(
        &rig.egress,
        UnassignInput {
            worker: "scraper".into(),
        },
    )
    .await
    .unwrap();
    let mut value = stored(&rig);
    value["egress"]["restart_timeout_seconds"] = json!(20);
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    pass(&rig).await;
    assert_eq!(asked(&rig), ["scraper"]);
    assert!(restarted(&rig).is_empty(), "timed out after 20 s");
    assert_eq!(rig.egress.pending_restarts(), ["scraper"]);
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "waits after the failure");
}

#[tokio::test(start_paused = true)]
async fn a_slow_restart_that_does_happen_is_not_asked_again() {
    use tailscale::egress::assignments::traffic::{self, Running, Traffic};
    let rig = rig_with(home(1055, 1056));
    let mut value = stored(&rig);
    value["egress"]["restart_timeout_seconds"] = json!(20);
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    pass(&rig).await;
    // Compose answers after 30 s, past the restart's 20 s, though the worker did restart.
    rig.engine.lock().unwrap().restart_takes = Some(Duration::from_secs(30));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    rig.egress.tick().await;
    // Its new launcher, started after the request, wrote the way out it applied.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let counts = Traffic {
        connections: 0,
        failures: 0,
        p95_connect_ms: None,
        since: now + 5,
    };
    let applied = Running {
        route: "home".into(),
        on_down: tailscale::egress::assignments::WhenDown::Fail,
        since: now + 5,
        ports: vec![1055, 1056],
        pid: Some(std::process::id()),
    };
    traffic::write(
        rig.egress.assignments_file(),
        "scraper",
        &counts,
        Some(&applied),
    )
    .unwrap();
    rig.egress.restarts_settled().await;
    assert_eq!(asked(&rig), ["scraper"]);
    assert!(restarted(&rig).is_empty(), "Compose had not answered");
    assert!(
        rig.egress.pending_restarts().is_empty(),
        "settled by its launcher's entry"
    );
    tokio::time::advance(Duration::from_secs(600)).await;
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "not asked again");
}

#[tokio::test]
async fn an_assignment_whose_route_went_away_is_kept_marked_and_refused_by_the_launcher() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    // The route removed behind the functions' back, as `configuration::set` can.
    let mut value = stored(&rig);
    value["egress"]["routes"]
        .as_object_mut()
        .unwrap()
        .remove("home");
    rig.engine.lock().unwrap().config = Some(value.clone());
    let loaded = WorkerConfig::from_json(&value).expect("a dangling assignment loads");
    rig.config.store(Arc::new(loaded));
    pass(&rig).await;

    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["assignments"][0]["route_exists"], false);
    assert_eq!(
        listed["assignments"][0]["error"],
        "egress.assignments.scraper: egress route `home` does not exist"
    );
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    let refused = written.way_out("scraper").unwrap().unwrap_err();
    assert!(
        refused.contains("does not exist; refusing to start scraper unrouted"),
        "{refused}"
    );
}

#[tokio::test]
async fn direct_allowances_are_checked_kept_and_written() {
    let rig = rig_with(home(1055, 1056));
    let with = |entries: serde_json::Value| -> AssignInput {
        serde_json::from_value(
            json!({"worker": "scraper", "route": "home", "allow_direct": entries}),
        )
        .unwrap()
    };
    for (entries, says) in [
        (json!(["*.internal:5432"]), "no wildcards"),
        (json!(["db.internal"]), "is not host:port"),
        (json!(["db.internal:0"]), "the port must be 1 or more"),
        (
            json!(
                (0..33)
                    .map(|n| format!("10.0.0.{n}:80"))
                    .collect::<Vec<_>>()
            ),
            "at most 32",
        ),
    ] {
        let error = assignments::set(&rig.egress, with(entries))
            .await
            .unwrap_err();
        assert!(
            error.starts_with("invalid_request:") && error.contains(says),
            "{error}"
        );
    }
    let made = assignments::set(
        &rig.egress,
        with(json!(["db.internal:5432", "10.0.0.5:22"])),
    )
    .await
    .unwrap();
    assert_eq!(made.allow_direct, ["db.internal:5432", "10.0.0.5:22"]);
    reload(&rig);
    // Left out: kept.
    assignments::set(&rig.egress, assign("scraper", "home", Some("direct")))
        .await
        .unwrap();
    assert_eq!(
        stored(&rig)["egress"]["assignments"]["scraper"]["allow_direct"],
        json!(["db.internal:5432", "10.0.0.5:22"])
    );
    reload(&rig);
    pass(&rig).await;
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    assert_eq!(
        written.way_out("scraper").unwrap().unwrap().allow_direct,
        ["db.internal:5432", "10.0.0.5:22"]
    );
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
async fn a_route_used_with_direct_leaves_straight_out_while_it_is_down_but_never_to_this_host() {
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
    pass(&rig).await;

    // A service on this host's loopback: the direct fallback dials the internet only.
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
    assert_eq!(reply[1], 2, "not allowed");

    let mut stream = TcpStream::connect(("127.0.0.1", direct_http))
        .await
        .unwrap();
    let connect = format!("CONNECT 192.168.1.10:{target} HTTP/1.1\r\n\r\n");
    stream.write_all(connect.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(
        answer.starts_with("HTTP/1.1 403")
            && answer.contains(&format!("192.168.1.10:{target} is not a public address")),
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
    pass(&rig).await;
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

#[tokio::test]
async fn a_port_a_route_let_go_of_is_not_handed_to_another_while_a_launcher_may_still_use_it() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);

    // `home` moves to other ports; scraper's launcher, started from the file before, still
    // relays to 1055 and 1056 until it restarts.
    let moved: routes::SetInput = serde_json::from_value(json!({
        "route": "home", "exit_nodes": ["exit-1"], "socks5_port": 2055, "http_port": 2056
    }))
    .unwrap();
    routes::set(&rig.egress, moved).await.unwrap();
    reload(&rig);
    pass(&rig).await;
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    let retired: Vec<(u16, &str, &[String])> = written
        .retired_ports
        .iter()
        .map(|r| (r.port, r.route.as_str(), r.workers.as_slice()))
        .collect();
    assert_eq!(
        retired,
        [
            (1055, "home", &["scraper".to_string()][..]),
            (1056, "home", &["scraper".to_string()][..])
        ]
    );

    // A new route is given neither, though scraper has restarted: ten minutes have not passed.
    let away: routes::SetInput = serde_json::from_value(json!({
        "route": "away", "exit_nodes": ["exit-2"], "http_port": 0
    }))
    .unwrap();
    let made = routes::set(&rig.egress, away).await.unwrap();
    assert_eq!(made.proxy, "socks5h://127.0.0.1:1057");
    // Nor can one be asked for by number.
    let taken: routes::SetInput = serde_json::from_value(json!({
        "route": "other", "exit_nodes": ["exit-3"], "socks5_port": 1055
    }))
    .unwrap();
    let error = routes::set(&rig.egress, taken).await.unwrap_err();
    assert!(
        error.starts_with("invalid_request: socks5_port 1055 belongs to another route"),
        "{error}"
    );
    // `home` itself may take its old port back.
    let back: routes::SetInput = serde_json::from_value(json!({
        "route": "home", "exit_nodes": ["exit-1"], "socks5_port": 1055
    }))
    .unwrap();
    routes::set(&rig.egress, back).await.unwrap();
}

#[tokio::test]
async fn a_moved_gate_port_does_not_come_back_as_the_same_routes_fallback_gate() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    // `home` moves; scraper's launcher (`on_down: fail`) still relays to 1055 and 1056.
    let moved: routes::SetInput = serde_json::from_value(json!({
        "route": "home", "exit_nodes": ["exit-1"], "socks5_port": 2055, "http_port": 2056
    }))
    .unwrap();
    routes::set(&rig.egress, moved).await.unwrap();
    reload(&rig);
    pass(&rig).await;
    // Its first `direct` worker gives it fallback gates: not 1055 or 1056, which would carry
    // that launcher's traffic straight out while the route is down.
    assignments::set(&rig.egress, assign("fetcher", "home", Some("direct")))
        .await
        .unwrap();
    let saved = stored(&rig);
    let fallback = (
        saved["egress"]["routes"]["home"]["direct_socks5_port"].clone(),
        saved["egress"]["routes"]["home"]["direct_http_port"].clone(),
    );
    assert_eq!(fallback, (json!(1057), json!(1058)));
}

#[tokio::test]
async fn a_route_whose_port_is_still_kept_for_another_gate_is_held_back() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    // By hand, around the functions: the route's SOCKS5 port moves and its old one becomes its
    // fallback gate's.
    let mut value = stored(&rig);
    value["egress"]["routes"]["home"]["socks5_port"] = json!(2055);
    value["egress"]["routes"]["home"]["direct_socks5_port"] = json!(1055);
    value["egress"]["routes"]["home"]["direct_http_port"] = json!(1058);
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    pass(&rig).await;
    let state = tailscale::egress::functions::status(
        &rig.egress,
        serde_json::from_value(json!({"route": "home"})).unwrap(),
    )
    .unwrap();
    assert!(!state.up);
    let why = state.reason.unwrap();
    assert!(
        why.starts_with("egress.routes.home.direct_socks5_port 1055 is still kept"),
        "{why}"
    );
    let listed = assignments::list(&rig.egress, ListAssignmentsInput {});
    let error = listed.assignments[0].error.clone().unwrap();
    assert!(
        error.contains("egress route `home` is held back"),
        "{error}"
    );
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    assert!(
        written
            .way_out("scraper")
            .unwrap()
            .unwrap_err()
            .contains("is held back"),
        "the launcher refuses it"
    );
    assert_eq!(
        serde_json::to_value(&written).unwrap()["assignments"]["scraper"]["error_kind"],
        "held_back",
        "and an --unrouted launcher refuses it too"
    );
}

#[tokio::test]
async fn no_port_is_handed_out_while_the_file_cannot_be_read() {
    let rig = rig_with(home(1055, 1056));
    std::fs::create_dir_all(&rig.root).unwrap();
    std::fs::write(rig.egress.assignments_file(), "{").unwrap();
    let away: routes::SetInput = serde_json::from_value(json!({
        "route": "away", "exit_nodes": ["exit-2"], "http_port": 0
    }))
    .unwrap();
    let error = routes::set(&rig.egress, away).await.unwrap_err();
    assert!(
        error.starts_with("unavailable:") && error.contains("is not an assignments file"),
        "{error}"
    );
    // A change that hands out no port goes through.
    let same: routes::SetInput = serde_json::from_value(json!({
        "route": "home", "exit_nodes": ["exit-3"]
    }))
    .unwrap();
    routes::set(&rig.egress, same).await.unwrap();
    // The worker replaces the damaged file, saying for ten minutes that the one before is
    // unknown, and hands out nothing meanwhile.
    pass(&rig).await;
    let written = file::read(rig.egress.assignments_file()).unwrap().unwrap();
    assert!(written.previous_unknown_since.is_some());
    let again: routes::SetInput = serde_json::from_value(json!({
        "route": "away", "exit_nodes": ["exit-2"], "http_port": 0
    }))
    .unwrap();
    let error = routes::set(&rig.egress, again).await.unwrap_err();
    assert!(error.contains("could not be read"), "{error}");
}

#[tokio::test]
async fn the_way_out_a_running_launcher_applied_is_listed_beside_the_assignment() {
    use tailscale::egress::assignments::traffic::{self, Running, Traffic};
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", Some("fail")))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    let counts = Traffic {
        connections: 0,
        failures: 0,
        p95_connect_ms: None,
        since: 42,
    };
    // Its launcher started it before the assignment moved it to direct: it still runs `fail`.
    let applied = Running {
        route: "home".into(),
        on_down: tailscale::egress::assignments::WhenDown::Fail,
        since: 42,
        ports: vec![1055, 1056],
        pid: Some(std::process::id()),
    };
    traffic::write(
        rig.egress.assignments_file(),
        "scraper",
        &counts,
        Some(&applied),
    )
    .unwrap();
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(
        listed["assignments"][0]["running"],
        json!({"route": "home", "on_down": "fail", "since": 42, "ports": [1055, 1056],
               "pid": std::process::id(), "stale": false})
    );
    // Its launcher killed outright, leaving the entry: listed as stale.
    let mut gone = std::process::Command::new("true").spawn().unwrap();
    let pid = gone.id();
    gone.wait().unwrap();
    let killed = Running {
        pid: Some(pid),
        ..applied.clone()
    };
    traffic::write(
        rig.egress.assignments_file(),
        "scraper",
        &counts,
        Some(&killed),
    )
    .unwrap();
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["assignments"][0]["running"]["stale"], true);
    // Stopped: nothing runs it routed.
    traffic::write(rig.egress.assignments_file(), "scraper", &counts, None).unwrap();
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["assignments"][0]["running"], json!(null));
}

#[tokio::test]
async fn a_launcher_started_with_unrouted_is_listed_as_the_assignments_error() {
    use tailscale::egress::assignments::traffic;
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", Some("fail")))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    // What an `--unrouted` launcher records when the file routes its worker.
    traffic::refused(
        rig.egress.assignments_file(),
        "scraper",
        "scraper is started with --unrouted, but the file assigns it egress route `home`",
    )
    .unwrap();
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    let entry = &listed["assignments"][0];
    assert_eq!(entry["running"], json!(null));
    assert_eq!(entry["traffic"], json!(null));
    let error = entry["error"].as_str().unwrap();
    assert!(
        error.starts_with("egress.assignments.scraper: its launcher refused it:")
            && error.contains("--unrouted"),
        "{error}"
    );
    // A launcher that starts it clears it.
    traffic::not_running(rig.egress.assignments_file(), "scraper");
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["assignments"][0]["error"], json!(null));
}

/// Runs `call` as an invocation the engine says `worker` made.
async fn as_caller<T>(worker: &str, call: impl std::future::Future<Output = T>) -> T {
    let ctx = iii_sdk::InvocationCtx {
        function_id: "tailscale::egress::assignments::set".into(),
        invocation_id: "test".into(),
        caller: Some(iii_sdk::Caller {
            worker_name: Some(worker.into()),
            ..iii_sdk::Caller::default()
        }),
        activation: None,
        observe_depth: 0,
        metadata: None,
        traceparent: None,
        baggage: None,
    };
    iii_sdk::scope(ctx, call).await
}

#[tokio::test]
async fn a_routed_caller_may_not_change_egress_assignments() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    let before = stored(&rig);
    let refused = "caller_routed: scraper is routed and may not change egress routing";
    let error = as_caller(
        "scraper",
        assignments::remove(
            &rig.egress,
            UnassignInput {
                worker: "scraper".into(),
            },
        ),
    )
    .await
    .unwrap_err();
    assert_eq!(error, refused);
    let error = as_caller(
        "scraper",
        assignments::set(&rig.egress, assign("fetcher", "home", Some("direct"))),
    )
    .await
    .unwrap_err();
    assert_eq!(error, refused);
    // The route it uses: refused too.
    let changed: routes::SetInput =
        serde_json::from_value(json!({"route": "home", "exit_nodes": ["exit-2"]})).unwrap();
    let error = as_caller("scraper", routes::set(&rig.egress, changed))
        .await
        .unwrap_err();
    assert_eq!(error, refused);
    // Nor send a route through another exit node by hand.
    let by_hand: tailscale::egress::functions::UseInput =
        serde_json::from_value(json!({"route": "home", "exit_node": "exit-2"})).unwrap();
    let error = as_caller(
        "scraper",
        tailscale::egress::functions::use_exit_node(&rig.egress, by_hand),
    )
    .await
    .unwrap_err();
    assert_eq!(error, refused);
    assert_eq!(stored(&rig), before, "nothing was saved");
    // An unrouted caller may.
    as_caller(
        "ops",
        assignments::set(&rig.egress, assign("fetcher", "home", Some("direct"))),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_change_that_loosens_routing_raises_an_event_however_it_was_made() {
    use tailscale::egress::assignments::loosened::{AssignmentChanged, Loosening};
    let seen: Arc<Mutex<Vec<AssignmentChanged>>> = Arc::default();
    let sink = seen.clone();
    let mut rig = rig_with(home(1055, 1056));
    let path = rig.egress.assignments_file().to_path_buf();
    rig.egress = Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(path)
    .with_loosened(Arc::new(move |event| {
        sink.lock().unwrap().push(event);
        true
    }));
    let taken =
        |seen: &Arc<Mutex<Vec<AssignmentChanged>>>| -> Vec<(String, Loosening, Option<String>)> {
            std::mem::take(&mut *seen.lock().unwrap())
                .into_iter()
                .map(|e| (e.worker.unwrap_or_default(), e.change, e.caller))
                .collect()
        };
    pass(&rig).await;
    as_caller(
        "ops",
        assignments::set(&rig.egress, assign("scraper", "home", None)),
    )
    .await
    .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert!(taken(&seen).is_empty(), "a new assignment tightens");

    let opened: AssignInput = serde_json::from_value(json!({
        "worker": "scraper", "route": "home", "on_down": "direct", "allow_direct": ["db:5432"]
    }))
    .unwrap();
    as_caller("ops", assignments::set(&rig.egress, opened))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert_eq!(
        taken(&seen),
        [
            (
                "scraper".to_string(),
                Loosening::OnDownDirect,
                Some("ops".to_string())
            ),
            (
                "scraper".to_string(),
                Loosening::AllowDirectAdded,
                Some("ops".to_string())
            ),
        ]
    );

    // Removed behind the functions' back: raised all the same, with no caller.
    let mut value = stored(&rig);
    value["egress"]["assignments"]
        .as_object_mut()
        .unwrap()
        .remove("scraper");
    rig.engine.lock().unwrap().config = Some(value);
    reload(&rig);
    pass(&rig).await;
    assert_eq!(
        taken(&seen),
        [("scraper".to_string(), Loosening::Removed, None)]
    );

    // A worker that starts again over a damaged file cannot tell what changed: it says so.
    std::fs::write(rig.egress.assignments_file(), "{").unwrap();
    let sink = seen.clone();
    let again = Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    )
    .with_assignments_file(rig.egress.assignments_file().to_path_buf())
    .with_loosened(Arc::new(move |event| {
        sink.lock().unwrap().push(event);
        true
    }));
    again.tick().await;
    again.restarts_settled().await;
    assert_eq!(
        taken(&seen),
        [(String::new(), Loosening::UnknownPrevious, None)]
    );
}

/// A refusal's restart given up after three failures (Compose restarting, at boot say) is
/// tried again once the file changes, and by the next tailscale worker started. Prints the CI
/// proof's markers.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_given_up_refusal_restart_is_tried_again_on_a_file_change_and_by_the_next_process() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    rig.engine.lock().unwrap().restart_fails = true;
    chmod(&rig, 0o644);
    tailscale::egress::assignments::traffic::refused(
        rig.egress.assignments_file(),
        "ghost",
        "a file it could not read",
    )
    .unwrap();
    socks5_moved(&rig, 2055).await;
    for pause in [10, 20] {
        tokio::time::advance(Duration::from_secs(pause)).await;
        pass(&rig).await;
    }
    assert_eq!(asked(&rig), ["ghost", "ghost", "ghost"]);
    tokio::time::advance(Duration::from_secs(300)).await;
    pass(&rig).await;
    assert!(asked(&rig).is_empty(), "given up for the file as it stands");
    socks5_moved(&rig, 3055).await;
    println!("netns-run-check: given-up-file-change");
    assert_eq!(
        asked(&rig),
        ["ghost"],
        "not tried again after the file changed"
    );
    started_again(&rig).await;
    assert_eq!(
        asked(&rig),
        ["ghost"],
        "not tried again by the next process"
    );
    println!(
        "netns-run-passed: a_given_up_refusal_restart_is_tried_again_on_a_file_change_and_by_the_next_process"
    );
}

/// The file deleted by hand while the worker runs, its settings unchanged: written again from
/// what this worker last wrote, its retired ports kept, and nobody restarted. Prints the CI
/// proof's markers.
#[tokio::test]
async fn a_deleted_file_is_written_again_with_its_retired_ports_and_no_restart() {
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    socks5_moved(&rig, 2055).await;
    restarted(&rig);
    let path = rig.egress.assignments_file().to_path_buf();
    let retired = |file: &AssignmentsFile| file.retired_ports.iter().any(|r| r.port == 1055);
    assert!(retired(&file::read(&path).unwrap().unwrap()));
    std::fs::remove_file(&path).unwrap();
    pass(&rig).await;
    let written = file::read(&path).unwrap().expect("written again");
    println!("netns-run-check: deleted-file-kept");
    assert!(
        retired(&written),
        "the retired ports were dropped: {:?}",
        written.retired_ports
    );
    assert_eq!(written.previous_unknown_since, None);
    assert!(restarted(&rig).is_empty(), "restarted with nothing changed");
    println!(
        "netns-run-passed: a_deleted_file_is_written_again_with_its_retired_ports_and_no_restart"
    );
}

/// A launcher refuses again, for the same reason, while the restart for its earlier refusal is
/// under way: that fresh refusal is not taken as restarted, and is asked for once the file
/// changes. Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_fresh_refusal_for_the_same_reason_is_not_taken_as_restarted() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    let why = refused_for_an_unreadable_file(&rig);
    rig.engine.lock().unwrap().restart_takes = Some(Duration::from_secs(5));
    // The file written again, and the restart asked; Compose takes 5 s.
    rig.egress.tick().await;
    // One second in (the clock is paused): the restart has begun, and has not answered.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(asked(&rig), ["cache"]);
    assert!(restarted(&rig).is_empty());
    // Meanwhile the file is made 0644 again, and the launcher refuses again, as before.
    chmod(&rig, 0o644);
    tailscale::egress::assignments::traffic::refused(rig.egress.assignments_file(), "cache", &why)
        .unwrap();
    rig.egress.restarts_settled().await;
    assert_eq!(restarted(&rig), ["cache"]);
    rig.engine.lock().unwrap().restart_takes = None;
    chmod(&rig, 0o600);
    pass(&rig).await;
    println!("netns-run-check: fresh-refusal-unmarked");
    assert_eq!(
        restarted(&rig),
        ["cache"],
        "the fresh refusal was taken for the one restarted"
    );
    println!("netns-run-passed: a_fresh_refusal_for_the_same_reason_is_not_taken_as_restarted");
}

/// The note that a refusal's restart happened cannot be written: this worker still asks only
/// once. Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_refusal_restart_whose_note_cannot_be_written_is_asked_once() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    refused_for_an_unreadable_file(&rig);
    // The temporary file the note is written through is taken by a folder: the write fails.
    let dir = rig
        .egress
        .assignments_file()
        .parent()
        .unwrap()
        .join("egress-traffic");
    std::fs::create_dir(dir.join(format!(".cache.json.{}.tmp", std::process::id()))).unwrap();
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["cache"]);
    pass(&rig).await;
    println!("netns-run-check: mark-failed-guard");
    assert_eq!(
        restarted(&rig),
        Vec::<String>::new(),
        "asked again on every pass"
    );
    println!("netns-run-passed: a_refusal_restart_whose_note_cannot_be_written_is_asked_once");
}

/// Unix seconds now.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Sets the `since` of the retired port 1055 in the file by hand (this user's, 0600), as any
/// process of this user could.
fn retired_since_set(rig: &Rig, since: u64) {
    let path = rig.egress.assignments_file();
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for retired in value["retired_ports"].as_array_mut().unwrap() {
        if retired["port"] == 1055 {
            retired["since"] = json!(since);
        }
    }
    std::fs::write(path, value.to_string()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// The `since` of the retired port 1055 in the file, read as JSON so this test builds against
/// earlier commits for the proof.
fn retired_since(rig: &Rig) -> u64 {
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(rig.egress.assignments_file()).unwrap())
            .unwrap();
    value["retired_ports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["port"] == 1055)
        .expect("1055 is retired")["since"]
        .as_u64()
        .unwrap()
}

/// A retired port's `since` far in the future (planted, or from before the clock was set
/// back) is read as now, listed under `clamped`, and written back as now, so the port retires
/// after its ten minutes; one within the 60 s allowance is left alone. Prints the CI proof's
/// markers.
#[tokio::test]
async fn a_retired_ports_future_since_is_read_as_now_and_listed() {
    let rig = rig_with(home(1055, 1056));
    pass(&rig).await;
    socks5_moved(&rig, 2055).await;
    let planted = unix_now() + 1_000_000;
    retired_since_set(&rig, planted);
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    println!("netns-run-check: future-time-clamped");
    let clamped = listed["clamped"].as_array().unwrap_or_else(|| {
        panic!("the future time is not listed: {listed}");
    });
    assert_eq!(clamped.len(), 1, "{listed}");
    assert_eq!(clamped[0]["field"], "retired_ports.since");
    assert_eq!(clamped[0]["entry"], "home/socks5/1055");
    assert_eq!(clamped[0]["value"], planted);
    let read_as = clamped[0]["read_as"].as_u64().unwrap();
    assert!(
        read_as <= unix_now() && read_as + 5 >= unix_now(),
        "{read_as}"
    );
    // The next pass writes the file again with it read as now: it retires in ten minutes.
    pass(&rig).await;
    let since = retired_since(&rig);
    assert!(since <= unix_now() && since + 5 >= unix_now(), "{since}");
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["clamped"], json!([]));
    // Within the allowance: left alone, and not listed.
    let near = unix_now() + 30;
    retired_since_set(&rig, near);
    let listed =
        serde_json::to_value(assignments::list(&rig.egress, ListAssignmentsInput {})).unwrap();
    assert_eq!(listed["clamped"], json!([]));
    pass(&rig).await;
    assert_eq!(retired_since(&rig), near);
    println!("netns-run-passed: a_retired_ports_future_since_is_read_as_now_and_listed");
}

/// A routed worker's launcher whose assignments file is missing gives up after its wait (exit
/// 75) and records why; Compose does not start it again on its own, so the tailscale worker
/// restarts it, once, when it writes the file. Prints the CI proof's markers.
#[cfg(unix)]
#[tokio::test]
async fn a_routed_worker_that_timed_out_on_a_missing_file_is_restarted_once_it_is_written() {
    use tailscale::egress::assignments::traffic;
    use tailscale::launcher::wrap::wrap_run_line;
    let rig = rig_with(home(1055, 1056));
    assignments::set(&rig.egress, assign("scraper", "home", None))
        .await
        .unwrap();
    reload(&rig);
    pass(&rig).await;
    assert_eq!(restarted(&rig), ["scraper"]);
    let path = rig.egress.assignments_file().to_path_buf();
    // Gone, as at a boot before the tailscale worker has written it.
    std::fs::remove_file(&path).unwrap();
    let engine = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let output = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(wrap_run_line(
            env!("CARGO_BIN_EXE_tailscale"),
            &path,
            &[],
            "echo started",
        ))
        .env("III_WORKER_NAME", "scraper")
        .env(
            "III_URL",
            format!("ws://127.0.0.1:{}", engine.local_addr().unwrap().port()),
        )
        .env("III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS", "1")
        .env_remove("III_TAILSCALE_EGRESS_ASSIGNMENTS")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(75), "{err}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("started"));
    assert!(err.contains("does not exist after 1 s"), "{err}");
    println!("netns-run-check: missing-file-recorded");
    let recorded = traffic::refusal(&path, "scraper");
    assert!(
        recorded
            .as_deref()
            .is_some_and(|r| r.contains("does not exist after 1 s")),
        "the timeout is not recorded: {recorded:?}"
    );
    let listed = assignments::list(&rig.egress, ListAssignmentsInput {});
    let error = listed.assignments[0].error.clone().unwrap_or_default();
    assert!(
        error.contains("its launcher refused it") && error.contains("does not exist"),
        "{error}"
    );
    // The tailscale worker writes the file again: the worker is restarted, once.
    pass(&rig).await;
    assert!(file::read(&path).unwrap().is_some());
    assert_eq!(
        restarted(&rig),
        ["scraper"],
        "not restarted once the file was written"
    );
    pass(&rig).await;
    assert!(restarted(&rig).is_empty(), "restarted again");
    println!(
        "netns-run-passed: a_routed_worker_that_timed_out_on_a_missing_file_is_restarted_once_it_is_written"
    );
}
