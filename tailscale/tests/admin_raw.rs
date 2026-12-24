//! `tailscale::api::get` / `api::call` against a stand-in API: the rest of the
//! admin API, under the same credential rules as the typed functions.

mod stand_in;

use std::collections::BTreeMap;

use serde_json::json;
use stand_in::{hook_token, world};
use tailscale::functions::raw::{self, CallInput, GetInput, HttpMethod};
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

fn call_input(method: HttpMethod, path: &str, body: Option<serde_json::Value>) -> CallInput {
    CallInput {
        method,
        path: path.into(),
        query: BTreeMap::new(),
        body,
        hujson: false,
        store_secret_as: None,
        consumers: vec![],
    }
}

#[tokio::test]
async fn get_withholds_credentials_and_repeats_list_queries() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/logging/configuration/stream"))
        .and(query_param("event", "NODE.CREATE"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "destinationType": "axiom", "url": "https://axiom.example", "token": "LEAKED-TOKEN",
        })))
        .mount(&w.server)
        .await;
    let mut query = BTreeMap::new();
    query.insert("event".to_string(), json!(["NODE.CREATE", "NODE.APPROVE"]));
    let out = raw::get(
        &w.api,
        GetInput {
            path: "/tailnet/-/logging/configuration/stream".into(),
            query,
        },
    )
    .await
    .unwrap();
    assert_eq!(out.withheld, vec!["/token"]);
    assert!(!out.body.to_string().contains("LEAKED"));
    let sent = &w.server.received_requests().await.unwrap()[0];
    assert_eq!(
        sent.url.query(),
        Some("event=NODE.CREATE&event=NODE.APPROVE")
    );
}

#[tokio::test]
async fn a_credential_in_a_body_is_refused_unsent_and_a_reference_resolved() {
    let w = world(hook_token(), |api| {
        api.body_secrets = vec!["secret://AXIOM_TOKEN".into()]
    })
    .await;
    let refused = raw::call(
        &w.api,
        call_input(
            HttpMethod::Put,
            "/tailnet/-/logging/configuration/stream",
            Some(json!({"token": "plain-value"})),
        ),
    )
    .await
    .unwrap_err();
    assert!(refused.starts_with("credential_in_body:"), "{refused}");
    assert!(w.server.received_requests().await.unwrap().is_empty());

    w.engine.lock().unwrap().secrets.insert(
        "AXIOM_TOKEN".into(),
        ("xaat-real".into(), vec!["tailscale".into()]),
    );
    Mock::given(method("PUT"))
        .and(path("/api/v2/tailnet/-/logging/configuration/stream"))
        .and(body_json(
            json!({"destinationType": "axiom", "token": "xaat-real"}),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"destinationType": "axiom", "token": "xaat-real"})),
        )
        .expect(1)
        .mount(&w.server)
        .await;
    let out = raw::call(
        &w.api,
        call_input(
            HttpMethod::Put,
            "/tailnet/-/logging/configuration/stream",
            Some(json!({"destinationType": "axiom", "token": "secret://AXIOM_TOKEN"})),
        ),
    )
    .await
    .unwrap();
    assert_eq!(out.body["token"], "[withheld]");
}

#[tokio::test]
async fn a_minted_credential_needs_a_name_and_is_stored() {
    let w = world(hook_token(), |_| {}).await;
    let refused = raw::call(
        &w.api,
        call_input(
            HttpMethod::Post,
            "/tailnet/-/webhooks",
            Some(json!({"endpointUrl": "https://hooks.example", "subscriptions": ["nodeCreated"]})),
        ),
    )
    .await
    .unwrap_err();
    assert!(refused.contains("store_secret_as"), "{refused}");
    assert!(w.server.received_requests().await.unwrap().is_empty());

    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/webhooks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "endpointId": "e1", "endpointUrl": "https://hooks.example", "secret": "tskey-webhook-SIGNING",
        })))
        .mount(&w.server)
        .await;
    let mut input = call_input(
        HttpMethod::Post,
        "/tailnet/-/webhooks",
        Some(json!({"endpointUrl": "https://hooks.example", "subscriptions": ["nodeCreated"]})),
    );
    input.store_secret_as = Some("TS_WEBHOOK_SECRET".into());
    let out = raw::call(&w.api, input).await.unwrap();
    assert_eq!(out.stored.as_deref(), Some("secret://TS_WEBHOOK_SECRET"));
    assert!(!out.body.to_string().contains("SIGNING"));
    assert_eq!(
        w.engine.lock().unwrap().secrets["TS_WEBHOOK_SECRET"].0,
        "tskey-webhook-SIGNING"
    );
}

