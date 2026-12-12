//! `tailscale::api::get` and `tailscale::api::call`: any admin API endpoint the
//! typed functions do not cover (webhooks, invites, posture integrations, log
//! streaming, Services, OAuth apps, contacts, …), under the same rules:
//! answers never carry a credential, and a body never carries one as a value.

use std::collections::BTreeMap;
use std::sync::Arc;

use iii_sdk::IIIClient;
use reqwest::Method;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{FunctionSpec, register_api_fn, spec};
use crate::api::{Api, Body, HUJSON, Request, Response, check_path, secrets, this_node};

pub const GET_ID: &str = "tailscale::api::get";
pub const CALL_ID: &str = "tailscale::api::call";

const GET_DESC: &str = "GET any Tailscale admin API endpoint (path relative to /api/v2, `-` for this tailnet, e.g. /tailnet/-/webhooks). Use it for what the typed functions do not cover. Credentials in the answer are withheld.";
const CALL_DESC: &str = "Call any Tailscale admin API endpoint with any method (path relative to /api/v2). A body carrying a credential as a value is refused unsent: give credential fields as secret://NAME, which the worker resolves when the operator listed it in api.body_secrets. Credentials in the answer are withheld; for endpoints that mint one (new keys, webhooks, rotations) name store_secret_as and the value is stored as secret://NAME. Use the typed functions where they exist: they validate and explain.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetInput {
    /// Path relative to /api/v2, starting with `/`.
    pub path: String,
    /// Query parameters; a list value repeats the parameter.
    #[serde(default)]
    pub query: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CallInput {
    /// GET, POST, PUT, PATCH or DELETE.
    pub method: HttpMethod,
    /// Path relative to /api/v2, starting with `/`.
    pub path: String,
    /// Query parameters; a list value repeats the parameter.
    #[serde(default)]
    pub query: BTreeMap<String, Value>,
    /// JSON body; with `hujson: true`, a string sent as HuJSON text.
    #[serde(default)]
    pub body: Option<Value>,
    /// Send `body` (a string) as `application/hujson`.
    #[serde(default)]
    pub hujson: bool,
    /// Store a credential the answer carries as secret://<store_secret_as>; required for endpoints that mint one.
    #[serde(default)]
    pub store_secret_as: Option<String>,
    /// Workers besides this one that may read a stored credential.
    #[serde(default)]
    pub consumers: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RawOutput {
    /// HTTP status.
    pub status: u16,
    /// ETag of the answer, when it has one.
    pub etag: Option<String>,
    /// The answer, with credentials replaced by "[withheld]".
    pub body: Value,
    /// JSON pointers of the values withheld.
    pub withheld: Vec<String>,
    /// Where a credential from the answer was stored (secret://NAME).
    pub stored: Option<String>,
}

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<GetInput, RawOutput>(GET_ID, GET_DESC),
        spec::<CallInput, RawOutput>(CALL_ID, CALL_DESC),
    ]
}

pub fn register(iii: &IIIClient, api: &Arc<Api>) {
    register_api_fn!(iii, api, GET_ID, GET_DESC, GetInput, get);
    register_api_fn!(iii, api, CALL_ID, CALL_DESC, CallInput, call);
}

fn query_pairs(query: &BTreeMap<String, Value>) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    for (key, value) in query {
        let values: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for value in values {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => {
                    return Err(format!(
                        "invalid_request: query `{key}` must be text, a number, a boolean or a list of them"
                    ));
                }
            };
            if secrets::looks_like_key(&text) {
                return Err(format!(
                    "credential_in_body: query `{key}` carries a credential; nothing was sent"
                ));
            }
            pairs.push((key.clone(), text));
        }
    }
    Ok(pairs)
}

/// Token minting stays with the worker's credentials, never a caller.
fn check_target(path: &str) -> Result<(), String> {
    check_path(path)?;
    if path.starts_with("/oauth/") || path == "/oauth" {
        return Err("invalid_request: the OAuth token endpoint is not callable".to_string());
    }
    Ok(())
}

