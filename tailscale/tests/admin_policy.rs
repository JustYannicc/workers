//! `tailscale::policy::*` against a stand-in that keeps a policy file and its
//! etag, validates like the admin API (400 for a file that does not parse, a
//! message and per-source errors for failing tests) and refuses a stale save.

mod stand_in;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use stand_in::{World, hook_token, world};
use tailscale::functions::policy::{self, GetInput, PolicyInput, RollbackInput, SetInput};
use wiremock::matchers::{method, path};
use wiremock::{Mock, Request, Respond, ResponseTemplate};

const TODAY: &str = "{\n  // everyone reaches everything\n  \"grants\": [{\"src\": [\"*\"], \"dst\": [\"*\"], \"ip\": [\"*\"]}],\n}";
const CLOSED: &str = "{\n  \"tagOwners\": {\"tag:tv\": [\"autogroup:admin\"]},\n  \"grants\": [{\"src\": [\"autogroup:member\"], \"dst\": [\"*\"], \"ip\": [\"*\"]}],\n  \"tests\": [{\"src\": \"tag:tv\", \"deny\": [\"tag:hub:49134\"]}],\n}";

#[derive(Default)]
struct Tailnet {
    policy: String,
    version: u32,
    saves: u32,
    /// The body of every validate call, as sent.
    validated: Vec<String>,
    /// Save, then answer 503 (a timeout after the change landed).
    fail_after_save: bool,
}

fn etag(version: u32) -> String {
    format!("\"v{version}\"")
}

#[derive(Clone)]
struct PolicyApi(Arc<Mutex<Tailnet>>);

impl Respond for PolicyApi {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut tailnet = self.0.lock().unwrap();
        let body = String::from_utf8_lossy(&request.body).to_string();
        match (request.method.as_str(), request.url.path()) {
            ("GET", "/api/v2/tailnet/-/acl") => ResponseTemplate::new(200)
                .insert_header("ETag", etag(tailnet.version).as_str())
                .insert_header("Content-Type", "application/hujson")
                .set_body_string(tailnet.policy.clone()),
            ("POST", "/api/v2/tailnet/-/acl") => {
                let if_match = request
                    .headers
                    .get("if-match")
                    .and_then(|v| v.to_str().ok());
                if if_match != Some(etag(tailnet.version).as_str()) {
                    return ResponseTemplate::new(412)
                        .set_body_json(json!({"message": "precondition failed"}));
                }
                tailnet.policy = body;
                tailnet.version += 1;
                tailnet.saves += 1;
                if tailnet.fail_after_save {
                    return ResponseTemplate::new(503);
                }
                ResponseTemplate::new(200)
                    .insert_header("ETag", etag(tailnet.version).as_str())
                    .insert_header("Content-Type", "application/hujson")
                    .set_body_string(tailnet.policy.clone())
            }
            ("POST", "/api/v2/tailnet/-/acl/validate") => {
                tailnet.validated.push(body.clone());
                if body.contains("BROKEN") {
                    ResponseTemplate::new(400)
                        .set_body_json(json!({"message": "line 2: unexpected token"}))
                } else if body.contains("tag:hub:3113") && body.contains("\"accept\"") {
                    ResponseTemplate::new(200).set_body_json(json!({
                        "message": "test(s) failed",
                        "data": [{"user": "person@example.com", "errors": ["tag:hub:3113 should be accepted"]}],
                    }))
                } else {
                    ResponseTemplate::new(200).set_body_json(json!({}))
                }
            }
            _ => ResponseTemplate::new(404),
        }
    }
}

async fn tailnet(required: Vec<Value>) -> (World, Arc<Mutex<Tailnet>>) {
    let w = world(hook_token(), |api| api.policy_required_tests = required).await;
    let state = Arc::new(Mutex::new(Tailnet {
        policy: TODAY.into(),
        version: 1,
        ..Tailnet::default()
    }));
    Mock::given(path("/api/v2/tailnet/-/acl"))
        .respond_with(PolicyApi(state.clone()))
        .mount(&w.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/acl/validate"))
        .respond_with(PolicyApi(state.clone()))
        .mount(&w.server)
        .await;
    (w, state)
}

#[tokio::test]
async fn set_saves_a_valid_policy_and_rollback_restores_the_old_one() {
    let (w, tailnet) = tailnet(vec![]).await;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    assert_eq!(
        read.policy, TODAY,
        "HuJSON comes back as stored, comments included"
    );

    let saved = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag.clone(),
        },
    )
    .await
    .unwrap();
    assert!(saved.validation.valid);
    assert_eq!(saved.previous_etag, read.etag);
    assert_eq!(tailnet.lock().unwrap().policy, CLOSED);

    let back = policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: saved.rollback_id.clone(),
            force: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, TODAY);
    assert_ne!(back.rollback_id, saved.rollback_id);

    // The rollback can itself be undone.
    policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: back.rollback_id,
            force: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, CLOSED);
}