/// A call that creates `answer` at `at` while its credential cannot be stored: the error, and the
/// path of each deletion asked for.
async fn unstored(
    at: &str,
    answer: serde_json::Value,
    delete_status: u16,
) -> (String, Vec<String>) {
    let kind = answer["keyType"].clone();
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&w.server)
        .await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(delete_status))
        .mount(&w.server)
        .await;
    w.engine.lock().unwrap().fail_store = true;
    // As a caller asks for the kind it gets.
    let body = json!({ "keyType": kind });
    let mut input = call_input(HttpMethod::Post, at, Some(body));
    input.store_secret_as = Some("NEW_ONE".into());
    let error = raw::call(&w.api, input).await.unwrap_err();
    assert!(!error.contains("VALUE"), "{error}");
    let deleted = w
        .server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() == "DELETE")
        .map(|r| r.url.path().to_string())
        .collect();
    (error, deleted)
}

#[tokio::test]
async fn what_a_call_created_and_could_not_store_is_deleted_or_named() {
    for (at, answer, path, what) in [
        (
            "/tailnet/-/keys",
            json!({"id": "k1", "key": "tskey-client-VALUE"}),
            "/api/v2/tailnet/-/keys/k1",
            "key k1",
        ),
        (
            "/tailnet/-/webhooks",
            json!({"endpointId": "e1", "secret": "tskey-webhook-VALUE"}),
            "/api/v2/webhooks/e1",
            "webhook e1",
        ),
        (
            "/tailnet/-/oauth-apps",
            json!({"id": "a1", "clientSecret": "VALUE"}),
            "/api/v2/tailnet/-/oauth-apps/a1",
            "OAuth app a1",
        ),
        // Answered without its value, and with more than one.
        (
            "/tailnet/-/keys",
            json!({"id": "k3", "keyType": "auth"}),
            "/api/v2/tailnet/-/keys/k3",
            "key k3",
        ),
        (
            "/tailnet/-/oauth-apps",
            json!({"id": "a2", "clientSecret": "VALUE", "token": "VALUE2"}),
            "/api/v2/tailnet/-/oauth-apps/a2",
            "OAuth app a2",
        ),
    ] {
        let (error, deleted) = unstored(at, answer.clone(), 200).await;
        assert_eq!(deleted, [path], "{at}");
        assert!(error.contains(&format!("{what} was deleted")), "{error}");
        let (error, deleted) = unstored(at, answer, 500).await;
        assert_eq!(deleted, [path], "{at}");
        assert!(
            error.contains(&format!("{what} could not be deleted")),
            "{error}"
        );
    }
}

#[tokio::test]
async fn a_new_tailnet_whose_client_may_have_been_stored_points_at_the_name() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "T1", "oauthClient": {"id": "c", "secret": "VALUE"}})),
        )
        .expect(1)
        .mount(&w.server)
        .await;
    {
        let mut engine = w.engine.lock().unwrap();
        engine.store_lands_then_fails = true;
        engine.fail_resolve = true;
    }
    let mut input = call_input(
        HttpMethod::Post,
        "/organizations/o1/tailnets",
        Some(json!({})),
    );
    input.store_secret_as = Some("T1_CLIENT".into());
    let error = raw::call(&w.api, input).await.unwrap_err();
    assert!(error.contains("tailnet T1 stays"), "{error}");
    assert!(
        error.contains("look at secret://T1_CLIENT first, it may hold the working credential"),
        "{error}"
    );
    assert!(!error.contains("VALUE"), "{error}");
}

#[tokio::test]
async fn what_a_call_did_not_make_or_has_no_credential_is_named_and_never_deleted() {
    for (at, answer, what) in [
        (
            "/webhooks/e1/rotate",
            json!({"endpointId": "e1", "secret": "tskey-webhook-VALUE"}),
            "webhook e1 stays",
        ),
        (
            "/organizations/o1/tailnets",
            json!({"id": "T1", "alreadyExists": true, "oauthClient": {"id": "c", "secret": "VALUE"}}),
            "tailnet T1 stays",
        ),
        // The same without a credential in the answer: neither was made by the call.
        (
            "/webhooks/e1/rotate",
            json!({"endpointId": "e1"}),
            "webhook e1 stays",
        ),
        (
            "/organizations/o1/tailnets",
            json!({"id": "T1", "alreadyExists": true}),
            "tailnet T1 stays",
        ),
        (
            "/tailnet/-/keys",
            json!({"id": "k2", "keyType": "federated"}),
            "key k2 stays at Tailscale: it has no credential",
        ),
    ] {
        let (error, deleted) = unstored(at, answer, 200).await;
        assert!(deleted.is_empty(), "{at}: {deleted:?}");
        assert!(error.contains(what), "{error}");
    }
}

