//! A stand-in for what the admin API functions talk to: the admin API itself
//! (a `wiremock` server on loopback) and the engine functions they call
//! (`auth::get_token`, `secrets::*`, `state::*`, `configuration::*`, `compose::restart`), kept
//! in memory. [`socket`] serves the same engine over the SDK's WebSocket, for a worker binary.
#![allow(dead_code)]

pub mod socket;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tailscale::api::{Api, EngineCall};
use tailscale::config::{ApiConfig, SharedConfig, WorkerConfig};
use wiremock::MockServer;

#[derive(Default)]
pub struct Engine {
    /// What `auth::get_token` answers; `None` means no worker serves it.
    pub token_hook: Option<Value>,
    /// Vault secrets: name -> (value, consumers).
    pub secrets: HashMap<String, (String, Vec<String>)>,
    /// `state`: (scope, key) -> value.
    pub state: HashMap<(String, String), Value>,
    /// Scopes claimed by a worker (`state::claim-namespace`).
    pub claimed: Vec<String>,
    /// Every call made, in order: (function id, payload).
    pub calls: Vec<(String, Value)>,
    /// The worker's own settings entry (`configuration::get` / `set`).
    pub config: Option<Value>,
    /// Containers `compose::restart` restarted, in order, once it answered.
    pub restarted: Vec<String>,
    /// Containers `compose::restart` was asked to restart, in order, as each call began.
    pub restart_asked: Vec<String>,
    /// `compose::restart` fails while this is set (Compose is unreachable).
    pub restart_fails: bool,
    /// `compose::restart` takes this long to answer (Compose stopping a slow worker).
    pub restart_takes: Option<std::time::Duration>,
}

pub type Shared = Arc<Mutex<Engine>>;

pub fn engine(shared: Shared) -> EngineCall {
    Arc::new(move |function_id: String, payload: Value| {
        let shared = shared.clone();
        Box::pin(async move {
            if function_id == "compose::restart" {
                let takes = {
                    let mut engine = shared.lock().unwrap();
                    let container = payload["container"].as_str().unwrap_or_default();
                    engine.restart_asked.push(container.to_string());
                    engine.restart_takes
                };
                if let Some(takes) = takes {
                    tokio::time::sleep(takes).await;
                }
            }
            answer(&shared, &function_id, payload)
        })
    })
}

