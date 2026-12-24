//! A route makes its node's key itself once Tailscale is connected, and says in words what a
//! person has to do when it cannot. Run against the egress rig (`tests/egress_rig`): the daemon
//! and CLI stand-ins, the engine's secrets in memory, and the admin API on loopback.
//!
//! The admin API's answers are shaped from Tailscale's API reference (`api.md` in
//! github.com/tailscale/tailscale, "Create auth key", "Get device", "Authorize device"; errors
//! are a status with `{"message": …}`), and the refusals from the messages Tailscale gives for
//! them: 403 "calling actor does not have enough permissions to perform this function" for a
//! missing scope, 400 "requested tags [tag:…] are invalid or not permitted" for a tag the
//! credential may not give. The daemon's `status --json` follows ipnstate.Status: `Self.ID` is
//! the StableID, `Self.PublicKey` the node key, `Self.Tags` only when tagged.

mod egress_rig;
mod stand_in;

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egress_rig::*;
use serde_json::{Value, json};
use tailscale::egress::config::{OnDown, RouteConfig};
use tailscale::egress::{Phase, ReasonCode, mint};
use wiremock::matchers::{body_json, body_partial_json, header, method, path};
use wiremock::{Mock, ResponseTemplate};

const SECRET: &str = "TAILSCALE_EGRESS_HOME_AUTH_KEY";
const MINTED: &str = "tskey-auth-kMint1CNTRL-MINTEDVALUE1";
const MINTED_AGAIN: &str = "tskey-auth-kMint2CNTRL-MINTEDVALUE2";

/// A route with no key of its own, on a tailnet whose account is connected.
async fn connected(configure: impl FnOnce(&mut RouteConfig)) -> Rig {
    let rig = rig_with(OnDown::FailClosed, &["home"], |r| {
        r.auth_key = String::new();
        configure(r);
    })
    .await;
    let mut engine = rig.engine.lock().unwrap();
    engine.secrets.clear();
    engine.token_hook = stand_in::hook_token();
    drop(engine);
    rig
}

/// "Create auth key"'s answer for a key with the route's tag.
fn created(id: &str, value: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "id": id,
        "key": value,
        "created": "2026-12-20T10:00:00Z",
        "expires": "2026-12-20T11:00:00Z",
        "revoked": "0001-01-01T00:00:00Z",
        "capabilities": {"devices": {"create": {
            "reusable": false, "ephemeral": false, "preauthorized": true, "tags": ["tag:egress"],
        }}},
        "description": "iii egress route home",
    }))
}

/// What the worker must ask for, and nothing wider.
fn the_routes_key() -> wiremock::MockBuilder {
    Mock::given(method("POST"))
        .and(path("/api/v2/tailnet/-/keys"))
        .and(header("authorization", "Bearer hook-token"))
        .and(body_partial_json(json!({
            "keyType": "auth",
            "expirySeconds": 3600,
            "capabilities": {"devices": {"create": {
                "reusable": false, "ephemeral": false, "preauthorized": true, "tags": ["tag:egress"],
            }}},
        })))
}

fn refusal(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": message }))
}

async fn key_requests(rig: &Rig) -> usize {
    rig.admin
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() == "POST" && r.url.path() == "/api/v2/tailnet/-/keys")
        .count()
}

/// The route's node signed in, reporting itself as `status --json` does.
fn running_as(rig: &Rig, tags: &[&str], exit_in_use: bool) {
    write_state(
        &rig.dir,
        json!({
            "BackendState": "Running",
            "Self": {"ID": "nStable1CNTRL", "PublicKey": "nodekey:route1", "HostName": "iii-egress-home",
                     "Tags": tags},
            "Peer": {"nodekey:0": {"HostName": "home", "DNSName": "home.example.ts.net.",
                "TailscaleIPs": ["100.64.0.1"], "Online": true, "ExitNodeOption": true,
                "ExitNode": exit_in_use}},
        }),
    );
}

/// Log lines the worker writes on this test's thread.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every log line the worker writes in this test binary: one subscriber for the whole process,
/// since tracing caches which call sites have a subscriber across threads.
fn capture_logs() -> Captured {
    static LOGS: std::sync::OnceLock<Captured> = std::sync::OnceLock::new();
    LOGS.get_or_init(|| {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("the only subscriber");
        captured
    })
    .clone()
}

#[tokio::test]
async fn a_connected_route_makes_its_key_once_and_its_value_goes_only_into_secrets() {
    let logs = capture_logs();
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;

    start(&rig).await;
    // The node signed in with the key the worker made, handed over in a file.
    let used = read_when_written(rig.dir.join("up.key")).await;
    assert_eq!(used, MINTED);
    {
        let engine = rig.engine.lock().unwrap();
        let (value, consumers) = &engine.secrets[SECRET];
        assert_eq!(value, MINTED);
        assert_eq!(consumers, &vec!["tailscale".to_string()]);
    }
    running_as(&rig, &["tag:egress"], true);
    for _ in 0..5 {
        rig.egress.tick().await;
    }
    let state = tick_until(&rig, 100, |s| s.up).await;
    assert_eq!(state.state, Phase::Up);
    assert_eq!(key_requests(&rig).await, 1, "made once");

    // The value is in no answer, event, call but the one that stores it, nor in the logs.
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"keys": [{
            "id": "kMint1CNTRL", "key": MINTED, "description": "iii egress route home",
            "capabilities": {"devices": {"create": {"reusable": false, "ephemeral": false,
                "preauthorized": true, "tags": ["tag:egress"]}}},
        }]})))
        .mount(&rig.admin)
        .await;
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    assert_eq!(listed.keys.len(), 1, "{:?}", listed.keys);
    assert!(listed.keys[0].only_route_tag && listed.keys[0].in_tailnet);
    assert!(
        listed.keys[0].joined_at.is_some(),
        "spent once the node joined"
    );
    let mut answers = serde_json::to_string(&listed).unwrap();
    answers += &serde_json::to_string(&status(&rig)).unwrap();
    answers += &serde_json::to_string(&*rig.events.lock().unwrap()).unwrap();
    answers += &std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap();
    assert!(!answers.contains("MINTEDVALUE"), "{answers}");
    let calls = rig.engine.lock().unwrap().calls.clone();
    for (function, payload) in &calls {
        if function != "secrets::compare-and-set" {
            assert!(!payload.to_string().contains("MINTEDVALUE"), "{function}");
        }
    }
    let written = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(written.contains("made the route's auth key"), "{written}");
    assert!(!written.contains("MINTEDVALUE"), "{written}");
}

