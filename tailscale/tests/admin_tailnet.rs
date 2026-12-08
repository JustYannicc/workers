//! DNS, users and tailnet settings against a stand-in API.

mod stand_in;

use serde_json::json;
use stand_in::{hook_token, world};
use tailscale::functions::tailnet::{
    self, DnsSetInput, EmptyInput, RoleInput, SettingsSetInput, TailnetSettings, UsersListInput,
};
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

#[tokio::test]
async fn dns_config_round_trips_in_the_api_shape() {
    let w = world(hook_token(), |_| {}).await;
    let api_shape = json!({
        "nameservers": [{"address": "1.1.1.1", "useWithExitNode": true}],
        "splitDNS": {"corp.example": [{"address": "10.0.0.53", "useWithExitNode": false}]},
        "searchPaths": ["corp.example"],
        "preferences": {"magicDNS": true, "overrideLocalDNS": false},
    });
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/dns/configuration"))
        .respond_with(ResponseTemplate::new(200).set_body_json(api_shape.clone()))
        .mount(&w.server)
        .await;
    let config = tailnet::dns_get(&w.api, EmptyInput {}).await.unwrap();
    assert!(config.magic_dns);
    assert_eq!(config.split_dns["corp.example"][0].address, "10.0.0.53");

    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/dns/configuration"))
        .and(body_json(api_shape))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    tailnet::dns_set(&w.api, DnsSetInput { config })
        .await
        .unwrap();
}

#[tokio::test]
async fn users_are_listed_and_roles_checked() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/users"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"users": [{
            "id": "u1", "loginName": "person@example.com", "displayName": "Person",
            "role": "owner", "status": "active", "type": "member", "deviceCount": 9,
            "currentlyConnected": true,
        }]})))
        .mount(&w.server)
        .await;
    let users = tailnet::users_list(
        &w.api,
        UsersListInput {
            kind: Some("all".into()),
            role: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(users.users[0].device_count, 9);

    let error = tailnet::users_role_set(
        &w.api,
        RoleInput {
            user: "u1".into(),
            role: "god".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("invalid_request:"), "{error}");
}

#[tokio::test]
async fn settings_change_only_what_is_given() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("PATCH"))
        .and(path("/api/v2/tailnet/-/settings"))
        .and(body_json(json!({"devicesApprovalOn": true})))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/settings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "devicesApprovalOn": true, "devicesKeyDurationDays": 90, "httpsEnabled": true, "somethingNew": 1,
        })))
        .mount(&w.server)
        .await;
    let settings = tailnet::settings_set(
        &w.api,
        SettingsSetInput {
            settings: TailnetSettings {
                devices_approval_on: Some(true),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(settings.devices_key_duration_days, Some(90));
    let error = tailnet::settings_set(
        &w.api,
        SettingsSetInput {
            settings: TailnetSettings::default(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("invalid_request:"), "{error}");
}

#[test]
fn a_partial_dns_config_is_refused() {
    // POST /dns/configuration replaces everything: a missing field must not mean "off".
    let partial = serde_json::from_value::<DnsSetInput>(json!({"config": {"nameservers": []}}));
    assert!(partial.is_err());
}
