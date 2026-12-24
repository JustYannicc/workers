//! A stand-in for what the admin API functions talk to: the admin API itself
//! (a `wiremock` server on loopback) and the engine functions they call
//! (`auth::get_token`, `secrets::*`, `state::*`), kept in memory.
#![allow(dead_code)]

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
    /// What `auth::get_token` answers for one provider (`tailscale::work`), before `token_hook`;
    /// a provider in neither gets `null`, as connect answers an account it does not have.
    pub token_hooks: HashMap<String, Value>,
    /// Vault secrets: name -> (value, consumers).
    pub secrets: HashMap<String, (String, Vec<String>)>,
    /// The manager token of a secrets worker that has one (0.2.7 on), and the file it is in.
    pub manager: Option<(std::path::PathBuf, String)>,
    /// `secrets::status` fails, the rest of the secrets worker answers.
    pub fail_status: bool,
    /// Secrets that worker recorded as a worker's own: created without the token.
    pub worker_created: Vec<String>,
    /// `state`: (scope, key) -> value.
    pub state: HashMap<(String, String), Value>,
    /// Scopes claimed by a worker (`state::claim-namespace`).
    pub claimed: Vec<String>,
    /// Every call made, in order: (function id, payload).
    pub calls: Vec<(String, Value)>,
    /// The worker's own settings entry (`configuration::get` / `set`).
    pub config: Option<Value>,
    /// What `connect::services::register` answers; `None` means connect is not on the engine.
    pub connect_register: Option<Result<Value, String>>,
    /// How many `connect::services::register` calls answer as `connect_register` says; every
    /// later one is refused. None: all of them.
    pub connect_register_ok_calls: Option<usize>,
    /// What `connect::services::list` answers.
    pub connect_services: Option<Result<Value, String>>,
    /// `secrets::compare-and-set` fails, as a secrets worker that is away does.
    pub fail_store: bool,
    /// `secrets::resolve` fails: the secrets worker went away.
    pub fail_resolve: bool,
    /// `secrets::compare-and-set` stores the value and then fails, as a call whose answer is
    /// lost after the write landed does.
    pub store_lands_then_fails: bool,
    /// Written under its name just before the next `secrets::compare-and-set` is judged: a
    /// person storing a key at that moment.
    pub written_before_store: Option<(String, String)>,
    /// What `engine::functions::info` answers as `connect::services::register`'s
    /// `request_schema`.
    pub register_schema: Option<Value>,
}

pub type Shared = Arc<Mutex<Engine>>;

/// Makes the secrets worker one that takes a manager token, kept in a file under `dir`.
pub fn with_manager_token(shared: &Shared, dir: &std::path::Path) -> String {
    let token = format!("iiism_{}", "0123456789abcdef".repeat(2));
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join("manager.token");
    std::fs::write(&file, &token).unwrap();
    shared.lock().unwrap().manager = Some((file, token.clone()));
    token
}

pub fn engine(shared: Shared) -> EngineCall {
    Arc::new(move |function_id: String, payload: Value| {
        let shared = shared.clone();
        Box::pin(async move { answer(&shared, &function_id, payload) })
    })
}

