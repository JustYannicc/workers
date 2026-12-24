//! `tailscale::keys::*`: auth keys and OAuth clients of the tailnet. A new
//! key's value never comes back: it is stored in the `secrets` worker and the
//! caller gets `secret://NAME`.

use std::sync::Arc;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::devices::strings;
use super::{FunctionSpec, register_api_fn, spec};
use crate::api::minted::Minted;
use crate::api::{Api, Request, secrets, segment};

pub const LIST_ID: &str = "tailscale::keys::list";
pub const GET_ID: &str = "tailscale::keys::get";
pub const CREATE_ID: &str = "tailscale::keys::create";
pub const DELETE_ID: &str = "tailscale::keys::delete";

const LIST_DESC: &str = "List the tailnet's auth keys and OAuth clients (with all=true, every user's), without their values.";
const GET_DESC: &str = "One auth key or OAuth client by id, without its value.";
const CREATE_DESC: &str = "Create an auth key (key_type=auth) for adding devices, or an OAuth client (key_type=client). The value is stored in the secrets worker as secret://<store_as>, readable by this worker and the listed consumers, and only that reference is returned; nothing is created when the name is taken.";
const DELETE_DESC: &str =
    "Revoke and delete an auth key or OAuth client. Anything still using it loses access.";

#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct Key {
    /// Key id.
    pub id: String,
    /// `auth` (adds devices), `client` (an OAuth client), `api` (an API access token) or `federated`.
    pub key_type: String,
    /// Description given at creation.
    pub description: String,
    /// When it was created (RFC 3339).
    pub created: Option<String>,
    /// When it expires (RFC 3339).
    pub expires: Option<String>,
    /// When it was revoked, if it was.
    pub revoked: Option<String>,
    /// Whether it can no longer be used.
    pub invalid: bool,
    /// Auth keys: usable more than once.
    pub reusable: bool,
    /// Auth keys: devices it adds are removed once offline.
    pub ephemeral: bool,
    /// Auth keys: devices it adds need no approval.
    pub preauthorized: bool,
    /// Tags given to the devices it adds, or that an OAuth client may set.
    pub tags: Vec<String>,
    /// OAuth clients: granted scopes.
    pub scopes: Vec<String>,
}

