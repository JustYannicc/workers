//! The worker registers Tailscale with connect, so a person connects it on the Connections page.
//! The stand-in engine answers `engine::functions::list` and `connect::services::register` as
//! the shapes in workers/connect/src/contracts.ts say: the register answer is
//! `{ service, sign_in_url }`, a refusal a failed call carrying connect's phrase.

mod stand_in;

use std::sync::{Arc, Mutex};

use serde_json::json;
use tailscale::connect::{self, Row};

fn engine(connect_register: Option<Result<serde_json::Value, String>>) -> stand_in::Shared {
    let shared = engine_listing(connect_register, Some(Ok(listed(Some("tailscale")))));
    shared.lock().unwrap().register_schema = Some(register_schema(true));
    shared
}

fn engine_listing(
    connect_register: Option<Result<serde_json::Value, String>>,
    connect_services: Option<Result<serde_json::Value, String>>,
) -> stand_in::Shared {
    Arc::new(Mutex::new(stand_in::Engine {
        connect_register,
        connect_services,
        register_schema: Some(register_schema(true)),
        ..stand_in::Engine::default()
    }))
}

/// `connect::services::list` as contracts.ts shapes it: the service's row, with `read_by_owner`
/// only when connect reads its tokens to its worker. Today's main drops `read_by` from a
/// `client_credentials` description it takes, so its row carries no `read_by_owner`.
fn listed(read_by_owner: Option<&str>) -> serde_json::Value {
    let mut row = json!({
        "id": "tailscale", "name": "Tailscale", "suite": "tailscale", "owner": "tailscale",
        "accounts": [], "sign_in_url": "/connect/start?service=tailscale",
    });
    if let Some(owner) = read_by_owner {
        row["read_by_owner"] = json!(owner);
    }
    json!({ "services": [row] })
}

fn registrations(shared: &stand_in::Shared) -> Vec<serde_json::Value> {
    shared
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(f, _)| f == connect::REGISTER_FN)
        .map(|(_, p)| p.clone())
        .collect()
}

#[tokio::test]
async fn the_exact_description_is_sent_when_connect_serves_registrations() {
    let shared = engine(Some(Ok(json!({
        "service": "tailscale", "sign_in_url": "/connect/start?service=tailscale",
    }))));
    let row = connect::register(&stand_in::engine(shared.clone())).await;
    assert_eq!(row, Row::Registered);
    let sent = registrations(&shared);
    // First with no form; the form only once connect's list says it reads the tokens to us.
    assert_eq!(sent.len(), 2);
    assert!(sent[0]["connecting"].get("key_from").is_none());
    assert_eq!(sent[0]["auth"], sent[1]["auth"], "the same auth both times");
    assert_eq!(
        sent[1],
        json!({
            "id": "tailscale",
            "name": "Tailscale",
            "api": { "base_url": "https://api.tailscale.com" },
            "auth": {
                "type": "client_credentials",
                "token_endpoint": "https://api.tailscale.com/api/v2/oauth/token",
                "scopes": ["all"],
                "auth_method": "post",
                "read_by": "owner",
            },
            "connecting": {
                "adds": "managing devices, access rules, DNS, keys and users",
                "without": {
                    "has": "This server's own Tailscale connection",
                    "read": "tailscale::connected",
                },
                "key_from": {
                    "url": "https://console.tailscale.com/admin/settings/trust-credentials",
                    "how": "Open the link, press Credential and choose OAuth. Under scopes tick All, both Read and Write, then press Generate credential. Paste the client ID and the client secret here.",
                },
            },
        })
    );
    // connect's ConnectingText: at most 300 characters each.
    let how = sent[1]["connecting"]["key_from"]["how"].as_str().unwrap();
    assert!(how.chars().count() <= 300);
}

#[tokio::test]
async fn every_registration_says_what_works_without_an_account() {
    // Where connect reads the tokens to us: the row with no form first, then the one with it.
    let with_form = engine(Some(Ok(
        json!({ "service": "tailscale", "sign_in_url": "/x" }),
    )));
    connect::register(&stand_in::engine(with_form.clone())).await;
    // Where it cannot yet: only the one with no form.
    let with_none = engine(Some(Ok(
        json!({ "service": "tailscale", "sign_in_url": "/x" }),
    )));
    with_none.lock().unwrap().register_schema = Some(register_schema(false));
    connect::register(&stand_in::engine(with_none.clone())).await;
    let mut sent = sent_connecting(&with_form);
    sent.extend(sent_connecting(&with_none));
    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent.iter()
            .map(|c| c.get("not_yet").is_some())
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    let offered: Vec<&str> = tailscale::functions::catalog()
        .iter()
        .map(|spec| spec.function_id)
        .collect();
    for connecting in sent {
        assert_eq!(
            connecting["adds"],
            "managing devices, access rules, DNS, keys and users"
        );
        let without = &connecting["without"];
        // connect's limits: at most 60 characters, no full stop, and a read of this worker's own.
        let has = without["has"].as_str().unwrap();
        assert!(has.chars().count() <= 60 && !has.ends_with('.'), "{has}");
        assert!(offered.contains(&without["read"].as_str().unwrap()));
    }
}

#[tokio::test]
async fn no_registration_is_sent_without_connect() {
    let shared = engine(None);
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::Absent
    );
    assert!(registrations(&shared).is_empty());
}

