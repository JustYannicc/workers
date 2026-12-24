//! `tailscale::keys::*` against a stand-in API: a key's value never comes back.

mod stand_in;

use serde_json::json;
use stand_in::{World, hook_token, world};
use tailscale::functions::keys::{self, CreateInput, KeyInput, KeyType, ListInput};
use wiremock::matchers::{body_partial_json, method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

fn create_input(name: &str) -> CreateInput {
    CreateInput {
        store_as: name.into(),
        key_type: KeyType::Auth,
        description: Some("hub".into()),
        reusable: false,
        ephemeral: false,
        preauthorized: true,
        tags: vec!["tag:hub".into()],
        scopes: vec![],
        expiry_seconds: Some(3600),
        consumers: vec!["installer".into()],
    }
}

#[tokio::test]
async fn a_new_key_is_stored_and_only_its_reference_returned() {
    new_key_is_stored(false).await;
}

#[tokio::test]
async fn a_new_key_for_another_reader_takes_the_secrets_workers_token() {
    new_key_is_stored(true).await;
}

#[tokio::test]
async fn no_key_is_made_for_another_reader_when_the_token_cannot_be_read() {
    let w = world(hook_token(), |_| {}).await;
    let dir = std::env::temp_dir().join(format!("tailscale-unread-{}", std::process::id()));
    stand_in::with_manager_token(&w.engine, &dir);
    std::fs::remove_dir_all(&dir).unwrap();
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&w.server)
        .await;
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.contains("nothing was created"), "{error}");
    assert!(w.engine.lock().unwrap().secrets.is_empty());
}

async fn new_key_is_stored(takes_token: bool) {
    let w = world(hook_token(), |_| {}).await;
    let dir = std::env::temp_dir().join(format!("tailscale-keys-{}", std::process::id()));
    let token = takes_token.then(|| stand_in::with_manager_token(&w.engine, &dir));
    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/keys"))
        .and(body_partial_json(json!({
            "keyType": "auth",
            "expirySeconds": 3600,
            "capabilities": {"devices": {"create": {"preauthorized": true, "tags": ["tag:hub"]}}},
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "k123",
            "key": "tskey-auth-k123-VALUE",
            "created": "2026-12-08T10:00:00Z",
            "expires": "2026-12-08T11:00:00Z",
            "capabilities": {"devices": {"create": {"preauthorized": true, "tags": ["tag:hub"]}}},
        })))
        .expect(1)
        .mount(&w.server)
        .await;

    let created = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap();
    assert_eq!(created.secret, "secret://HUB_AUTH_KEY");
    assert_eq!(created.key.id, "k123");
    assert!(created.key.preauthorized);
    let answer = serde_json::to_string(&created).unwrap();
    assert!(!answer.contains("VALUE"));
    if let Some(token) = token {
        assert!(!answer.contains(&token));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    let engine = w.engine.lock().unwrap();
    let (value, consumers) = engine.secrets.get("HUB_AUTH_KEY").unwrap();
    assert_eq!(value, "tskey-auth-k123-VALUE");
    assert_eq!(
        consumers,
        &vec!["tailscale".to_string(), "installer".to_string()]
    );
}

/// The API makes key k123 once, and answers its deletion, asked `deletes` times, with `status`.
async fn makes_one_key(w: &World, deletes: u64, status: u16) {
    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "k123", "key": "tskey-auth-k123-VALUE"})),
        )
        .expect(1)
        .mount(&w.server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/k123"))
        .respond_with(ResponseTemplate::new(status).set_body_json(json!({"message": "no"})))
        .expect(deletes)
        .mount(&w.server)
        .await;
}

#[tokio::test]
async fn a_key_that_cannot_be_stored_is_deleted_again() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 1, 200).await;
    w.engine.lock().unwrap().fail_store = true;
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.starts_with("secret_unavailable:"), "{error}");
    assert!(error.contains("key k123 was deleted"), "{error}");
    assert!(!error.contains("VALUE"), "{error}");
}

#[tokio::test]
async fn a_key_neither_stored_nor_deleted_is_named() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 1, 403).await;
    w.engine.lock().unwrap().fail_store = true;
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.starts_with("secret_unavailable:"), "{error}");
    assert!(error.contains("key k123 could not be deleted"), "{error}");
    assert!(error.contains("may still be valid there"), "{error}");
    assert!(!error.contains("VALUE"), "{error}");
}

#[tokio::test]
async fn a_key_whose_store_landed_but_answered_an_error_is_kept() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 0, 200).await;
    w.engine.lock().unwrap().store_lands_then_fails = true;
    let created = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap();
    assert_eq!(created.secret, "secret://HUB_AUTH_KEY");
}

/// The secrets worker goes away before it can say whether it stored the key: the key is deleted all
/// the same, and the error says what the name may hold.
#[tokio::test]
async fn a_key_that_may_have_been_stored_is_deleted_and_its_name_pointed_at() {
    for landed in [true, false] {
        let w = world(hook_token(), |_| {}).await;
        makes_one_key(&w, 1, 200).await;
        {
            let mut engine = w.engine.lock().unwrap();
            engine.store_lands_then_fails = landed;
            engine.fail_store = !landed;
            engine.fail_resolve = true;
        }
        let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
            .await
            .unwrap_err();
        assert!(error.contains("key k123 was deleted"), "{error}");
        assert!(
            error.contains("secret://HUB_AUTH_KEY may hold this dead credential"),
            "{error}"
        );
        assert!(!error.contains("VALUE"), "{error}");
        let stored = w
            .engine
            .lock()
            .unwrap()
            .secrets
            .contains_key("HUB_AUTH_KEY");
        assert_eq!(stored, landed);
    }
}