fn answer(shared: &Shared, function_id: &str, payload: Value) -> Result<Value, String> {
    let mut engine = shared.lock().unwrap();
    engine
        .calls
        .push((function_id.to_string(), payload.clone()));
    let text = |field: &str| payload[field].as_str().unwrap_or_default().to_string();
    let forbidden = || Err("remote error (SECRET_FORBIDDEN): takes the manager token".to_string());
    let given = payload.get("manager_token").and_then(Value::as_str);
    let proven = match &engine.manager {
        Some((_, token)) => given == Some(token),
        // An older secrets worker is never sent a token: its compare-and-set refuses the field.
        None => {
            assert_eq!(given, None, "{function_id} got a token it did not ask for");
            true
        }
    };
    match function_id {
        "secrets::status" if engine.fail_status => {
            Err("remote error (TIMEOUT): secrets did not answer".to_string())
        }
        "secrets::status" => Ok(match &engine.manager {
            Some((file, _)) => {
                json!({ "count": 0, "manager": { "token_source": "file", "token_file": file } })
            }
            None => json!({ "count": 0 }),
        }),
        "engine::functions::list" => {
            let prefix = text("prefix");
            let served: Vec<Value> = [
                (
                    "auth::get_token",
                    engine.token_hook.is_some() || !engine.token_hooks.is_empty(),
                ),
                (
                    "connect::services::register",
                    engine.connect_register.is_some(),
                ),
            ]
            .into_iter()
            .filter(|(id, on)| *on && id.starts_with(&prefix))
            .map(|(id, _)| json!({ "function_id": id }))
            .collect();
            Ok(json!({ "functions": served }))
        }
        "engine::functions::info" => {
            match (text("function_id").as_str(), &engine.register_schema) {
                ("connect::services::register", Some(schema))
                    if engine.connect_register.is_some() =>
                {
                    Ok(
                        json!({ "function_id": "connect::services::register", "request_schema": schema }),
                    )
                }
                (id, _) => Err(format!(
                    "remote error (NOT_FOUND): Function '{id}' is not registered."
                )),
            }
        }
        "connect::services::list" => engine.connect_services.clone().unwrap_or_else(|| {
            Err("remote error (function_not_found): connect::services::list".to_string())
        }),
        "connect::services::register"
            if engine.connect_register_ok_calls.is_some_and(|ok| {
                engine
                    .calls
                    .iter()
                    .filter(|(f, _)| f == "connect::services::register")
                    .count()
                    > ok
            }) =>
        {
            Err("remote error (ServiceRejected): The service was not registered".to_string())
        }
        "connect::services::register" => engine.connect_register.clone().unwrap_or_else(|| {
            Err("remote error (function_not_found): connect::services::register".to_string())
        }),
        "auth::get_token" => {
            if let Some(answer) = engine.token_hooks.get(&text("provider")) {
                return Ok(answer.clone());
            }
            match &engine.token_hook {
                Some(answer) if engine.token_hooks.is_empty() => Ok(answer.clone()),
                Some(_) => Ok(Value::Null),
                None if !engine.token_hooks.is_empty() => Ok(Value::Null),
                None => Err("remote error (function_not_found): auth::get_token".to_string()),
            }
        }
        "secrets::resolve" if engine.fail_resolve => {
            Err("remote error (TIMEOUT): secrets did not answer".to_string())
        }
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
            if engine.fail_store {
                return Err("remote error (TIMEOUT): secrets did not answer".to_string());
            }
            if let Some((name, value)) = engine.written_before_store.take() {
                engine
                    .secrets
                    .insert(name, (value, vec!["tailscale".to_string()]));
            }
            // As the stock secrets worker's store does (secrets/src/store.rs, compare_and_set):
            // no `expected` creates only when absent; an `expected` replaces only that value,
            // keeping the allow-list.
            let name = text("name");
            let expected = payload.get("expected").and_then(Value::as_str);
            match (engine.secrets.get(&name).cloned(), expected) {
                (None, None) => {
                    let consumers: Vec<String> =
                        serde_json::from_value(payload["consumers"].clone()).unwrap_or_default();
                    if !consumers.iter().any(|c| c == "tailscale") {
                        return Err(
                            "remote error (INVALID_REQUEST): consumers must include the caller"
                                .to_string(),
                        );
                    }
                    if !proven {
                        if consumers.len() > 1 {
                            return forbidden();
                        }
                        engine.worker_created.push(name.clone());
                    }
                    engine.secrets.insert(name, (text("value"), consumers));
                }
                (Some((current, consumers)), Some(expected)) if current == expected => {
                    engine.secrets.insert(name, (text("value"), consumers));
                }
                _ => return Ok(json!({ "swapped": false })),
            }
            if engine.store_lands_then_fails {
                return Err("remote error (TIMEOUT): secrets did not answer".to_string());
            }
            Ok(json!({ "swapped": true }))
        }
        "secrets::set" => {
            // Token or not, a secret a worker created for itself takes no other value.
            if !proven || engine.worker_created.contains(&text("name")) {
                return forbidden();
            }
            let consumers: Vec<String> =
                serde_json::from_value(payload["consumers"].clone()).unwrap_or_default();
            engine
                .secrets
                .insert(text("name"), (text("value"), consumers));
            Ok(json!({ "ref": format!("secret://{}", text("name")) }))
        }
        "secrets::delete"
            if !proven
                && engine
                    .secrets
                    .get(&text("name"))
                    .is_some_and(|(_, readers)| readers.len() > 1) =>
        {
            forbidden()
        }
        "secrets::delete" => match engine.secrets.remove(&text("name")) {
            Some(_) => Ok(json!({ "deleted": true })),
            None => Err("remote error (SECRET_NOT_FOUND): no such secret".to_string()),
        },
        "configuration::get" => Ok(json!({ "id": text("id"), "value": engine.config.clone() })),
        "configuration::set" => {
            engine.config = Some(payload["value"].clone());
            Ok(json!({ "id": text("id") }))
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

/// A token from `auth::get_token`, as connect answers a client_credentials service's owner:
/// `{ type: "oauth", access_token, expires_at }`, `expires_at` in Unix seconds, and nothing else
/// (no user, client id or secret).
pub fn hook_token() -> Option<Value> {
    Some(json!({ "type": "oauth", "access_token": "hook-token", "expires_at": 4_102_444_800u64 }))
}
