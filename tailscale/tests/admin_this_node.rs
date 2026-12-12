//! The `this-device` node guard: admin-API writes aimed at the node the worker runs on,
//! or at the user who owns it, are refused before anything is sent.

mod stand_in;

use std::path::PathBuf;

use serde_json::json;
use stand_in::{World, hook_token, world_with};
use tailscale::functions::devices::{self, DeviceInput, RoutesInput};
use tailscale::functions::raw::{self, CallInput, HttpMethod};
use tailscale::functions::tailnet::{
    self, DnsConfig, DnsSetInput, SettingsSetInput, TailnetSettings, UserInput,
};
use tailscale::guard::{NodeAction, NodeGuard};
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

fn call_input(method: HttpMethod, path: &str, body: Option<serde_json::Value>) -> CallInput {
    CallInput {
        method,
        path: path.into(),
        query: Default::default(),
        body,
        hujson: false,
        store_secret_as: None,
        consumers: vec![],
    }
}

const THIS_NODE: &str = "nHub1CNTRL";

/// A `tailscale` CLI that answers `status --json` for a node owned by `owner`.
fn fake_cli(name: &str, status: serde_json::Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ts-this-node-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("status.json"), status.to_string()).unwrap();
    let cli = dir.join("tailscale");
    std::fs::write(
        &cli,
        format!(
            "#!/bin/sh\n[ \"$1\" = status ] && cat '{}' && exit 0\nexit 1\n",
            dir.join("status.json").display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    cli
}

fn owned_by(login: &str) -> serde_json::Value {
    json!({
        "Self": {"ID": THIS_NODE, "UserID": 7},
        "User": {"7": {"LoginName": login}}
    })
}

async fn guarded(name: &str, status: serde_json::Value) -> World {
    let cli = fake_cli(name, status);
    world_with(hook_token(), |config| {
        config.tailscale_binary = cli.display().to_string();
        config.node_guard = Some(NodeGuard {
            ports: vec![],
            allow: NodeAction::all_but(&[NodeAction::ThisDevice]),
        });
    })
    .await
}

async fn sent_writes(w: &World) -> usize {
    w.server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.method != wiremock::http::Method::GET)
        .count()
}