#[tokio::test]
async fn nothing_is_made_while_the_routes_key_resolves() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    rig.engine.lock().unwrap().token_hook = stand_in::hook_token();
    start(&rig).await;
    assert_eq!(
        read_when_written(rig.dir.join("up.key")).await,
        "tskey-auth-home-SECRET"
    );
    assert_eq!(key_requests(&rig).await, 0);
}

#[tokio::test]
async fn without_a_credential_nothing_is_made_and_the_route_needs_the_account() {
    let rig = connected(|_| {}).await;
    rig.engine.lock().unwrap().token_hook = None;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NeedsAccount, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::NoAccount));
    assert_eq!(
        state.reason.as_deref(),
        Some(ReasonCode::NoAccount.sentence("tag:egress").as_str())
    );
    assert!(!state.daemon);
    assert!(rig.admin.received_requests().await.unwrap().is_empty());

    // Connected meanwhile: the next look makes the key, without waiting out a mint interval.
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.engine.lock().unwrap().token_hook = stand_in::hook_token();
    rig.egress.backdate_mint_attempts(Duration::from_secs(61));
    start(&rig).await;
    assert_eq!(read_when_written(rig.dir.join("up.key")).await, MINTED);
}

/// The state a refused key request leaves the route in.
async fn refused_with(answer: ResponseTemplate, policy: Option<ResponseTemplate>) -> Rig {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(answer)
        .expect(1)
        .mount(&rig.admin)
        .await;
    if let Some(policy) = policy {
        Mock::given(method("GET"))
            .and(path("/api/v2/tailnet/-/acl"))
            .respond_with(policy)
            .mount(&rig.admin)
            .await;
    }
    rig.egress.tick().await;
    rig
}

fn policy(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "application/hujson")
        .insert_header("etag", "\"e1\"")
        .set_body_string(text)
}

fn assert_coded(rig: &Rig, code: ReasonCode) {
    let state = status(rig);
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(code), "{state:?}");
    let reason = state.reason.unwrap();
    assert_eq!(reason, code.sentence("tag:egress"));
    for bare in ["400", "403", "admin API answered"] {
        assert!(!reason.contains(bare), "{reason}");
    }
    assert!(!state.daemon, "nothing starts without a key");
}

#[tokio::test]
async fn a_credential_without_the_auth_keys_scope_says_so() {
    let rig = refused_with(
        refusal(
            403,
            "calling actor does not have enough permissions to perform this function",
        ),
        None,
    )
    .await;
    assert_coded(&rig, ReasonCode::MissingScopeAuthKeys);
    assert!(status(&rig).reason.unwrap().contains("the scope All"));
}

#[tokio::test]
async fn a_tag_the_policy_does_not_have_says_so() {
    let rig = refused_with(
        refusal(
            400,
            "requested tags [tag:egress] are invalid or not permitted",
        ),
        Some(policy(
            "// the tailnet's policy\n{\"tagOwners\": {\"tag:server\": [\"autogroup:admin\"],},}",
        )),
    )
    .await;
    assert_coded(&rig, ReasonCode::TagNotInPolicy);
}

#[tokio::test]
async fn a_tag_the_credential_does_not_own_says_so() {
    let rig = refused_with(
        refusal(
            400,
            "requested tags [tag:egress] are invalid or not permitted",
        ),
        Some(policy(
            "{\"tagOwners\": {\"tag:egress\": [\"autogroup:admin\"]}}",
        )),
    )
    .await;
    assert_coded(&rig, ReasonCode::TagNotOwned);
    // Without policy_file:read the two cannot be told apart, and the sentence covers both.
    let rig = refused_with(
        refusal(
            400,
            "requested tags [tag:egress] are invalid or not permitted",
        ),
        Some(refusal(
            403,
            "calling actor does not have enough permissions to perform this function",
        )),
    )
    .await;
    assert_coded(&rig, ReasonCode::TagNotOwned);
}

#[tokio::test]
async fn attempts_are_rate_limited_and_a_reset_node_gets_a_new_key() {
    a_reset_node_gets_a_new_key(connected(|_| {}).await).await;
}

