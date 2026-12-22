//! Egress routes end to end against stand-ins: a `tailscaled` that serves a SOCKS5 proxy
//! (`tests/egress_fakes/tailscaled`), a CLI that answers from a status file the test writes
//! (`tests/egress_fakes/tailscale`), the engine's secrets in memory, and the check page on
//! loopback. The gate between caller and daemon is the real one.

mod egress_rig;
mod stand_in;

use std::sync::Arc;

use egress_rig::*;
use serde_json::json;
use tailscale::egress::config::OnDown;
use tailscale::egress::functions::{self, RouteInput, UseInput};
use tailscale::egress::{Cause, Phase, ReasonCode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

#[tokio::test]
async fn a_route_signs_in_takes_its_exit_node_and_only_then_carries_traffic() {
    let rig = rig_with(OnDown::FailClosed, &["home"], |route| {
        route.expect_addresses = vec!["198.51.100.7".into()];
    })
    .await;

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

    let verified = functions::verify(
        &rig.egress,
        RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap();
    assert!(verified.ok, "{verified:?}");
    assert_eq!(
        serde_json::to_value(&verified).unwrap()["expected_by"],
        "list"
    );
    assert!(state.listening.socks);
    assert_eq!(state.listening.http, None);
    assert_eq!(verified.address_seen.as_deref(), Some("198.51.100.7"));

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
    assert_eq!(state.state, Phase::ProbeFailed, "{state:?}");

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
    assert!(state.listening.socks);
    assert_eq!(state.listening.http, Some(true));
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
    assert!(!state.listening.socks);
    // Without a key and without Tailscale connected, nothing can make one either.
    assert_eq!(state.state, Phase::NeedsAccount, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::NoAccount));
    assert!(
        state
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("Connections page"),
        "{state:?}"
    );
    assert!(
        rig.admin.received_requests().await.unwrap().is_empty(),
        "no key was asked for"
    );
    assert!(
        !rig.dir.join("tailscaled.args").exists(),
        "no daemon was started"
    );
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", rig.port)).is_err(),
        "the route's port is not even open"
    );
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
    assert!(
        !status(&rig).up,
        "a stale gate cannot attest to new settings"
    );
    assert!(!status(&rig).listening.socks);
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
        json!({"BackendState": "Running", "Self": {"ID": "nRoute", "Tags": ["tag:egress"]}, "Peer": {"nodekey:0": {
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
        json!({"BackendState": "Running", "Self": {"ID": "nRoute", "Tags": ["tag:egress"]}, "Peer": {"nodekey:0": {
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
async fn only_the_active_exit_can_prove_an_unlisted_address() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    let verify = || {
        functions::verify(
            &rig.egress,
            RouteInput {
                route: "home".into(),
            },
        )
    };
    let unproven = verify().await.unwrap();
    assert!(!unproven.ok);
    assert!(unproven.expected_by.is_none());

    rig.check.reset().await;
    Mock::given(method("GET"))
        .and(path("/ip"))
        .respond_with(ResponseTemplate::new(200).set_body_string("1.2.3.4"))
        .mount(&rig.check)
        .await;
    let peer = |name: &str, endpoint: &str| {
        json!({
            "BackendState": "Running",
            "Self": {"ID": "nRoute", "Tags": ["tag:egress"]},
            "Peer": {"a": {"ID": "nExit", "HostName": name, "Online": true,
                           "ExitNodeOption": true, "ExitNode": true, "CurAddr": endpoint}}
        })
    };
    write_state(&rig.dir, peer("home", "1.2.3.4:41641"));
    let proven = verify().await.unwrap();
    assert!(proven.ok, "{proven:?}");
    assert_eq!(
        serde_json::to_value(&proven).unwrap()["expected_by"],
        "tailnet"
    );
    write_state(&rig.dir, peer("home", "5.6.7.8:41641"));
    assert!(!verify().await.unwrap().ok);

    // Reached through a relay: what the network map says of the exit node proves it instead.
    let map = |id: &str| json!({"Peers": [{"StableID": id, "Endpoints": ["1.2.3.4:41641"]}]});
    let write_map = |map: serde_json::Value| {
        std::fs::write(rig.dir.join("netmap.json"), map.to_string()).unwrap();
    };
    write_state(&rig.dir, peer("home", ""));
    assert!(!verify().await.unwrap().ok);
    write_map(map("nOther"));
    assert!(!verify().await.unwrap().ok);
    write_map(map("nExit"));
    let relayed = verify().await.unwrap();
    assert!(relayed.ok, "{relayed:?}");
    assert_eq!(
        serde_json::to_value(&relayed).unwrap()["expected_by"],
        "tailnet"
    );
    // The connection says another address than the map: the map's proves nothing.
    write_state(&rig.dir, peer("home", "5.6.7.8:41641"));
    assert!(!verify().await.unwrap().ok);
    // Another exit node in use. Last: the bus watch closes the gate on it, until the next pass.
    write_state(&rig.dir, peer("other", "1.2.3.4:41641"));
    assert!(!verify().await.unwrap().ok);
}