#[tokio::test]
async fn a_refused_registration_is_an_answer_not_a_failure() {
    let shared = engine(Some(Err(
        "remote error (ServiceRejected): The service was not registered: its sign-in is not one connect takes".to_string(),
    )));
    let row = connect::register(&stand_in::engine(shared.clone())).await;
    assert_eq!(row, Row::Refused);
    assert_eq!(registrations(&shared).len(), 1);
    assert!(
        registrations(&shared)[0]["connecting"]
            .get("key_from")
            .is_none()
    );
}

#[tokio::test]
async fn a_connect_that_drops_owner_reads_does_not_count_as_registered() {
    // Registration succeeds with read_by dropped, and the list shows no owner reads:
    // auth::get_token would answer null, so the row goes back to offering no form.
    let shared = engine_listing(
        Some(Ok(
            json!({ "service": "tailscale", "sign_in_url": "/connect/start?service=tailscale" }),
        )),
        Some(Ok(listed(None))),
    );
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::NotYet
    );
    // Another worker reading its tokens is no better.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(listed(Some("someone-else")))),
    );
    assert_eq!(
        connect::register(&stand_in::engine(shared)).await,
        Row::NotYet
    );
    // A list that cannot be read yet is asked again later, not counted either way.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Err("remote error (TIMEOUT): no answer".to_string())),
    );
    assert_eq!(
        connect::register(&stand_in::engine(shared)).await,
        Row::Unconfirmed
    );
}

/// `connect::services::register`'s `request_schema` as `engine::functions::info` answers it
/// (iii 0.27.1: `{ function_id, request_schema, response_schema, … }`), cut to the auth union.
fn register_schema(read_by: bool) -> serde_json::Value {
    let mut client = json!({
        "type": "object",
        "properties": {
            "auth_method": { "enum": ["basic", "post"] },
            "scopes": { "type": "array", "items": { "type": "string" } },
            "token_endpoint": { "type": "string" },
            "type": { "type": "string", "enum": ["client_credentials"] },
        },
        "required": ["token_endpoint", "type"],
    });
    if read_by {
        client["properties"]["read_by"] = json!({ "type": "string", "enum": ["owner"] });
    }
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "anyOf": [{ "type": "object", "properties": { "auth": { "anyOf": [
            { "type": "object", "properties": {
                "token_endpoint": { "type": "string" },
                "type": { "type": "string", "enum": ["oauth2"] },
            } },
            client,
        ] } } }],
    })
}

fn sent_connecting(shared: &stand_in::Shared) -> Vec<serde_json::Value> {
    registrations(shared)
        .iter()
        .map(|d| d["connecting"].clone())
        .collect()
}

#[tokio::test]
async fn a_connect_without_owner_reads_gets_a_row_with_no_form() {
    // Today's main: its schema has no read_by on client_credentials.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(listed(None))),
    );
    shared.lock().unwrap().register_schema = Some(register_schema(false));
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::NotYet
    );
    let connecting = sent_connecting(&shared);
    assert_eq!(
        connecting.len(),
        1,
        "registered once, already without a form"
    );
    assert!(connecting[0].get("key_from").is_none());
    assert!(connecting[0]["not_yet"].as_str().unwrap().chars().count() <= 300);
}

#[tokio::test]
async fn a_connect_that_offers_owner_reads_and_then_drops_them_gets_no_form_either() {
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(listed(None))),
    );
    shared.lock().unwrap().register_schema = Some(register_schema(true));
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::NotYet
    );
    let connecting = sent_connecting(&shared);
    assert!(
        connecting.iter().all(|c| c.get("key_from").is_none()),
        "the form never goes up: {connecting:?}"
    );
}

/// Whether any registration sent so far showed the form.
fn form_shown(shared: &stand_in::Shared) -> bool {
    sent_connecting(shared)
        .iter()
        .any(|c| c.get("key_from").is_some())
}

#[tokio::test]
async fn the_form_never_shows_while_connect_is_not_sure_or_refuses_it() {
    // Not listed yet: the row has no form.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(json!({ "services": [] }))),
    );
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::Unconfirmed
    );
    assert!(!form_shown(&shared));
    // The list cannot be read: the same.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Err("remote error (TIMEOUT): no answer".to_string())),
    );
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::Unconfirmed
    );
    assert!(!form_shown(&shared));
    // Listed without owner reads, asked again and again: never the form.
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(listed(None))),
    );
    for _ in 0..3 {
        assert_eq!(
            connect::register(&stand_in::engine(shared.clone())).await,
            Row::NotYet
        );
    }
    assert!(!form_shown(&shared));
    // Owner reads confirmed, and the registration with the form refused: the row keeps the
    // registration it had, with no form.
    let shared = engine(Some(Ok(
        json!({ "service": "tailscale", "sign_in_url": "/x" }),
    )));
    shared.lock().unwrap().connect_register_ok_calls = Some(1);
    assert_eq!(
        connect::register(&stand_in::engine(shared.clone())).await,
        Row::NotYet
    );
    let sent = registrations(&shared);
    assert_eq!(sent.len(), 2);
    assert!(
        sent[0]["connecting"].get("not_yet").is_some(),
        "the one connect took"
    );
}

#[tokio::test]
async fn a_row_connect_does_not_list_is_not_sure_yet() {
    let shared = engine_listing(
        Some(Ok(json!({ "service": "tailscale", "sign_in_url": "/x" }))),
        Some(Ok(json!({ "services": [] }))),
    );
    shared.lock().unwrap().register_schema = Some(register_schema(true));
    assert_eq!(
        connect::register(&stand_in::engine(shared)).await,
        Row::Unconfirmed
    );
}

#[test]
fn owner_reads_are_read_from_the_schema() {
    assert!(connect::owner_reads_offered(&register_schema(true)));
    assert!(!connect::owner_reads_offered(&register_schema(false)));
}