pub fn answer(shared: &Shared, function_id: &str, payload: Value) -> Result<Value, String> {
    let mut engine = shared.lock().unwrap();
    engine
        .calls
        .push((function_id.to_string(), payload.clone()));
    let text = |field: &str| payload[field].as_str().unwrap_or_default().to_string();
    match function_id {
        "engine::functions::list" => Ok(json!({ "functions": if engine.token_hook.is_some() {
            json!([{ "function_id": "auth::get_token" }])
        } else {
            json!([])
        }})),
        "auth::get_token" => engine
            .token_hook
            .clone()
            .ok_or_else(|| "remote error (function_not_found): auth::get_token".to_string()),
        "secrets::resolve" => {
            let reference = text("ref");
            let name = reference.trim_start_matches("secret://");
            match engine.secrets.get(name) {
                Some((value, consumers)) if consumers.iter().any(|c| c == "tailscale") => {
                    Ok(json!({ "name": name, "value": value }))
                }
                Some(_) => Err("remote error (SECRET_FORBIDDEN): not a consumer".to_string()),
                None => Err("remote error (SECRET_NOT_FOUND): no such secret".to_string()),
            }
        }
        "secrets::get" => match engine.secrets.get(&text("name")) {
            Some((_, consumers)) => {
                Ok(json!({ "ref": format!("secret://{}", text("name")), "consumers": consumers }))
            }
            None => Err("remote error (SECRET_NOT_FOUND): no such secret".to_string()),
        },
        "secrets::compare-and-set" => {
            let name = text("name");
            if engine.secrets.contains_key(&name) {
                return Ok(json!({ "swapped": false }));
            }
            let consumers: Vec<String> =
                serde_json::from_value(payload["consumers"].clone()).unwrap_or_default();
            if !consumers.iter().any(|c| c == "tailscale") {
                return Err(
                    "remote error (INVALID_REQUEST): consumers must include the caller".to_string(),
                );
            }
            engine.secrets.insert(name, (text("value"), consumers));
            Ok(json!({ "swapped": true }))
        }
        "secrets::set" => {
            let consumers: Vec<String> =
                serde_json::from_value(payload["consumers"].clone()).unwrap_or_default();
            engine
                .secrets
                .insert(text("name"), (text("value"), consumers));
            Ok(json!({ "ref": format!("secret://{}", text("name")) }))
        }
        "secrets::delete" => match engine.secrets.remove(&text("name")) {
            Some(_) => Ok(json!({ "deleted": true })),
            None => Err("remote error (SECRET_NOT_FOUND): no such secret".to_string()),
        },
        "configuration::ensure" => {
            if engine.config.as_ref().is_none_or(Value::is_null) {
                engine.config = Some(payload["initial_value"].clone());
            }
            Ok(json!({ "id": text("id") }))
        }
        "configuration::get" => Ok(json!({ "id": text("id"), "value": engine.config.clone() })),
        "configuration::set" => {
            engine.config = Some(payload["value"].clone());
            Ok(json!({ "id": text("id") }))
        }
        "compose::restart" => {
            if engine.restart_fails {
                return Err("remote error (function_not_found): compose::restart".to_string());
            }
            engine.restarted.push(text("container"));
            Ok(json!({ "container": text("container") }))
        }
        "state::claim-namespace" => {
            let mut claimed = false;
            for scope in payload["scopes"].as_array().into_iter().flatten() {
                let scope = scope.as_str().unwrap().to_string();
                if !engine.claimed.contains(&scope) {
                    engine.claimed.push(scope);
                    claimed = true;
                }
            }
            Ok(json!({ "claimed": claimed }))
        }
        "tailscale::state::get" => {
            let key = (text("scope"), text("key"));
            if !engine.claimed.contains(&key.0) {
                return Err("remote error (FORBIDDEN): scope not claimed".to_string());
            }
            Ok(engine.state.get(&key).cloned().unwrap_or(Value::Null))
        }
        "tailscale::state::compare-and-set" => {
            let key = (text("scope"), text("key"));
            if !engine.claimed.contains(&key.0) {
                return Err("remote error (FORBIDDEN): scope not claimed".to_string());
            }
            let current = engine.state.get(&key).cloned();
            let matches = match payload.get("expected") {
                None => current.is_none(),
                Some(expected) => current.as_ref() == Some(expected),
            };
            if !matches {
                return Ok(json!({ "swapped": false, "current": current }));
            }
            if payload["value"].is_null() {
                engine.state.remove(&key);
            } else {
                engine.state.insert(key, payload["value"].clone());
            }
            Ok(json!({ "swapped": true }))
        }
        other => Err(format!("remote error (function_not_found): {other}")),
    }
}

pub struct World {
    pub server: MockServer,
    pub engine: Shared,
    pub api: Api,
    /// The worker's settings, which a test may change while it runs.
    pub config: SharedConfig,
}

/// A stand-in API and engine. `token_hook` is what `auth::get_token` answers.
pub async fn world(token_hook: Option<Value>, configure: impl FnOnce(&mut ApiConfig)) -> World {
    world_with(token_hook, |config| configure(&mut config.api)).await
}

/// [`world`], with the whole worker configuration in reach (`node_guard`, the CLI).
pub async fn world_with(
    token_hook: Option<Value>,
    configure: impl FnOnce(&mut WorkerConfig),
) -> World {
    allow_loopback();
    let server = MockServer::start().await;
    let engine: Shared = Arc::new(Mutex::new(Engine {
        token_hook,
        ..Engine::default()
    }));
    let mut config = WorkerConfig::default();
    config.api.base_url = server.uri();
    configure(&mut config);
    config.validate().expect("test configuration is valid");
    let config = config.into_shared();
    let api = Api::new(config.clone(), self::engine(engine.clone()));
    World {
        server,
        engine,
        api,
        config,
    }
}

/// The stand-in API listens on loopback, which the worker accepts only with this opt-in.
pub fn allow_loopback() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: set once, before any test thread reads it, to the same value every time.
    ONCE.call_once(|| unsafe { std::env::set_var(tailscale::config::LOOPBACK_ENV, "1") });
}

/// A token from `auth::get_token`, as a credential vault would answer.
pub fn hook_token() -> Option<Value> {
    Some(json!({ "access_token": "hook-token", "expires_at": 4_102_444_800u64 }))
}