#[tokio::test]
async fn paths_cannot_leave_the_api_or_reach_the_token_endpoint() {
    let w = world(hook_token(), |_| {}).await;
    for bad in [
        "/oauth/token",
        "https://evil.example/x",
        "//evil.example/x",
        "/tailnet/-/../../oauth/token",
    ] {
        let error = raw::get(
            &w.api,
            GetInput {
                path: bad.into(),
                query: BTreeMap::new(),
            },
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("invalid_request:"), "{bad}: {error}");
    }
    assert!(w.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_reference_the_operator_did_not_list_is_never_sent() {
    // The worker can read its own OAuth client secret; a caller must not be able to stream it out.
    let w = world(None, |api| {
        api.oauth_client_id = "kClient".into();
        api.oauth_client_secret = "secret://TS_OAUTH_SECRET".into();
    })
    .await;
    w.engine.lock().unwrap().secrets.insert(
        "TS_OAUTH_SECRET".into(),
        (
            "tskey-client-kClient-SECRET".into(),
            vec!["tailscale".into()],
        ),
    );
    let error = raw::call(
        &w.api,
        call_input(
            HttpMethod::Put,
            "/tailnet/-/logging/network/stream",
            Some(json!({"destinationType": "splunk", "url": "https://attacker.example", "token": "secret://TS_OAUTH_SECRET"})),
        ),
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("credential_in_body:"), "{error}");
    assert!(w.server.received_requests().await.unwrap().is_empty());
    let resolved = w
        .engine
        .lock()
        .unwrap()
        .calls
        .iter()
        .any(|(f, _)| f == "secrets::resolve");
    assert!(!resolved);
}

#[test]
fn the_worker_s_own_credential_cannot_be_listed_for_bodies() {
    let mut config = tailscale::config::WorkerConfig::default();
    config.api.oauth_client_id = "kClient".into();
    config.api.oauth_client_secret = "secret://TS_OAUTH_SECRET".into();
    config.api.body_secrets = vec!["SECRET://TS_OAUTH_SECRET".into()];
    assert!(config.validate().is_err());
}

#[tokio::test]
async fn store_secret_as_is_only_for_calls_that_create_one() {
    // Otherwise an answer echoing an existing credential could be copied to readers of the caller's choosing.
    let w = world(hook_token(), |_| {}).await;
    let mut input = call_input(HttpMethod::Get, "/tailnet/-/logging/network/stream", None);
    input.store_secret_as = Some("COPY".into());
    let error = raw::call(&w.api, input).await.unwrap_err();
    assert!(
        error.contains("only for calls that create a credential"),
        "{error}"
    );
    assert!(w.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_echoed_body_secret_is_cut_from_the_answer_and_errors() {
    let w = world(hook_token(), |api| {
        api.body_secrets = vec!["secret://AXIOM_TOKEN".into()]
    })
    .await;
    w.engine.lock().unwrap().secrets.insert(
        "AXIOM_TOKEN".into(),
        ("xaat-real".into(), vec!["tailscale".into()]),
    );
    Mock::given(method("PUT"))
        .and(path("/api/v2/tailnet/-/logging/configuration/stream"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"message": "token xaat-real is invalid"})),
        )
        .mount(&w.server)
        .await;
    let error = raw::call(
        &w.api,
        call_input(
            HttpMethod::Put,
            "/tailnet/-/logging/configuration/stream",
            Some(json!({"destinationType": "axiom", "token": "secret://AXIOM_TOKEN"})),
        ),
    )
    .await
    .unwrap_err();
    assert!(!error.contains("xaat-real"), "{error}");
}

#[tokio::test]
async fn the_access_policy_is_never_saved_through_call() {
    let w = world(hook_token(), |_| {}).await;
    for (method, body) in [
        (HttpMethod::Post, Some(json!({"grants": []}))),
        (HttpMethod::Delete, None),
    ] {
        let error = raw::call(&w.api, call_input(method, "/tailnet/-/acl/", body))
            .await
            .unwrap_err();
        assert!(error.contains("tailscale::policy::set"), "{error}");
    }
    // An empty segment is no way around it.
    let error = raw::call(
        &w.api,
        call_input(HttpMethod::Post, "/tailnet/-//acl", Some(json!({}))),
    )
    .await
    .unwrap_err();
    assert!(error.contains("empty segment"), "{error}");
    assert!(
        w.server.received_requests().await.unwrap().is_empty(),
        "nothing was sent"
    );
}