/// The same with a secrets worker that takes a manager token: the first key is stored for the
/// person, not recorded as this worker's own, and the next replaces it.
#[tokio::test]
async fn a_reset_node_gets_a_new_key_from_a_secrets_worker_with_a_manager_token() {
    let rig = connected(|_| {}).await;
    let dir = std::env::temp_dir().join(format!("tailscale-mint-{}", std::process::id()));
    stand_in::with_manager_token(&rig.engine, &dir);
    let engine = rig.engine.clone();
    a_reset_node_gets_a_new_key(rig).await;
    assert!(engine.lock().unwrap().worker_created.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A route still makes its own key when the token cannot be asked for.
#[tokio::test]
async fn a_route_makes_its_key_while_secrets_status_does_not_answer() {
    let rig = connected(|_| {}).await;
    rig.engine.lock().unwrap().fail_status = true;
    a_reset_node_gets_a_new_key(rig).await;
}

async fn a_reset_node_gets_a_new_key(rig: Rig) {
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .up_to_n_times(1)
        .mount(&rig.admin)
        .await;
    the_routes_key()
        .respond_with(created("kMint2CNTRL", MINTED_AGAIN))
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    running_as(&rig, &["tag:egress"], true);
    tick_until(&rig, 100, |s| s.up).await;
    assert_eq!(key_requests(&rig).await, 1);

    // The route's state folder is gone: its node has to join again, and its key is spent.
    let mut changed = (**rig.config.load()).clone();
    changed.egress.routes.get_mut("home").unwrap().hostname = "egress-home".into();
    rig.config.store(Arc::new(changed));
    std::fs::remove_dir_all(&rig.dir).unwrap();
    for _ in 0..3 {
        rig.egress.tick().await;
    }
    let state = status(&rig);
    assert!(!state.up);
    assert!(
        state
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("makes the next"),
        "{state:?}"
    );
    assert_eq!(key_requests(&rig).await, 1, "not within mint_every_minutes");

    rig.egress
        .backdate_mint_attempts(Duration::from_secs(10 * 60 + 1));
    start(&rig).await;
    assert_eq!(
        read_when_written(rig.dir.join("up.key")).await,
        MINTED_AGAIN
    );
    assert_eq!(key_requests(&rig).await, 2, "made again after the reset");
    let engine = rig.engine.lock().unwrap();
    assert_eq!(engine.secrets[SECRET].0, MINTED_AGAIN);
    // Swapped against the spent key it read, never deleted by name.
    assert!(
        engine
            .calls
            .iter()
            .any(|(f, p)| f == "secrets::compare-and-set"
                && p["name"] == SECRET
                && p["expected"] == MINTED),
        "replaced by compare-and-set"
    );
    assert!(!engine.calls.iter().any(|(f, _)| f == "secrets::delete"));
}

#[tokio::test]
async fn a_node_that_joined_without_exactly_the_routes_tag_stays_off() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    running_as(&rig, &["tag:egress", "tag:server"], true);
    rig.egress.tick().await;
    let state = status(&rig);
    assert!(!state.up);
    assert_eq!(state.state, Phase::NotSetUp);
    assert_eq!(state.reason_code, Some(ReasonCode::TagMissing));
    assert!(!gate_forwards(rig.port).await);
    // Losing the file cannot change a known tag decision.
    corrupt_the_list(&rig);
    rig.egress.tick().await;
    assert_eq!(status(&rig).reason_code, Some(ReasonCode::TagMissing));
    assert!(!gate_forwards(rig.port).await);
}

/// A route whose node waits for approval, reporting itself as `status --json` does then.
async fn waiting_for_approval(device: Value) -> Rig {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    rig.engine.lock().unwrap().token_hook = stand_in::hook_token();
    Mock::given(method("GET"))
        .and(path("/api/v2/device/nStable1CNTRL"))
        .respond_with(ResponseTemplate::new(200).set_body_json(device))
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    write_state(
        &rig.dir,
        json!({
            "BackendState": "NeedsMachineAuth",
            "Self": {"ID": "nStable1CNTRL", "PublicKey": "nodekey:route1", "Tags": ["tag:egress"]},
        }),
    );
    rig
}

/// "Get device" for the route's node.
fn device(node_key: &str, tags: &[&str]) -> Value {
    json!({
        "id": "393735751060", "nodeId": "nStable1CNTRL", "nodeKey": node_key,
        "hostname": "iii-egress-home", "name": "iii-egress-home.example.ts.net",
        "authorized": false, "tags": tags,
    })
}

#[tokio::test]
async fn the_routes_own_device_is_approved_by_its_node_key() {
    let rig = waiting_for_approval(device("nodekey:route1", &["tag:egress"])).await;
    Mock::given(method("POST"))
        .and(path("/api/v2/device/nStable1CNTRL/authorized"))
        .and(body_json(json!({"authorized": true})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::Starting, "{state:?}");
    assert_eq!(state.reason_code, None);
}

#[tokio::test]
async fn approval_without_devices_core_says_so() {
    let rig = waiting_for_approval(device("nodekey:route1", &["tag:egress"])).await;
    Mock::given(method("POST"))
        .and(path("/api/v2/device/nStable1CNTRL/authorized"))
        .respond_with(refusal(
            403,
            "calling actor does not have enough permissions to perform this function",
        ))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NotSetUp);
    assert_eq!(state.reason_code, Some(ReasonCode::MissingScopeDevicesCore));
}

#[tokio::test]
async fn a_device_that_is_not_the_routes_own_is_never_approved() {
    for other in [
        device("nodekey:someone-else", &["tag:egress"]),
        device("nodekey:route1", &["tag:egress", "tag:server"]),
    ] {
        let rig = waiting_for_approval(other).await;
        Mock::given(method("POST"))
            .and(path("/api/v2/device/nStable1CNTRL/authorized"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&rig.admin)
            .await;
        rig.egress.tick().await;
        let state = status(&rig);
        assert_eq!(state.state, Phase::NotSetUp);
        assert_eq!(state.reason_code, Some(ReasonCode::ApprovalNeeded));
    }
}

#[tokio::test]
async fn each_state_the_route_passes_through_is_reported() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    start(&rig).await;
    // Signing in.
    assert_eq!(status(&rig).state, Phase::Starting);
    write_status(&rig.dir, &[("home", false, false)]).await;
    rig.egress.tick().await;
    assert_eq!(status(&rig).state, Phase::ExitOffline);
    write_status(&rig.dir, &[("home", true, true)]).await;
    let state = tick_until(&rig, 100, |s| s.up).await;
    assert_eq!(state.state, Phase::Up);
    assert_eq!(state.reason, None);
    assert_eq!(state.reason_code, None);
}

#[tokio::test]
async fn a_refused_registration_leaves_the_routes_running_and_saying_why() {
    let rig = connected(|_| {}).await;
    rig.engine.lock().unwrap().token_hook = None;
    rig.egress.set_connect_row(tailscale::connect::Row::Refused);
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NeedsAccount);
    assert_eq!(state.reason_code, Some(ReasonCode::ConnectRefused));
    assert!(state.reason.unwrap().contains("api.oauth_client_id"));

    // The settings' OAuth client still works: the worker exchanges it, and the route makes its key.
    let mut next = (**rig.config.load()).clone();
    next.api.oauth_client_id = "kClient1CNTRL".into();
    next.api.oauth_client_secret = "secret://TS_OAUTH_CLIENT_SECRET".into();
    rig.config.store(Arc::new(next));
    rig.engine.lock().unwrap().secrets.insert(
        "TS_OAUTH_CLIENT_SECRET".into(),
        (
            "tskey-client-kClient1CNTRL-SECRET".into(),
            vec!["tailscale".into()],
        ),
    );
    // The token endpoint's answer (kb/1215): an access token and its lifetime.
    Mock::given(method("POST"))
        .and(path("/api/v2/oauth/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "hook-token", "token_type": "Bearer", "expires_in": 3600,
            "scope": "auth_keys devices:core policy_file:read",
        })))
        .mount(&rig.admin)
        .await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.egress.backdate_mint_attempts(Duration::from_secs(61));
    start(&rig).await;
    assert_eq!(read_when_written(rig.dir.join("up.key")).await, MINTED);
}

