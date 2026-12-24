//! `tailscale::egress::routes::*` against a stand-in engine: a route is created, changed and
//! removed as the worker's own settings, its auth key goes into the secrets stand-in for this
//! worker only, and no answer carries it. No daemon starts: the worker never ticks here.

mod stand_in;

use std::sync::{Arc, Mutex};

use serde_json::json;
use tailscale::config::WorkerConfig;
use tailscale::egress::Egress;
use tailscale::egress::config::RouteConfig;
use tailscale::egress::routes::{self, ListInput, RemoveInput, SetInput};

struct Rig {
    egress: Egress,
    config: tailscale::config::SharedConfig,
    engine: stand_in::Shared,
}

fn rig() -> Rig {
    let mut config = WorkerConfig::default();
    config.egress.routes.insert(
        "home".into(),
        RouteConfig {
            exit_nodes: vec!["home-router".into()],
            socks5_port: 1055,
            http_port: 1056,
            wireguard_port: 41642,
            ..RouteConfig::default()
        },
    );
    config.validate().unwrap();
    let engine: stand_in::Shared = Arc::new(Mutex::new(stand_in::Engine::default()));
    engine.lock().unwrap().config = Some(config.to_json());
    let shared = config.into_shared();
    let egress = Egress::new(
        shared.clone(),
        stand_in::engine(engine.clone()),
        Arc::new(|_| {}),
    );
    Rig {
        egress,
        config: shared,
        engine,
    }
}

/// The stand-in's secrets and settings as they are now, so no lock is held in a test.
struct Snapshot {
    secrets: std::collections::HashMap<String, (String, Vec<String>)>,
    config: Option<serde_json::Value>,
}

fn snapshot(rig: &Rig) -> Snapshot {
    let engine = rig.engine.lock().unwrap();
    Snapshot {
        secrets: engine.secrets.clone(),
        config: engine.config.clone(),
    }
}

/// What the configuration worker now holds, as the worker reads it on its next change.
fn reload(rig: &Rig) {
    let stored = rig.engine.lock().unwrap().config.clone().unwrap();
    rig.config
        .store(Arc::new(WorkerConfig::from_json(&stored).unwrap()));
}

fn set_input(route: &str, key: Option<&str>) -> SetInput {
    serde_json::from_value(json!({
        "route": route,
        "exit_nodes": ["office-router"],
        "auth_key": key,
    }))
    .unwrap()
}

#[tokio::test]
async fn a_route_is_created_with_its_key_kept_in_secrets_for_this_worker_only() {
    let rig = rig();
    let made = routes::set(
        &rig.egress,
        set_input("office", Some("tskey-auth-SECRETVALUE")),
    )
    .await
    .unwrap();
    // Ports picked past the ones `home` holds.
    assert_eq!(made.proxy, "socks5h://127.0.0.1:1057");
    assert_eq!(made.wireguard_port, 41643);
    assert!(made.has_key);
    assert!(
        !serde_json::to_string(&made)
            .unwrap()
            .contains("SECRETVALUE")
    );

    let engine = snapshot(&rig);
    let (value, consumers) = engine
        .secrets
        .get("TAILSCALE_EGRESS_OFFICE_AUTH_KEY")
        .unwrap();
    assert_eq!(value, "tskey-auth-SECRETVALUE");
    assert_eq!(consumers, &vec!["tailscale".to_string()]);
    let stored = engine.config.clone().unwrap();
    assert_eq!(
        stored["egress"]["routes"]["office"]["auth_key"],
        "secret://TAILSCALE_EGRESS_OFFICE_AUTH_KEY"
    );
    assert_eq!(
        stored["egress"]["routes"]["home"]["socks5_port"], 1055,
        "home is kept"
    );
    assert!(
        !stored.to_string().contains("SECRETVALUE"),
        "settings hold the reference only"
    );

    reload(&rig);
    let listed = routes::list(&rig.egress, ListInput {});
    let names: Vec<&str> = listed.routes.iter().map(|r| r.route.as_str()).collect();
    assert_eq!(names, vec!["home", "office"]);
    assert!(!listed.routes[0].has_key, "home has no key yet");
}