/// The access policy is saved only through `policy::set`, which validates it, runs the
/// required tests, checks its version and keeps the one it replaces.
fn check_write(method: &Method, path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    if *method != Method::GET && matches!(parts.as_slice(), ["tailnet", _, "acl"]) {
        return Err(
            "invalid_request: the access policy is saved with tailscale::policy::set, which validates it and keeps the version it replaces (nothing was sent)"
                .to_string(),
        );
    }
    Ok(())
}

/// POST endpoints whose answer is a brand-new credential.
fn mints_credential(method: &Method, path: &str) -> bool {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    *method == Method::POST
        && matches!(
            parts.as_slice(),
            ["tailnet", _, "keys"]
                | ["tailnet", _, "webhooks"]
                | ["webhooks", _, "rotate"]
                | ["tailnet", _, "oauth-apps"]
                // A new tailnet's answer carries its only OAuth client secret.
                | ["organizations", _, "tailnets"]
        )
}

/// A write to a device, or suspending or deleting a user, passes the node guard first.
async fn guard_this_node(
    api: &Api,
    method: &Method,
    path: &str,
    body: Option<&Value>,
) -> Result<(), String> {
    if *method == Method::GET {
        return Ok(());
    }
    // Anything but `true` at `pointer` in the body, keys matched whatever their case (as the
    // API's decoder matches them); a body that is not JSON (HuJSON text) counts too, since it
    // cannot be read here.
    let off = |pointer: &str| match body {
        Some(Value::String(_)) => true,
        Some(body) => set_other_than_true(body, &pointer.split('/').skip(1).collect::<Vec<_>>()),
        None => false,
    };
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match parts.as_slice() {
        ["device", device, ..] => this_node::allow_device(api, device).await,
        ["users", user, "suspend" | "delete"] => this_node::allow_user(api, user).await,
        ["tailnet", _, "settings"] => this_node::allow_tailnet_change(
            api,
            this_node::TailnetChange {
                https_off: off("/httpsEnabled"),
                ..Default::default()
            },
        ),
        ["tailnet", _, "dns", "preferences"] => this_node::allow_tailnet_change(
            api,
            this_node::TailnetChange {
                magic_dns_off: off("/magicDNS"),
                ..Default::default()
            },
        ),
        ["tailnet", _, "dns", "configuration"] => this_node::allow_tailnet_change(
            api,
            this_node::TailnetChange {
                magic_dns_off: off("/preferences/magicDNS"),
                ..Default::default()
            },
        ),
        _ => Ok(()),
    }
}

/// Whether some value at `keys` (each matched whatever its case) is anything but `true`.
fn set_other_than_true(value: &Value, keys: &[&str]) -> bool {
    let Some((key, rest)) = keys.split_first() else {
        return value != &Value::Bool(true);
    };
    value.as_object().is_some_and(|object| {
        object
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(key))
            .any(|(_, inner)| set_other_than_true(inner, rest))
    })
}

fn output(
    response: Response,
    stored: Option<String>,
    withheld: Vec<String>,
    body: Value,
) -> RawOutput {
    RawOutput {
        status: response.status,
        etag: response.etag,
        body,
        withheld,
        stored,
    }
}

pub async fn get(api: &Api, input: GetInput) -> Result<RawOutput, String> {
    check_target(&input.path)?;
    let mut request = Request::get(input.path);
    request.query = query_pairs(&input.query)?;
    let response = api.send(request).await?;
    let (body, taken) = secrets::withhold(response.body.clone());
    let withheld = taken.into_iter().map(|w| w.path).collect();
    Ok(output(response, None, withheld, body))
}