/// What `auth::get_token` answers for one account, as connect's owner read would.
fn account_token(token: &str) -> Value {
    json!({ "type": "oauth", "access_token": token, "expires_at": 4_102_444_800u64 })
}

fn providers_asked(rig: &Rig) -> Vec<String> {
    rig.engine
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(f, _)| f == "auth::get_token")
        .map(|(_, p)| p["provider"].as_str().unwrap_or("").to_string())
        .collect()
}

#[tokio::test]
async fn two_routes_on_two_accounts_mint_each_with_its_own_account() {
    let rig = connected(|r| r.account = "personal".into()).await;
    {
        let mut engine = rig.engine.lock().unwrap();
        engine.token_hook = None;
        engine.token_hooks.insert(
            "tailscale::personal".into(),
            account_token("personal-token"),
        );
        engine
            .token_hooks
            .insert("tailscale::work".into(), account_token("work-token"));
    }
    // A second route on another account; and the worker's own OAuth client, which neither may use.
    let mut next = (**rig.config.load()).clone();
    // The worker's own tailnet, which a named account never uses: its keys go to `-`.
    next.api.tailnet = "example.com".into();
    next.api.oauth_client_id = "kOwnClientCNTRL".into();
    next.api.oauth_client_secret = "secret://TS_OWN_CLIENT".into();
    next.egress.routes.insert(
        "office".into(),
        RouteConfig {
            exit_nodes: vec!["office".into()],
            socks5_port: route_port(),
            account: "work".into(),
            ..RouteConfig::default()
        },
    );
    rig.config.store(Arc::new(next));
    for (bearer, id, value) in [
        (
            "Bearer personal-token",
            "kHome1CNTRL",
            "tskey-auth-kHome1CNTRL-PERSONALVALUE",
        ),
        (
            "Bearer work-token",
            "kWork1CNTRL",
            "tskey-auth-kWork1CNTRL-WORKVALUE",
        ),
    ] {
        Mock::given(method("POST"))
            .and(path("/api/v2/tailnet/-/keys"))
            .and(header("authorization", bearer))
            .respond_with(created(id, value))
            .expect(1)
            .mount(&rig.admin)
            .await;
    }
    rig.egress.tick().await;
    {
        let engine = rig.engine.lock().unwrap();
        assert_eq!(
            engine.secrets[SECRET].0,
            "tskey-auth-kHome1CNTRL-PERSONALVALUE"
        );
        assert_eq!(
            engine.secrets["TAILSCALE_EGRESS_OFFICE_AUTH_KEY"].0,
            "tskey-auth-kWork1CNTRL-WORKVALUE"
        );
    }
    let asked = providers_asked(&rig);
    assert!(
        asked.iter().any(|p| p == "tailscale::personal"),
        "{asked:?}"
    );
    assert!(asked.iter().any(|p| p == "tailscale::work"), "{asked:?}");
    assert!(
        asked.iter().all(|p| p != "tailscale"),
        "never the worker's own provider: {asked:?}"
    );
    assert!(
        rig.admin
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() != "/api/v2/oauth/token"),
        "never the settings' OAuth client"
    );

    // Status names the account; the event never does.
    let home = status(&rig);
    assert_eq!(home.account.as_deref(), Some("personal"));
    let office = tailscale::egress::functions::status(
        &rig.egress,
        tailscale::egress::functions::RouteInput {
            route: "office".into(),
        },
    )
    .unwrap();
    assert_eq!(office.account.as_deref(), Some("work"));
    let events = rig.events.lock().unwrap();
    assert!(!events.is_empty());
    assert!(events.iter().all(|e| e.account.is_none()));
    let text = serde_json::to_string(&*events).unwrap();
    assert!(
        !text.contains("personal") && !text.contains("\"work\""),
        "{text}"
    );
}

#[tokio::test]
async fn a_route_whose_account_name_is_bad_does_not_start() {
    let rig = connected(|r| r.account = "Work::other".into()).await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::BadAccount));
    assert!(!state.daemon);
    assert_eq!(state.account, None, "a bad name is not repeated back");
    assert!(providers_asked(&rig).is_empty(), "no token asked for");
    assert!(rig.admin.received_requests().await.unwrap().is_empty());
}

/// Waits until the state folder's lock is free again once released. A child another test
/// spawns at that moment holds a copy of the lock's file until it starts its program, so the
/// lock can outlive its release by a moment in a test process.
async fn settle_lock(rig: &Rig) {
    for _ in 0..100 {
        let lock = std::fs::OpenOptions::new()
            .write(true)
            .open(rig.root.join(".egress.lock"))
            .unwrap();
        if lock.try_lock().is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the state folder's lock was never free");
}

/// The route made its key, joined with it, and its state folder is then gone: it has to join
/// again with a spent key under its name.
async fn joined_then_reset(rig: &Rig) {
    start(rig).await;
    running_as(rig, &["tag:egress"], true);
    tick_until(rig, 100, |s| s.up).await;
    let mut changed = (**rig.config.load()).clone();
    changed.egress.routes.get_mut("home").unwrap().hostname = "egress-home".into();
    rig.config.store(Arc::new(changed));
    std::fs::remove_dir_all(&rig.dir).unwrap();
    rig.egress
        .backdate_mint_attempts(Duration::from_secs(10 * 60 + 1));
}

fn deleted_secrets(rig: &Rig) -> usize {
    rig.engine
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(f, _)| f == "secrets::delete")
        .count()
}