#[tokio::test]
async fn this_node_is_refused_by_its_node_id_and_its_numeric_id() {
    let w = guarded("ids", owned_by("person@example.com")).await;
    Mock::given(method("GET"))
        .and(path("/api/v2/device/92960230385"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"nodeId": THIS_NODE})))
        .mount(&w.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v2/device/111"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"nodeId": "nOther"})))
        .mount(&w.server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/device/111"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;

    for device in [THIS_NODE, "92960230385"] {
        let error = devices::delete(
            &w.api,
            DeviceInput {
                device: device.into(),
            },
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("refused:") && error.contains("this-device"),
            "{error}"
        );
        let error = devices::expire(
            &w.api,
            DeviceInput {
                device: device.into(),
            },
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("refused:"), "{error}");
        let error = devices::routes_set(
            &w.api,
            RoutesInput {
                device: device.into(),
                routes: vec![],
            },
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("refused:"), "{error}");
        let error = raw::call(
            &w.api,
            call_input(
                HttpMethod::Post,
                &format!("/device/{device}/expire"),
                Some(json!({})),
            ),
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("refused:"), "{error}");
    }
    assert_eq!(sent_writes(&w).await, 0, "nothing was sent");

    // Another device is changed as usual.
    devices::delete(
        &w.api,
        DeviceInput {
            device: "111".into(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn the_owner_of_this_node_is_not_suspended_or_deleted() {
    let w = guarded("owner", owned_by("person@example.com")).await;
    Mock::given(method("GET"))
        .and(path("/api/v2/users/u123"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "u123", "loginName": "Person@example.com"})),
        )
        .mount(&w.server)
        .await;

    let error = tailnet::users_suspend(
        &w.api,
        UserInput {
            user: "u123".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("refused:") && error.contains("owns"),
        "{error}"
    );
    let error = tailnet::users_delete(
        &w.api,
        UserInput {
            user: "u123".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("refused:"), "{error}");
    let error = raw::call(
        &w.api,
        call_input(HttpMethod::Post, "/users/u123/suspend", Some(json!({}))),
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("refused:"), "{error}");
    assert_eq!(sent_writes(&w).await, 0, "nothing was sent");
}

#[tokio::test]
async fn an_unreadable_node_refuses_rather_than_guesses() {
    let w = world_with(hook_token(), |config| {
        config.tailscale_binary = "/nonexistent/tailscale".into();
        config.node_guard = Some(NodeGuard {
            ports: vec![],
            allow: NodeAction::all_but(&[NodeAction::ThisDevice]),
        });
    })
    .await;
    let error = devices::delete(
        &w.api,
        DeviceInput {
            device: "111".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("refused:") && error.contains("could not be read"),
        "{error}"
    );
    assert_eq!(sent_writes(&w).await, 0);
}

#[tokio::test]
async fn without_the_setting_nothing_is_checked() {
    let w = world_with(hook_token(), |config| {
        config.tailscale_binary = "/nonexistent/tailscale".into();
    })
    .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/v2/device/{THIS_NODE}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    devices::delete(
        &w.api,
        DeviceInput {
            device: THIS_NODE.into(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_node_whose_owner_cannot_be_read_refuses_user_changes() {
    // Not tagged, and no owner in what the local client says.
    let w = guarded("no-owner", json!({"Self": {"ID": THIS_NODE, "UserID": 7}})).await;
    let error = tailnet::users_suspend(
        &w.api,
        UserInput {
            user: "u123".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("refused:") && error.contains("who owns"),
        "{error}"
    );
    assert_eq!(sent_writes(&w).await, 0);
}

#[tokio::test]
async fn a_tagged_node_has_no_owner_to_protect() {
    let w = guarded(
        "tagged",
        json!({"Self": {"ID": THIS_NODE, "UserID": 9, "Tags": ["tag:hub"]}}),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/api/v2/users/u123/suspend"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v2/users/u123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "u123"})))
        .mount(&w.server)
        .await;
    tailnet::users_suspend(
        &w.api,
        UserInput {
            user: "u123".into(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn tailnet_wide_https_and_magicdns_stay_on() {
    let w = guarded("tailnet-wide", owned_by("person@example.com")).await;
    let error = tailnet::settings_set(
        &w.api,
        SettingsSetInput {
            settings: TailnetSettings {
                https_enabled: Some(false),
                ..TailnetSettings::default()
            },
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("refused:") && error.contains("HTTPS"),
        "{error}"
    );
    let error = tailnet::dns_set(
        &w.api,
        DnsSetInput {
            config: DnsConfig {
                nameservers: vec![],
                split_dns: Default::default(),
                search_paths: vec![],
                magic_dns: false,
                override_local_dns: false,
            },
        },
    )
    .await
    .unwrap_err();
    assert!(error.contains("MagicDNS"), "{error}");
    for (method, path, body) in [
        (
            HttpMethod::Patch,
            "/tailnet/-/settings",
            json!({"httpsEnabled": false}),
        ),
        (
            HttpMethod::Post,
            "/tailnet/-/dns/preferences",
            json!({"magicDNS": false}),
        ),
        (
            HttpMethod::Post,
            "/tailnet/-/dns/configuration",
            json!({"preferences": {"magicDNS": false}}),
        ),
        // However the body says it, or leaves it out: tailnet-wide writes go through the typed
        // functions, which check them.
        (
            HttpMethod::Patch,
            "/tailnet/-/settings",
            json!({"HttpsEnabled": false}),
        ),
        (HttpMethod::Post, "/tailnet/-/dns/preferences", json!({})),
        (
            HttpMethod::Post,
            "/tailnet/-/dns/nameservers",
            json!({"dns": []}),
        ),
        (HttpMethod::Delete, "/tailnet/-/tailnet", json!(null)),
        (HttpMethod::Patch, "/tailnet/-/SETTINGS", json!({})),
        (
            HttpMethod::Delete,
            "/tailnet/-/services/svc:web",
            json!(null),
        ),
        (HttpMethod::Delete, "/tailnet/-", json!(null)),
    ] {
        let body = (!body.is_null()).then_some(body);
        let error = raw::call(&w.api, call_input(method, path, body))
            .await
            .unwrap_err();
        assert!(error.starts_with("refused:"), "{path}: {error}");
    }
    assert_eq!(sent_writes(&w).await, 0, "nothing was sent");
}