impl Key {
    pub fn from_api(value: &Value) -> Self {
        let text = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let opt = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && !s.starts_with("0001-01-01"))
                .map(ToOwned::to_owned)
        };
        let create = value
            .pointer("/capabilities/devices/create")
            .unwrap_or(&Value::Null);
        let flag = |field: &str| create.get(field).and_then(Value::as_bool).unwrap_or(false);
        let mut tags = strings(create, "tags");
        if tags.is_empty() {
            tags = strings(value, "tags");
        }
        Self {
            id: text("id"),
            key_type: Some(text("keyType"))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "auth".into()),
            description: text("description"),
            created: opt("created"),
            expires: opt("expires"),
            revoked: opt("revoked"),
            invalid: value
                .get("invalid")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            reusable: flag("reusable"),
            ephemeral: flag("ephemeral"),
            preauthorized: flag("preauthorized"),
            tags,
            scopes: strings(value, "scopes"),
        }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListInput {
    /// Every user's keys, not only the credential owner's.
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListOutput {
    /// Keys, without values.
    pub keys: Vec<Key>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct KeyInput {
    /// Key id from keys::list.
    pub key_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum KeyType {
    /// An auth key, for adding devices.
    Auth,
    /// An OAuth client (trust credential).
    Client,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateInput {
    /// Secret name to store the new value under (`secret://<store_as>`); must not exist yet.
    pub store_as: String,
    /// `auth` (default) or `client`.
    #[serde(default = "default_key_type")]
    pub key_type: KeyType,
    /// What it is for, shown in the admin console.
    #[serde(default)]
    pub description: Option<String>,
    /// Auth keys: usable more than once.
    #[serde(default)]
    pub reusable: bool,
    /// Auth keys: devices it adds are removed once offline.
    #[serde(default)]
    pub ephemeral: bool,
    /// Auth keys: devices it adds need no approval.
    #[serde(default)]
    pub preauthorized: bool,
    /// Tags for the devices it adds (auth), or that the client may set (client).
    #[serde(default)]
    pub tags: Vec<String>,
    /// OAuth clients: scopes to grant, such as `devices:core:read`.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Auth keys: seconds until it expires (Tailscale's default is 90 days).
    #[serde(default)]
    pub expiry_seconds: Option<u64>,
    /// Workers besides this one that may read the stored value.
    #[serde(default)]
    pub consumers: Vec<String>,
}

fn default_key_type() -> KeyType {
    KeyType::Auth
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CreateOutput {
    /// The new key, without its value.
    pub key: Key,
    /// Where the value is kept: `secret://<store_as>`.
    pub secret: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DeleteOutput {
    /// Key id that was deleted.
    pub key_id: String,
    /// Always true when the call succeeds.
    pub deleted: bool,
}

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<ListInput, ListOutput>(LIST_ID, LIST_DESC),
        spec::<KeyInput, Key>(GET_ID, GET_DESC),
        spec::<CreateInput, CreateOutput>(CREATE_ID, CREATE_DESC),
        spec::<KeyInput, DeleteOutput>(DELETE_ID, DELETE_DESC),
    ]
}

pub fn register(iii: &IIIClient, api: &Arc<Api>) {
    register_api_fn!(iii, api, LIST_ID, LIST_DESC, ListInput, list);
    register_api_fn!(iii, api, GET_ID, GET_DESC, KeyInput, get);
    register_api_fn!(iii, api, CREATE_ID, CREATE_DESC, CreateInput, create);
    register_api_fn!(iii, api, DELETE_ID, DELETE_DESC, KeyInput, delete);
}

pub async fn list(api: &Api, input: ListInput) -> Result<ListOutput, String> {
    let mut request = Request::get(api.tailnet_path("/keys"));
    if input.all {
        request = request.query("all", "true");
    }
    let (body, _) = secrets::withhold(api.send(request).await?.body);
    let keys = body
        .get("keys")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(Key::from_api)
        .collect();
    Ok(ListOutput { keys })
}

pub async fn get(api: &Api, input: KeyInput) -> Result<Key, String> {
    let path = api.tailnet_path(&format!("/keys/{}", segment("key_id", &input.key_id)?));
    let (body, _) = secrets::withhold(api.send(Request::get(path)).await?.body);
    Ok(Key::from_api(&body))
}

pub async fn create(api: &Api, input: CreateInput) -> Result<CreateOutput, String> {
    if let Some(bad) = input
        .tags
        .iter()
        .find(|t| !t.starts_with("tag:") || t.len() <= 4)
    {
        return Err(format!(
            "invalid_request: `{bad}` is not a tag (tags look like `tag:server`)"
        ));
    }
    let mut body = match input.key_type {
        KeyType::Auth => auth_key_body(
            input.reusable,
            input.ephemeral,
            input.preauthorized,
            &input.tags,
        ),
        KeyType::Client => {
            if input.scopes.is_empty() {
                return Err("invalid_request: an OAuth client needs at least one scope".to_string());
            }
            json!({ "keyType": "client", "scopes": input.scopes, "tags": input.tags })
        }
    };
    if let Some(description) = input.description.filter(|d| !d.is_empty()) {
        body["description"] = json!(description);
    }
    if let Some(seconds) = input.expiry_seconds {
        body["expirySeconds"] = json!(seconds);
    }
    // Before the key exists, so none is minted only to be deleted again.
    secrets::ensure_free(api.engine(), &input.store_as, &input.consumers).await?;
    let (key, value) = mint(api, body).await?;
    let secret = Minted::from_answer(&api.tailnet_path("/keys"), &json!({ "id": key.id }))
        .keep(api, &input.store_as, value.expose(), &input.consumers)
        .await?;
    Ok(CreateOutput { key, secret })
}

/// A new key's value, held only until it is stored: it never prints.
pub struct KeyValue(String);

impl KeyValue {
    /// The value, for the one call that stores it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for KeyValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(secrets::WITHHELD)
    }
}

/// POSTs `body` to `/keys` and takes the new key's value out of the answer; the key comes back
/// without it. Every caller stores the value at once and returns only a reference, and deletes
/// the key when it cannot. A key answered without its value is deleted here.
pub async fn mint(api: &Api, body: Value) -> Result<(Key, KeyValue), String> {
    let path = api.tailnet_path("/keys");
    let response = api.send(Request::post(path.clone(), body)).await?;
    let (clean, withheld) = secrets::withhold(response.body);
    let key = Key::from_api(&clean);
    match withheld.into_iter().find(|w| w.path == "/key") {
        Some(found) => Ok((key, KeyValue(found.value))),
        None => Err(format!(
            "api_error: a key was created but the API answered without its value; {}",
            Minted::from_answer(&path, &clean).undo(api).await
        )),
    }
}

/// The body of an auth key request.
pub fn auth_key_body(
    reusable: bool,
    ephemeral: bool,
    preauthorized: bool,
    tags: &[String],
) -> Value {
    json!({
        "keyType": "auth",
        "capabilities": { "devices": { "create": {
            "reusable": reusable,
            "ephemeral": ephemeral,
            "preauthorized": preauthorized,
            "tags": tags,
        }}},
    })
}

pub async fn delete(api: &Api, input: KeyInput) -> Result<DeleteOutput, String> {
    let path = api.tailnet_path(&format!("/keys/{}", segment("key_id", &input.key_id)?));
    api.send(Request::new(reqwest::Method::DELETE, path))
        .await?;
    Ok(DeleteOutput {
        key_id: input.key_id,
        deleted: true,
    })
}