#[tokio::test]
async fn a_change_keeps_what_it_does_not_name_and_a_bad_key_changes_nothing() {
    let rig = rig();
    let changed = routes::set(&rig.egress, set_input("home", None))
        .await
        .unwrap();
    assert_eq!(changed.exit_nodes, vec!["office-router"]);
    assert_eq!(
        changed.proxy, "socks5h://127.0.0.1:1055",
        "its own ports stay"
    );
    assert_eq!(changed.http_proxy.as_deref(), Some("http://127.0.0.1:1056"));

    let before = rig.engine.lock().unwrap().config.clone();
    let error = routes::set(&rig.egress, set_input("office", Some("not a key")))
        .await
        .unwrap_err();
    assert!(error.starts_with("invalid_request:"), "{error}");
    let error = routes::set(&rig.egress, set_input("Office", None))
        .await
        .unwrap_err();
    assert!(error.contains("route name"), "{error}");
    let engine = snapshot(&rig);
    assert_eq!(engine.config, before, "nothing was saved");
    assert!(engine.secrets.is_empty(), "no key was stored");
}

#[tokio::test]
async fn a_route_is_removed_and_its_key_forgotten_on_request() {
    let rig = rig();
    routes::set(&rig.egress, set_input("office", Some("tskey-auth-X")))
        .await
        .unwrap();
    reload(&rig);
    let out = routes::remove(
        &rig.egress,
        RemoveInput {
            route: "office".into(),
            forget_key: true,
        },
    )
    .await
    .unwrap();
    assert!(out.removed && out.key_forgotten);
    let engine = snapshot(&rig);
    assert!(engine.secrets.is_empty());
    let stored = engine.config.clone().unwrap();
    assert!(stored["egress"]["routes"].get("office").is_none());
    assert!(stored["egress"]["routes"].get("home").is_some());
    let error = routes::remove(
        &rig.egress,
        RemoveInput {
            route: "nowhere".into(),
            forget_key: false,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("unknown_route:"), "{error}");
}

#[tokio::test]
async fn a_routes_key_is_stored_replaced_and_deleted_with_the_secrets_workers_token() {
    let rig = rig();
    let dir = std::env::temp_dir().join(format!("tailscale-routes-{}", std::process::id()));
    let token = stand_in::with_manager_token(&rig.engine, &dir);
    // The worker made the route's key itself; the person then gives one of their own.
    tailscale::api::secrets::store(
        rig.egress.engine(),
        "TAILSCALE_EGRESS_OFFICE_AUTH_KEY",
        "tskey-auth-MADE",
        &[],
    )
    .await
    .unwrap();
    assert!(rig.engine.lock().unwrap().worker_created.is_empty());
    let made = routes::set(&rig.egress, set_input("office", Some("tskey-auth-THEIRS")))
        .await
        .unwrap();
    assert!(!serde_json::to_string(&made).unwrap().contains(&token));
    let engine = snapshot(&rig);
    let (value, _) = &engine.secrets["TAILSCALE_EGRESS_OFFICE_AUTH_KEY"];
    assert_eq!(value, "tskey-auth-THEIRS");
    assert!(!engine.config.unwrap().to_string().contains(&token));

    // Another reader was added since: the token deletes it all the same.
    rig.engine
        .lock()
        .unwrap()
        .secrets
        .get_mut("TAILSCALE_EGRESS_OFFICE_AUTH_KEY")
        .unwrap()
        .1
        .push("installer".into());
    reload(&rig);
    let input = RemoveInput {
        route: "office".into(),
        forget_key: true,
    };
    let out = routes::remove(&rig.egress, input).await.unwrap();
    assert!(out.key_forgotten);
    assert!(snapshot(&rig).secrets.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

use iii_sdk::protocol::Caller;
use iii_sdk::{InvocationCtx, scope};
use tailscale::egress::functions::page_only;
use tailscale::egress::routes::{CHOOSE_ID, ChooseInput};

fn invoked_by(worker: Option<&str>) -> InvocationCtx {
    InvocationCtx {
        function_id: CHOOSE_ID.to_string(),
        invocation_id: "inv-1".to_string(),
        caller: worker.map(|name| Caller {
            worker_name: Some(name.to_string()),
            ..Caller::default()
        }),
        activation: None,
        observe_depth: 0,
        metadata: None,
        traceparent: None,
        baggage: None,
    }
}

#[tokio::test]
async fn choosing_an_exit_node_is_for_the_page_alone() {
    // The names the engine gives callers (iii-effect's "Who may call it", measured on iii
    // 0.27.1): a console tab is `browser:<id>`, `iii call` is `iii-cli:call`, an agent's
    // session calls through `harness`.
    for refused in [
        Some("harness"),
        Some("iii-cli:call"),
        Some("other-worker"),
        Some(""),
        None,
    ] {
        let ctx = invoked_by(refused);
        let answer = scope(ctx, async {
            page_only(iii_sdk::current_invocation().as_ref(), CHOOSE_ID)
        })
        .await;
        assert!(
            answer.as_ref().is_err_and(|e| e.starts_with("denied:")),
            "{refused:?}: {answer:?}"
        );
    }
    assert!(
        page_only(None, CHOOSE_ID).is_err(),
        "no invocation: refused"
    );
    for allowed in ["browser:7f3a", "tailscale"] {
        let ctx = invoked_by(Some(allowed));
        assert!(page_only(Some(&ctx), CHOOSE_ID).is_ok(), "{allowed}");
    }
}

#[tokio::test]
async fn choosing_an_exit_node_puts_it_first_in_the_routes_setting() {
    let rig = rig();
    let mut config = (**rig.config.load()).clone();
    config.egress.routes.get_mut("home").unwrap().exit_nodes =
        vec!["exit-a".into(), "office".into()];
    rig.engine.lock().unwrap().config = Some(config.to_json());
    rig.config.store(Arc::new(config));
    let summary = routes::choose(
        &rig.egress,
        ChooseInput {
            route: "home".into(),
            exit_node: "office.example.ts.net.".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        summary.exit_nodes,
        vec!["office.example.ts.net", "exit-a", "office"]
    );
    let stored = snapshot(&rig).config.unwrap();
    assert_eq!(
        stored["egress"]["routes"]["home"]["exit_nodes"],
        json!(["office.example.ts.net", "exit-a", "office"])
    );
    assert_eq!(
        stored["egress"]["routes"]["home"]["socks5_port"], 1055,
        "the rest is kept"
    );
    let error = routes::choose(
        &rig.egress,
        ChooseInput {
            route: "nowhere".into(),
            exit_node: "x".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("unknown_route:"), "{error}");
}

#[tokio::test]
async fn a_locked_route_is_not_set_chosen_or_removed() {
    let rig = rig();
    let mut config = (**rig.config.load()).clone();
    config.egress.routes.get_mut("home").unwrap().locked = true;
    rig.engine.lock().unwrap().config = Some(config.to_json());
    rig.config.store(Arc::new(config));
    let before = snapshot(&rig).config;

    let answers = [
        routes::set(&rig.egress, set_input("home", Some("tskey-auth-X")))
            .await
            .map(|_| ()),
        routes::choose(
            &rig.egress,
            ChooseInput {
                route: "home".into(),
                exit_node: "server".into(),
            },
        )
        .await
        .map(|_| ()),
        routes::remove(
            &rig.egress,
            RemoveInput {
                route: "home".into(),
                forget_key: true,
            },
        )
        .await
        .map(|_| ()),
    ];
    for answer in answers {
        let error = answer.unwrap_err();
        assert!(error.contains("route `home` is locked"), "{error}");
    }
    let engine = snapshot(&rig);
    assert_eq!(engine.config, before, "nothing was saved");
    assert!(engine.secrets.is_empty(), "no key was stored");
    let listed = routes::list(&rig.egress, ListInput {});
    assert!(listed.routes[0].locked, "the list says so");
    // Another route is still free to come.
    routes::set(&rig.egress, set_input("office", None))
        .await
        .unwrap();
}