#[tokio::test]
async fn an_invalid_policy_saves_nothing() {
    let (w, tailnet) = tailnet(vec![]).await;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let error = policy::set(
        &w.api,
        SetInput {
            policy: "{ BROKEN".into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("policy_invalid:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
    assert!(
        w.engine.lock().unwrap().state.is_empty(),
        "nothing kept for an unsaved policy"
    );
}

#[tokio::test]
async fn required_tests_guard_against_a_lockout() {
    // "My own devices must keep reaching the console": a policy that drops them fails.
    let required = vec![json!({"src": "person@example.com", "accept": ["tag:hub:3113"]})];
    let (w, tailnet) = tailnet(required).await;

    let checked = policy::validate(
        &w.api,
        PolicyInput {
            policy: CLOSED.into(),
        },
    )
    .await
    .unwrap();
    assert!(!checked.valid);
    assert_eq!(checked.required_tests, 1);
    assert_eq!(
        checked.failures[0].errors,
        vec!["tag:hub:3113 should be accepted"]
    );
    // The required test was sent inside a copy of the policy, beside its own test.
    let sent: Value =
        serde_json::from_str(tailnet.lock().unwrap().validated.last().unwrap()).unwrap();
    assert_eq!(sent["tests"].as_array().unwrap().len(), 2);

    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let error = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap_err();
    assert!(error.contains("should be accepted"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
}

#[tokio::test]
async fn a_stale_etag_saves_nothing() {
    let (w, tailnet) = tailnet(vec![]).await;
    let error = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: "\"v0\"".into(),
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("conflict:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
}

#[tokio::test]
async fn rollback_refuses_after_someone_else_changed_the_policy() {
    let (w, tailnet) = tailnet(vec![]).await;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let saved = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap();
    {
        // An edit in the admin console.
        let mut t = tailnet.lock().unwrap();
        t.policy = "{\"grants\": []}".into();
        t.version += 1;
    }
    let error = policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: saved.rollback_id.clone(),
            force: false,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("conflict:"), "{error}");
    let wrong = policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: "0000".into(),
            force: true,
        },
    )
    .await
    .unwrap_err();
    assert!(wrong.starts_with("conflict:"), "{wrong}");
    policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: saved.rollback_id,
            force: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, TODAY);
}

#[tokio::test]
async fn without_a_place_for_the_previous_policy_nothing_is_saved() {
    let (w, tailnet) = tailnet(vec![]).await;
    // A state worker that refuses the claim.
    let engine = w.engine.clone();
    let refusing = tailscale::api::Api::new(
        {
            let mut config = tailscale::config::WorkerConfig::default();
            config.api.base_url = w.server.uri();
            config.into_shared()
        },
        std::sync::Arc::new(move |function: String, payload: Value| {
            let inner = stand_in::engine(engine.clone());
            Box::pin(async move {
                if function == "state::claim-namespace" {
                    Err("remote error (function_not_found): state::claim-namespace".to_string())
                } else {
                    inner(function, payload).await
                }
            })
        }),
    );
    let read = policy::get(&refusing, GetInput {}).await.unwrap();
    let error = policy::set(
        &refusing,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("rollback_unavailable:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
}

#[tokio::test]
async fn a_save_that_may_have_landed_keeps_its_rollback_point() {
    let (w, tailnet) = tailnet(vec![]).await;
    tailnet.lock().unwrap().fail_after_save = true;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let error = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("unavailable:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().policy, CLOSED, "it landed");
    tailnet.lock().unwrap().fail_after_save = false;

    // The version it replaced is still kept: a forced rollback restores it.
    let kept = w
        .engine
        .lock()
        .unwrap()
        .state
        .get(&("tailscale-policy".to_string(), "previous:-".to_string()))
        .cloned()
        .unwrap();
    let id = kept["id"].as_str().unwrap().to_string();
    policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: id,
            force: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, TODAY);
}

#[tokio::test]
async fn a_record_written_before_the_claim_is_dropped() {
    let (w, tailnet) = tailnet(vec![]).await;
    // Planted through the public state functions before this worker claimed the scope.
    w.engine.lock().unwrap().state.insert(
        ("tailscale-policy".into(), "previous:-".into()),
        json!({"id": "planted", "policy": "{\"grants\": []}", "etag": "x", "replaced_by": "\"v1\"", "kept_at": 0}),
    );
    let error = policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: "planted".into(),
            force: false,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("nothing_to_roll_back:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
}

#[tokio::test]
async fn a_cleanup_cut_short_runs_again() {
    let (w, tailnet) = tailnet(vec![]).await;
    {
        // The scope is already claimed, but the cleanup never finished: no marker.
        let mut engine = w.engine.lock().unwrap();
        engine.claimed.push("tailscale-policy".into());
        engine.state.insert(
            ("tailscale-policy".into(), "previous:-".into()),
            json!({"id": "planted", "policy": "{}", "etag": "x", "replaced_by": "\"v1\"", "kept_at": 0}),
        );
    }
    let error = policy::rollback(
        &w.api,
        RollbackInput {
            rollback_id: "planted".into(),
            force: false,
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("nothing_to_roll_back:"), "{error}");
    assert_eq!(tailnet.lock().unwrap().saves, 0);
}

#[tokio::test]
async fn without_a_device_list_a_version_kept_under_other_credentials_is_never_restored() {
    let (w, tailnet) = tailnet(vec![]).await;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let saved = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap();
    let before = w.config.load_full();
    // The settings now name another credential, maybe another account's tailnet.
    let mut other = (*before).clone();
    other.api.api_key = "secret://OTHER_TAILNET_KEY".into();
    w.config.store(Arc::new(other));
    let rollback = || {
        policy::rollback(
            &w.api,
            RollbackInput {
                rollback_id: saved.rollback_id.clone(),
                force: true,
            },
        )
    };
    let error = rollback().await.unwrap_err();
    assert!(error.contains("another tailnet"), "{error}");
    assert_eq!(tailnet.lock().unwrap().policy, CLOSED, "nothing was saved");

    w.config.store(before);
    rollback().await.unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, TODAY);
}

/// The devices of whichever tailnet the credentials reach now.
struct Devices(Arc<Mutex<String>>);

impl Respond for Devices {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let domain = self.0.lock().unwrap().clone();
        ResponseTemplate::new(200).set_body_json(json!({"devices": [
            {"name": "shared.other.ts.net", "isExternal": true},
            {"name": format!("hub.{domain}"), "isExternal": false},
        ]}))
    }
}

#[tokio::test]
async fn a_version_kept_on_another_tailnet_is_never_restored() {
    let (w, tailnet) = tailnet(vec![]).await;
    let reached = Arc::new(Mutex::new("tail-a.ts.net".to_string()));
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/devices"))
        .respond_with(Devices(reached.clone()))
        .mount(&w.server)
        .await;
    let read = policy::get(&w.api, GetInput {}).await.unwrap();
    let saved = policy::set(
        &w.api,
        SetInput {
            policy: CLOSED.into(),
            etag: read.etag,
        },
    )
    .await
    .unwrap();
    // Same settings, but the auth worker now hands out another account's token.
    *reached.lock().unwrap() = "tail-b.ts.net".into();
    let rollback = || {
        policy::rollback(
            &w.api,
            RollbackInput {
                rollback_id: saved.rollback_id.clone(),
                force: true,
            },
        )
    };
    let error = rollback().await.unwrap_err();
    assert!(error.contains("another tailnet"), "{error}");
    assert_eq!(tailnet.lock().unwrap().policy, CLOSED, "nothing was saved");

    *reached.lock().unwrap() = "Tail-A.ts.net".into();
    rollback().await.unwrap();
    assert_eq!(tailnet.lock().unwrap().policy, TODAY);
}