#[tokio::test]
async fn a_key_the_person_put_under_the_routes_name_is_never_deleted() {
    for theirs in [
        "tskey-auth-kTheirs1CNTRL-PERSONSKEY",
        "not a key we can read",
    ] {
        let rig = connected(|_| {}).await;
        the_routes_key()
            .respond_with(created("kMint1CNTRL", MINTED))
            .expect(1)
            .mount(&rig.admin)
            .await;
        joined_then_reset(&rig).await;
        // The person stored a key of their own under the route's name meanwhile.
        rig.engine.lock().unwrap().secrets.insert(
            SECRET.into(),
            (theirs.to_string(), vec!["tailscale".into()]),
        );
        start(&rig).await;
        assert_eq!(read_when_written(rig.dir.join("up.key")).await, theirs);
        assert_eq!(deleted_secrets(&rig), 0, "{theirs}");
        assert_eq!(rig.engine.lock().unwrap().secrets[SECRET].0, theirs);
        assert_eq!(key_requests(&rig).await, 1, "nothing new was made");
    }
}

#[tokio::test]
async fn nothing_is_deleted_until_a_credential_is_there() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .mount(&rig.admin)
        .await;
    joined_then_reset(&rig).await;
    // Tailscale is disconnected meanwhile, and the worker restarts: no token is held.
    rig.engine.lock().unwrap().token_hook = None;
    // The old process is gone: its lock on the state folder with it.
    rig.egress.release_state_folder();
    settle_lock(&rig).await;
    let restarted = tailscale::egress::Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    );
    restarted.tick().await;
    let state = restarted.state("home").unwrap();
    assert_eq!(state.state, Phase::NeedsAccount, "{state:?}");
    assert_eq!(deleted_secrets(&rig), 0);
    assert_eq!(rig.engine.lock().unwrap().secrets[SECRET].0, MINTED);
}

#[tokio::test]
async fn a_refused_credential_waits_like_any_attempt() {
    let rig = connected(|_| {}).await;
    // The account's client was revoked: the token it hands out is refused.
    the_routes_key()
        .respond_with(refusal(401, "API token invalid"))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NeedsAccount, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::AccountRefused));
    let asked = key_requests(&rig).await;
    assert!(asked > 0);
    for _ in 0..3 {
        rig.egress.forget_key_waits();
        rig.egress.tick().await;
    }
    assert_eq!(key_requests(&rig).await, asked, "not every pass");
}

#[tokio::test]
async fn a_key_that_could_not_be_stored_is_deleted_in_tailscale() {
    let rig = connected(|_| {}).await;
    rig.engine.lock().unwrap().fail_store = true;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kMint1CNTRL"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(
        state.reason_code,
        Some(ReasonCode::SecretsUnavailable),
        "{state:?}"
    );
    assert!(!rig.engine.lock().unwrap().secrets.contains_key(SECRET));
    let records = std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap();
    let records: Value = serde_json::from_str(&records).unwrap();
    assert_eq!(records[0]["key_id"], "kMint1CNTRL");
    assert_eq!(records[0]["rejected"], true, "never used");
    assert_eq!(records[0]["deleted"], true);
}

#[tokio::test]
async fn the_last_attempt_holds_across_a_restart() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(refusal(
            403,
            "calling actor does not have enough permissions to perform this function",
        ))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    let asked = key_requests(&rig).await;
    assert_eq!(asked, 1);
    // The worker restarts: a new Egress on the same state folder.
    // The old process is gone: its lock on the state folder with it.
    rig.egress.release_state_folder();
    settle_lock(&rig).await;
    let restarted = tailscale::egress::Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    );
    restarted.tick().await;
    assert_eq!(
        key_requests(&rig).await,
        asked,
        "no new key after a restart"
    );
    // It says what the last attempt came to, not that it is starting.
    let state = restarted.state("home").unwrap();
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::MissingScopeAuthKeys));
}

#[tokio::test]
async fn a_key_with_other_tags_is_never_stored_and_stays_listed_until_deleted() {
    for (delete_status, deleted) in [(200, true), (500, false)] {
        let rig = connected(|_| {}).await;
        the_routes_key()
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "kWide1CNTRL", "key": "tskey-auth-kWide1CNTRL-WIDEVALUE",
                "description": "iii egress route home",
                "capabilities": {"devices": {"create": {"reusable": false, "ephemeral": false,
                    "preauthorized": true, "tags": ["tag:egress", "tag:server"]}}},
            })))
            .mount(&rig.admin)
            .await;
        Mock::given(method("DELETE"))
            .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
            .respond_with(refusal(delete_status, "internal error"))
            .expect(1)
            .mount(&rig.admin)
            .await;
        rig.egress.tick().await;
        let state = status(&rig);
        assert_eq!(state.reason_code, Some(ReasonCode::MintFailed));
        assert!(!state.daemon, "nothing signs in with it");
        assert!(
            !rig.engine.lock().unwrap().secrets.contains_key(SECRET),
            "never stored"
        );
        let records = std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap();
        let records: Value = serde_json::from_str(&records).unwrap();
        assert_eq!(records[0]["key_id"], "kWide1CNTRL");
        assert_eq!(records[0]["rejected"], true);
        assert_eq!(records[0]["deleted"], deleted);
        assert_eq!(records[0]["asked_tag"], "tag:egress");
        assert!(!records.to_string().contains("WIDEVALUE"));
        // The list judges it by the tags it came back with against the tag it was asked for.
        let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
        let row = listed
            .keys
            .iter()
            .find(|k| k.key_id == "kWide1CNTRL")
            .unwrap();
        assert_eq!(row.route_tag.as_deref(), Some("tag:egress"));
        assert_eq!(row.tags, vec!["tag:egress", "tag:server"]);
        assert!(!row.only_route_tag && row.rejected && !row.refused);
        assert_eq!(row.deleted, deleted);
    }
}