/// Nothing may point at a name as holding a dead credential when it does not: here it is someone
/// else's, and there the key could not be deleted and may work.
#[tokio::test]
async fn a_name_that_may_hold_a_working_credential_is_never_called_dead() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 1, 200).await;
    {
        let mut engine = w.engine.lock().unwrap();
        engine.written_before_store = Some(("HUB_AUTH_KEY".into(), "someone else's".into()));
        engine.fail_resolve = true;
    }
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.starts_with("secret_exists:"), "{error}");
    assert!(error.contains("key k123 was deleted"), "{error}");
    assert!(!error.contains("could not be asked"), "{error}");

    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 1, 500).await;
    {
        let mut engine = w.engine.lock().unwrap();
        engine.store_lands_then_fails = true;
        engine.fail_resolve = true;
    }
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.contains("may hold the working credential"), "{error}");
    assert!(!error.contains("dead"), "{error}");
}

/// The engine connection broke while the key was stored, and the call was sent again: the name is
/// taken, by this very key.
#[tokio::test]
async fn a_key_that_finds_itself_under_the_name_is_kept() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 0, 200).await;
    w.engine.lock().unwrap().written_before_store =
        Some(("HUB_AUTH_KEY".into(), "tskey-auth-k123-VALUE".into()));
    let created = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap();
    assert_eq!(created.secret, "secret://HUB_AUTH_KEY");
}

#[tokio::test]
async fn a_key_whose_name_was_taken_meanwhile_is_deleted_and_the_other_kept() {
    let w = world(hook_token(), |_| {}).await;
    makes_one_key(&w, 1, 200).await;
    w.engine.lock().unwrap().written_before_store =
        Some(("HUB_AUTH_KEY".into(), "someone else's".into()));
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.starts_with("secret_exists:"), "{error}");
    assert!(error.contains("key k123 was deleted"), "{error}");
    assert_eq!(
        w.engine.lock().unwrap().secrets["HUB_AUTH_KEY"].0,
        "someone else's"
    );
}

#[tokio::test]
async fn a_key_answered_without_its_value_is_deleted() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "k9"})))
        .mount(&w.server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/k9"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.contains("key k9 was deleted"), "{error}");
}

#[tokio::test]
async fn no_key_is_made_for_another_reader_while_the_secrets_worker_says_nothing() {
    let w = world(hook_token(), |_| {}).await;
    w.engine.lock().unwrap().fail_status = true;
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.contains("did not answer"), "{error}");
    assert!(error.contains("nothing was created"), "{error}");
    assert!(w.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_taken_name_is_refused_before_a_key_is_minted() {
    let w = world(hook_token(), |_| {}).await;
    w.engine.lock().unwrap().secrets.insert(
        "HUB_AUTH_KEY".into(),
        ("old".into(), vec!["tailscale".into()]),
    );
    let error = keys::create(&w.api, create_input("HUB_AUTH_KEY"))
        .await
        .unwrap_err();
    assert!(error.starts_with("secret_exists:"), "{error}");
    assert!(w.server.received_requests().await.unwrap().is_empty());
    assert_eq!(w.engine.lock().unwrap().secrets["HUB_AUTH_KEY"].0, "old");
}

#[tokio::test]
async fn listing_never_shows_a_value() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .and(query_param("all", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "keys": [
                {"id": "k1", "keyType": "auth", "description": "a", "key": "tskey-auth-LEAK"},
                {"id": "k2", "keyType": "client", "scopes": ["devices:core"], "secret": "LEAK2"},
            ]
        })))
        .mount(&w.server)
        .await;
    let listed = keys::list(&w.api, ListInput { all: true }).await.unwrap();
    assert_eq!(listed.keys.len(), 2);
    assert_eq!(listed.keys[1].scopes, vec!["devices:core"]);
    assert!(!serde_json::to_string(&listed).unwrap().contains("LEAK"));
}

#[tokio::test]
async fn delete_names_the_key() {
    let w = world(hook_token(), |_| {}).await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/k1"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&w.server)
        .await;
    let deleted = keys::delete(
        &w.api,
        KeyInput {
            key_id: "k1".into(),
        },
    )
    .await
    .unwrap();
    assert!(deleted.deleted);
}

fn token_asks(w: &stand_in::World) -> usize {
    w.engine
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(f, _)| f == "auth::get_token")
        .count()
}

#[tokio::test]
async fn a_token_without_an_end_is_used_until_refused_then_asked_for_once() {
    // connect's owner answer when Tailscale's token endpoint gave no expires_in: no expires_at.
    let w = world(
        Some(json!({ "type": "oauth", "access_token": "t-owner" })),
        |_| {},
    )
    .await;
    // The first request is refused (the token was revoked meanwhile), the rest answered.
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({"message": "API token invalid"})),
        )
        .up_to_n_times(1)
        .mount(&w.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"keys": []})))
        .mount(&w.server)
        .await;
    keys::list(&w.api, ListInput { all: false }).await.unwrap();
    assert_eq!(
        token_asks(&w),
        2,
        "asked once, and once again after the refusal"
    );
    // Kept with no end: no new ask while it works.
    keys::list(&w.api, ListInput { all: false }).await.unwrap();
    keys::list(&w.api, ListInput { all: false }).await.unwrap();
    assert_eq!(token_asks(&w), 2);
}

#[tokio::test]
async fn a_token_refused_again_after_one_re_ask_is_unauthorized() {
    let w = world(
        Some(json!({ "type": "oauth", "access_token": "t-owner" })),
        |_| {},
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({"message": "API token invalid"})),
        )
        .mount(&w.server)
        .await;
    let error = keys::list(&w.api, ListInput { all: false })
        .await
        .unwrap_err();
    assert!(error.starts_with("unauthorized:"), "{error}");
    assert_eq!(token_asks(&w), 2, "one ask, one re-ask, no loop");
}