pub async fn call(api: &Api, input: CallInput) -> Result<RawOutput, String> {
    check_target(&input.path)?;
    let method = match input.method {
        HttpMethod::Get => Method::GET,
        HttpMethod::Post => Method::POST,
        HttpMethod::Put => Method::PUT,
        HttpMethod::Patch => Method::PATCH,
        HttpMethod::Delete => Method::DELETE,
    };
    check_write(&method, &input.path)?;
    guard_this_node(api, &method, &input.path, input.body.as_ref()).await?;
    let store_as = input.store_secret_as.filter(|name| !name.is_empty());
    if store_as.is_some() && !mints_credential(&method, &input.path) {
        return Err(format!(
            "invalid_request: store_secret_as is only for calls that create a credential, not {} {} (nothing was sent)",
            method, input.path
        ));
    }
    if mints_credential(&method, &input.path) && store_as.is_none() {
        return Err(format!(
            "invalid_request: {} {} returns a new credential; name store_secret_as so it is kept (nothing was sent)",
            method, input.path
        ));
    }
    let mut request = Request::new(method, input.path);
    request.query = query_pairs(&input.query)?;
    let mut sent_values: Vec<String> = Vec::new();
    request.body = match (input.body, input.hujson) {
        (None, _) => Body::None,
        (Some(Value::String(text)), true) => {
            if secrets::looks_like_key(&text) || text.contains("tskey-") {
                return Err(
                    "credential_in_body: the HuJSON body carries a credential; nothing was sent"
                        .to_string(),
                );
            }
            Body::Text {
                content_type: HUJSON,
                text,
            }
        }
        (Some(_), true) => {
            return Err("invalid_request: a HuJSON body must be a string".to_string());
        }
        (Some(body), false) => {
            let allowed = api.settings().allowed_body_secrets();
            let (body, values) = secrets::prepare_body(api.engine(), body, &allowed).await?;
            sent_values = values;
            Body::Json(body)
        }
    };
    if let Some(name) = &store_as {
        secrets::ensure_free(api.engine(), name).await?;
    }
    let response = api.send(request).await.map_err(|error| {
        // An answer that echoes a secret the worker put in must not carry it back out.
        sent_values.iter().fold(error, |error, value| {
            error.replace(value.as_str(), secrets::WITHHELD)
        })
    })?;
    let (mut body, taken) = secrets::withhold(response.body.clone());
    for value in &sent_values {
        scrub_value(&mut body, value);
    }
    let withheld: Vec<String> = taken.iter().map(|w| w.path.clone()).collect();
    let stored = match (&store_as, taken.as_slice()) {
        (Some(name), [one]) => {
            Some(secrets::store(api.engine(), name, &one.value, &input.consumers).await?)
        }
        (Some(name), []) => {
            return Err(format!(
                "api_error: the call succeeded but its answer carried no credential to store as secret://{name}"
            ));
        }
        (Some(_), _) => {
            return Err(format!(
                "api_error: the call succeeded but its answer carried {} credentials ({}); none was stored",
                taken.len(),
                withheld.join(", ")
            ));
        }
        (None, _) => None,
    };
    Ok(output(response, stored, withheld, body))
}

/// Replace `secret` wherever it appears in a string of `value`.
fn scrub_value(value: &mut Value, secret: &str) {
    match value {
        Value::String(text) if text.contains(secret) => {
            *text = text.replace(secret, secrets::WITHHELD)
        }
        Value::Array(items) => items.iter_mut().for_each(|item| scrub_value(item, secret)),
        Value::Object(map) => map.values_mut().for_each(|item| scrub_value(item, secret)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minting_endpoints_are_known() {
        assert!(mints_credential(&Method::POST, "/tailnet/-/keys"));
        assert!(mints_credential(&Method::POST, "/webhooks/abc/rotate"));
        assert!(mints_credential(
            &Method::POST,
            "/organizations/o1/tailnets"
        ));
        assert!(!mints_credential(&Method::GET, "/tailnet/-/keys"));
        assert!(!mints_credential(&Method::POST, "/tailnet/-/keys/k1"));
    }

    #[test]
    fn the_token_endpoint_is_out_of_reach() {
        assert!(check_target("/oauth/token").is_err());
        assert!(check_target("/tailnet/-/webhooks").is_ok());
    }
}