#[tokio::test]
async fn a_failed_deletion_is_asked_again_a_few_times() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "kWide1CNTRL", "key": "tskey-auth-kWide1CNTRL-WIDEVALUE",
            "capabilities": {"devices": {"create": {"reusable": true, "ephemeral": false,
                "preauthorized": true, "tags": ["tag:egress"]}}},
        })))
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(refusal(500, "internal error"))
        .expect(u64::from(mint::DELETE_TRIES))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    for _ in 0..(mint::DELETE_TRIES + 3) {
        rig.egress.retry_deletes_now().await;
    }
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    let row = listed
        .keys
        .iter()
        .find(|k| k.key_id == "kWide1CNTRL")
        .unwrap();
    assert!(row.rejected && !row.deleted, "still listed as not deleted");
}

#[tokio::test]
async fn a_failed_deletion_that_works_later_is_marked() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "kWide1CNTRL", "key": "tskey-auth-kWide1CNTRL-WIDEVALUE",
            "capabilities": {"devices": {"create": {"reusable": false, "ephemeral": true,
                "preauthorized": true, "tags": ["tag:egress"]}}},
        })))
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(refusal(500, "internal error"))
        .up_to_n_times(1)
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    rig.egress.retry_deletes_now().await;
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    let row = listed
        .keys
        .iter()
        .find(|k| k.key_id == "kWide1CNTRL")
        .unwrap();
    assert!(row.rejected && row.deleted);
}

#[tokio::test]
async fn a_routes_exit_nodes_come_from_its_own_node() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    let before = tailscale::egress::functions::exit_nodes(
        &rig.egress,
        tailscale::egress::functions::RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap();
    assert!(before.exit_nodes.is_empty());
    assert!(before.reason.is_some());
    bring_up(&rig, &[("home", true, true), ("hub", false, false)]).await;
    let listed = tailscale::egress::functions::exit_nodes(
        &rig.egress,
        tailscale::egress::functions::RouteInput {
            route: "home".into(),
        },
    )
    .await
    .unwrap();
    let names: Vec<(&str, bool, bool)> = listed
        .exit_nodes
        .iter()
        .map(|n| (n.name.as_str(), n.online, n.in_use))
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&("home", true, true)));
    assert!(names.contains(&("hub", false, false)));
    assert!(!listed.exit_nodes[0].dns_name.ends_with('.'));
}

#[tokio::test]
async fn a_missing_tailscaled_is_not_set_up() {
    let rig = rig_with(OnDown::FailClosed, &["home"], |_| {}).await;
    let mut next = (**rig.config.load()).clone();
    next.egress.tailscaled_binary = rig.root.join("no-such-tailscaled").display().to_string();
    rig.config.store(Arc::new(next));
    // Across its backoff, waiting and trying again alike: never anything but unavailable.
    for _ in 0..12 {
        rig.egress.tick().await;
        let state = status(&rig);
        assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
        assert_eq!(
            state.reason_code,
            Some(ReasonCode::DaemonUnavailable),
            "{state:?}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[tokio::test]
async fn a_tailscaled_that_keeps_stopping_is_not_set_up() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    let mut next = (**rig.config.load()).clone();
    next.egress.tailscaled_binary = "/usr/bin/false".into();
    rig.config.store(Arc::new(next));
    let state = tick_until(&rig, 250, |s| {
        s.reason_code == Some(ReasonCode::DaemonCrashing)
    })
    .await;
    assert_eq!(state.state, Phase::NotSetUp);
}

#[tokio::test]
async fn a_key_tailscale_refuses_is_not_set_up_and_a_worker_key_is_made_again() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .up_to_n_times(1)
        .mount(&rig.admin)
        .await;
    the_routes_key()
        .respond_with(created("kMint2CNTRL", MINTED_AGAIN))
        .mount(&rig.admin)
        .await;
    std::fs::create_dir_all(&rig.dir).unwrap();
    std::fs::write(rig.dir.join("up.refuse"), "").unwrap();
    start(&rig).await;
    let state = tick_until(&rig, 100, |s| s.reason_code == Some(ReasonCode::KeyRefused)).await;
    assert_eq!(state.state, Phase::NotSetUp);
    // The refused key was the worker's: the next attempt makes another and signs in with it.
    std::fs::remove_file(rig.dir.join("up.refuse")).unwrap();
    rig.egress
        .backdate_mint_attempts(Duration::from_secs(10 * 60 + 1));
    let mut next = (**rig.config.load()).clone();
    next.egress.routes.get_mut("home").unwrap().hostname = "egress-home".into();
    rig.config.store(Arc::new(next));
    // The refused key never joined, so it is deleted in Tailscale once replaced.
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kMint1CNTRL"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    assert_eq!(
        read_when_written(rig.dir.join("up.key")).await,
        MINTED_AGAIN
    );
    // The list says it was replaced before it joined, and is gone.
    Mock::given(method("GET"))
        .and(path("/api/v2/tailnet/-/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"keys": []})))
        .mount(&rig.admin)
        .await;
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    let old = listed
        .keys
        .iter()
        .find(|k| k.key_id == "kMint1CNTRL")
        .unwrap();
    assert!(
        old.retired && old.deleted && old.refused && !old.rejected,
        "{old:?}"
    );
    let new = listed
        .keys
        .iter()
        .find(|k| k.key_id == "kMint2CNTRL")
        .unwrap();
    assert!(!new.retired && !new.rejected, "{new:?}");
}

#[tokio::test]
async fn a_key_a_person_stores_while_the_route_replaces_its_own_is_kept() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .up_to_n_times(1)
        .mount(&rig.admin)
        .await;
    the_routes_key()
        .respond_with(created("kMint2CNTRL", MINTED_AGAIN))
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kMint2CNTRL"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&rig.admin)
        .await;
    joined_then_reset(&rig).await;
    // The person stores their own key just as the worker swaps its spent one out.
    rig.engine.lock().unwrap().written_before_store = Some((
        SECRET.to_string(),
        "tskey-auth-kTheirs1CNTRL-PERSONSKEY".to_string(),
    ));
    start(&rig).await;
    assert_eq!(
        read_when_written(rig.dir.join("up.key")).await,
        "tskey-auth-kTheirs1CNTRL-PERSONSKEY"
    );
    assert_eq!(
        rig.engine.lock().unwrap().secrets[SECRET].0,
        "tskey-auth-kTheirs1CNTRL-PERSONSKEY"
    );
    assert_eq!(deleted_secrets(&rig), 0, "nothing is deleted by name");
}

#[tokio::test]
async fn a_store_that_failed_but_landed_is_the_routes_key() {
    let logs = capture_logs();
    let rig = connected(|_| {}).await;
    rig.engine.lock().unwrap().store_lands_then_fails = true;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kMint1CNTRL"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    assert_eq!(read_when_written(rig.dir.join("up.key")).await, MINTED);
    // Said once, with the error's code and the key's id, never its value.
    let written = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let said: Vec<&str> = written
        .lines()
        .filter(|l| l.contains("but it was kept"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("store_error=secret_unavailable"),
        "{}",
        said[0]
    );
    assert!(said[0].contains("key=kMint1CNTRL"), "{}", said[0]);
    assert!(!written.contains("MINTEDVALUE"));
}

#[tokio::test]
async fn a_sign_in_that_keeps_failing_for_another_reason_is_not_set_up() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    std::fs::create_dir_all(&rig.dir).unwrap();
    std::fs::write(rig.dir.join("up.fail"), "").unwrap();
    start(&rig).await;
    let first = status(&rig);
    assert_eq!(first.state, Phase::Starting, "{first:?}");
    assert_ne!(first.reason_code, Some(ReasonCode::KeyRefused));
    for _ in 0..3 {
        rig.egress.forget_sign_in_waits().await;
        rig.egress.tick().await;
    }
    let state = status(&rig);
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::SignInFailing));
}

#[tokio::test]
async fn an_attempt_from_a_clock_set_back_holds_nothing() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(1)
        .mount(&rig.admin)
        .await;
    std::fs::create_dir_all(&rig.root).unwrap();
    std::fs::write(
        rig.root.join("egress-key-attempts.json"),
        json!({"home": {"at": 4_102_444_800u64, "phase": "not_set_up", "code": "mint_failed"}})
            .to_string(),
    )
    .unwrap();
    start(&rig).await;
    assert_eq!(read_when_written(rig.dir.join("up.key")).await, MINTED);
}

#[tokio::test]
async fn approval_without_any_credential_needs_the_account() {
    // The route's key is stored by hand, and no account is connected.
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    start(&rig).await;
    write_state(
        &rig.dir,
        json!({"BackendState": "NeedsMachineAuth",
               "Self": {"ID": "nStable1CNTRL", "PublicKey": "nodekey:route1", "Tags": ["tag:egress"]}}),
    );
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::NeedsAccount, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::NoAccount));
    assert!(rig.admin.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_approval_just_made_reads_as_starting_and_a_refused_token_as_the_account() {
    let rig = waiting_for_approval(device("nodekey:route1", &["tag:egress"])).await;
    Mock::given(method("POST"))
        .and(path("/api/v2/device/nStable1CNTRL/authorized"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_eq!(state.state, Phase::Starting, "{state:?}");
    assert_eq!(state.reason_code, None);

    let rig = rig_with(OnDown::FailClosed, &["home"], |_| {}).await;
    rig.engine.lock().unwrap().token_hook = stand_in::hook_token();
    Mock::given(method("GET"))
        .and(path("/api/v2/device/nStable1CNTRL"))
        .respond_with(refusal(401, "API token invalid"))
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    write_state(
        &rig.dir,
        json!({"BackendState": "NeedsMachineAuth",
               "Self": {"ID": "nStable1CNTRL", "PublicKey": "nodekey:route1", "Tags": ["tag:egress"]}}),
    );
    rig.egress.tick().await;
    assert_eq!(status(&rig).reason_code, Some(ReasonCode::AccountRefused));
}

#[tokio::test]
async fn a_second_worker_on_the_same_state_folder_starts_nothing() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    rig.egress.tick().await;
    let second = tailscale::egress::Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    );
    second.tick().await;
    let state = second.state("home").unwrap();
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::StateFolderInUse));
    assert!(!state.daemon);
    // The first goes on as before.
    assert_ne!(status(&rig).reason_code, Some(ReasonCode::StateFolderInUse));
    // Once the first is gone, the second takes the folder over.
    rig.egress.release_state_folder();
    settle_lock(&rig).await;
    second.tick().await;
    assert_ne!(
        second.state("home").unwrap().reason_code,
        Some(ReasonCode::StateFolderInUse)
    );
}

#[tokio::test]
async fn an_unreadable_list_of_keys_decides_nothing() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .expect(0)
        .mount(&rig.admin)
        .await;
    // A list cut short (what a write broken off would leave) is not "no keys".
    std::fs::create_dir_all(&rig.root).unwrap();
    std::fs::write(
        rig.root.join("egress-keys.json"),
        "[{\"route\": \"home\", \"key_id\"",
    )
    .unwrap();
    rig.egress.tick().await;
    // The route needs a key, and makes none on a list it cannot read: a person fixes the file.
    let state = status(&rig);
    assert_eq!(state.state, Phase::NotSetUp, "{state:?}");
    assert_eq!(state.reason_code, Some(ReasonCode::KeyRecordsUnreadable));
    assert!(!rig.engine.lock().unwrap().secrets.contains_key(SECRET));
    // It is left as it was, and the read for verify says why it shows less.
    assert_eq!(
        std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap(),
        "[{\"route\": \"home\", \"key_id\""
    );
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    assert!(listed.records_error.is_some());
}

/// A list of keys that cannot be read, as a write broken off would leave it.
fn corrupt_the_list(rig: &Rig) {
    std::fs::create_dir_all(&rig.root).unwrap();
    std::fs::write(
        rig.root.join("egress-keys.json"),
        "[{\"route\": \"home\", \"key_id\"",
    )
    .unwrap();
}

#[tokio::test]
async fn an_unreadable_list_leaves_a_route_with_its_own_key_alone() {
    // The route's key is stored by hand: it needs nothing from the list.
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    corrupt_the_list(&rig);
    start(&rig).await;
    assert_eq!(
        read_when_written(rig.dir.join("up.key")).await,
        "tskey-auth-home-SECRET"
    );
}

#[tokio::test]
async fn an_unreadable_list_leaves_a_route_already_up_up() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    bring_up(&rig, &[("home", true, true)]).await;
    tick_until(&rig, 100, |s| s.up).await;
    corrupt_the_list(&rig);
    for _ in 0..3 {
        rig.egress.tick().await;
    }
    let state = status(&rig);
    assert!(state.up, "{state:?}");
}

#[tokio::test]
async fn a_state_folder_spelled_another_way_is_still_this_workers() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    rig.egress.tick().await;
    let mut next = (**rig.config.load()).clone();
    std::fs::create_dir_all(rig.root.join("nested")).unwrap();
    next.egress.state_dir = format!("{}/nested/..", rig.root.display());
    rig.config.store(Arc::new(next));
    rig.egress.tick().await;
    rig.egress.tick().await;
    let state = status(&rig);
    assert_ne!(
        state.reason_code,
        Some(ReasonCode::StateFolderInUse),
        "{state:?}"
    );
}

#[tokio::test]
async fn key_files_are_left_alone_without_the_state_folder() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(created("kMint1CNTRL", MINTED))
        .mount(&rig.admin)
        .await;
    start(&rig).await;
    let before = std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap();
    // Another process on the same folder, holding no lock: it marks nothing.
    let other = tailscale::egress::Egress::new(
        rig.config.clone(),
        stand_in::engine(rig.engine.clone()),
        Arc::new(|_| {}),
    );
    let attempts = rig.root.join("egress-key-attempts.json");
    let original = std::fs::read(&attempts).unwrap();
    other.backdate_mint_attempts(Duration::from_secs(60));
    assert_eq!(std::fs::read(attempts).unwrap(), original);
    other.supersede(&rig.config.load(), "home");
    other.retry_deletes_now().await;
    assert_eq!(
        std::fs::read_to_string(rig.root.join("egress-keys.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn a_not_found_on_the_credentials_own_tailnet_proves_nothing() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "kWide1CNTRL", "key": "tskey-auth-kWide1CNTRL-WIDEVALUE",
            "capabilities": {"devices": {"create": {"reusable": true, "ephemeral": false,
                "preauthorized": true, "tags": ["tag:egress"]}}},
        })))
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(refusal(404, "not found"))
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    // `-` is whatever tailnet the credential names now: its 404 does not say the key is gone.
    let listed = mint::list(&rig.egress, mint::KeysListInput {}).await;
    let row = listed
        .keys
        .iter()
        .find(|k| k.key_id == "kWide1CNTRL")
        .unwrap();
    assert!(row.rejected && !row.deleted, "{row:?}");
}

#[tokio::test]
async fn backdating_no_attempt_makes_no_file() {
    let rig = rig(OnDown::FailClosed, &["home"]).await;
    rig.egress.backdate_mint_attempts(Duration::from_secs(60));
    assert!(!rig.root.join("egress-key-attempts.json").exists());
}

#[tokio::test]
async fn overlapping_deletion_retries_ask_once() {
    let rig = connected(|_| {}).await;
    the_routes_key()
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "kWide1CNTRL", "key": "tskey-auth-kWide1CNTRL-WIDEVALUE",
            "capabilities": {"devices": {"create": {"reusable": true, "ephemeral": false,
                "preauthorized": true, "tags": ["tag:egress"]}}},
        })))
        .mount(&rig.admin)
        .await;
    // The first deletion fails; the next, slow to answer, is asked once even when two passes
    // overlap.
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(refusal(500, "internal error"))
        .up_to_n_times(1)
        .mount(&rig.admin)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v2/tailnet/-/keys/kWide1CNTRL"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(300)))
        .expect(1)
        .mount(&rig.admin)
        .await;
    rig.egress.tick().await;
    tokio::join!(
        rig.egress.retry_deletes_now(),
        rig.egress.retry_deletes_now()
    );
}

#[tokio::test]
async fn a_manual_key_and_restored_state_need_exactly_the_route_tag() {
    for restored in [false, true] {
        let rig = rig(OnDown::FailClosed, &["home"]).await;
        if restored {
            std::fs::create_dir_all(&rig.dir).unwrap();
            std::fs::write(rig.dir.join("tailscaled.state"), "{}").unwrap();
            rig.engine.lock().unwrap().secrets.clear();
            running_as(&rig, &["tag:other"], true);
        }
        start(&rig).await;
        running_as(&rig, &["tag:egress"], true);
        tick_until(&rig, 100, |state| state.up).await;
        for identity in [
            json!(null),
            json!({"ID": "nRoute", "Tags": []}),
            json!({"ID": "nRoute", "Tags": ["tag:other"]}),
            json!({"ID": "nRoute", "Tags": ["tag:egress", "tag:extra"]}),
            json!({"ID": "nRoute", "Tags": ["tag:egress", null]}),
        ] {
            write_state(
                &rig.dir,
                json!({
                    "BackendState": "Running", "Self": identity,
                    "Peer": {"nodekey:0": {"HostName": "home", "Online": true,
                              "ExitNodeOption": true, "ExitNode": true}}
                }),
            );
            rig.egress.tick().await;
            let state = status(&rig);
            assert!(!state.up);
            assert_eq!(state.reason_code, Some(ReasonCode::TagMissing));
            assert!(!gate_forwards(rig.port).await);
        }
        assert_eq!(key_requests(&rig).await, 0);
    }
}
