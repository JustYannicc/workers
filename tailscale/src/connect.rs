//! Tailscale as a connected account: the worker registers its service with iii's `connect`
//! worker, so a person connects Tailscale once on the Connections page (an OAuth client, kept by
//! connect) and the worker gets short-lived tokens from `auth::get_token {provider: "tailscale"}`.
//! It never sees the client's secret.
//!
//! The registration is sent only while connect serves `connect::services::register`, checked
//! with `engine::functions::list` as the `auth::get_token` check is. It counts only when
//! connect's own list (`connect::services::list`) then says the worker reads the service's
//! tokens itself (`read_by_owner`): a connect from before owner reads of `client_credentials`
//! drops `read_by` and takes the rest, and would answer `auth::get_token` with nothing. A connect that refuses it
//! leaves the worker running: it says so once, the egress routes say Tailscale cannot be
//! connected there yet, and the settings' OAuth client (`api.oauth_client_id` with a secret by
//! reference) still works.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::api::EngineCall;
use crate::api::credentials::lists_function;
use crate::egress::Egress;
use crate::functions::node::CONNECTED_ID;

pub const REGISTER_FN: &str = "connect::services::register";
pub const LIST_FN: &str = "connect::services::list";

/// Where OAuth clients are made today: the admin console's Trust credentials page
/// (https://tailscale.com/kb/1215/oauth-clients, "Setting up an OAuth client").
const CREDENTIALS_PAGE: &str = "https://console.tailscale.com/admin/settings/trust-credentials";

/// The steps on that page, in the console's words (docs/features/oauth-clients, "Setting up an
/// OAuth client"). One scope, `all`: the connected account can do what the person can, and it
/// "grants all other scopes as well as all device tags" (same page), so no tag has to be picked
/// and none has to own another. Then connect's own form takes the client's id and secret.
const CREDENTIALS_HOW: &str = "Open the link, press Credential and choose OAuth. Under scopes tick All, both Read and Write, then press Generate credential. Paste the client ID and the client secret here.";

/// What a token is asked for with: everything the client may do. docs/reference/trust-credentials
/// has `all` as complete access to the tailnet, APIs added later included. A client made with
/// fewer scopes is refused a token asked for with this one, and connect says so on the row.
pub const SCOPES: [&str; 1] = ["all"];

/// What works on the Connections page's row with no account: this machine's own Tailscale, which
/// connect asks the worker about (workers/connect/src/contracts.ts, `connecting.without`). A connect
/// from before `without` ignores both fields.
const WITHOUT_HAS: &str = "This server's own Tailscale connection";

/// What an account adds to that, in words that follow "For".
const ACCOUNT_ADDS: &str = "managing devices, access rules, DNS, keys and users";

/// `connecting` as every registration has it, with where the row stands beside it: where a client is
/// made, or why none can be given yet.
fn connecting(field: &str, value: Value) -> Value {
    json!({
        "adds": ACCOUNT_ADDS,
        "without": { "has": WITHOUT_HAS, "read": CONNECTED_ID },
        field: value,
    })
}

/// The service as connect's `ServiceDescription` has it (workers/connect/src/contracts.ts).
/// Tailscale's token endpoint takes the client's id and secret in the form body
/// (kb/1215: `curl -d "client_id=…" -d "client_secret=…" …/api/v2/oauth/token`), so `post`.
/// Its error answers carry only `{"message": …}`, no machine code, so there is no `errors`.
pub fn description() -> Value {
    json!({
        "id": "tailscale",
        "name": "Tailscale",
        "api": { "base_url": "https://api.tailscale.com" },
        "auth": {
            "type": "client_credentials",
            "token_endpoint": "https://api.tailscale.com/api/v2/oauth/token",
            "scopes": SCOPES,
            "auth_method": "post",
            "read_by": "owner",
        },
        "connecting": connecting(
            "key_from",
            json!({ "url": CREDENTIALS_PAGE, "how": CREDENTIALS_HOW }),
        ),
    })
}

/// What the row says while this engine's connect cannot read a `client_credentials` service's
/// tokens to its worker alone: no form, so nobody links an admin OAuth client that any worker
/// could then use through `connect::request`.
const NOT_YET: &str = "This engine's connect cannot yet hand a client's tokens to its own worker alone, so no Tailscale account can be added here. Until it can, set api.oauth_client_id and api.oauth_client_secret in the tailscale worker's settings.";

/// The description with no form: the row says what works, and that no account can be connected yet.
pub fn description_not_yet() -> Value {
    let mut description = description();
    description["connecting"] = connecting("not_yet", json!(NOT_YET));
    description
}

/// Where the worker's registration with connect stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Row {
    /// Not asked yet.
    #[default]
    Unknown,
    /// No connect on the engine (or it does not serve registrations).
    Absent,
    /// Connect took the description and reads the service's tokens to this worker alone.
    Registered,
    /// Connect refused the description.
    Refused,
    /// This connect cannot read a client's tokens to its worker alone: the row was registered
    /// with `connecting.not_yet`, and `auth::get_token` gives the worker nothing for it.
    NotYet,
    /// Connect took it, and its list did not say yet whether the worker reads its tokens (it
    /// lists a service only while it sees the service's worker running).
    Unconfirmed,
}

/// Whether the schema connect registers descriptions with has `read_by` on a
/// `client_credentials` auth: whether it can read such a service's tokens to its owner alone.
/// The schema is `engine::functions::info`'s `request_schema` (as iii 0.27.1 answers it).
pub fn owner_reads_offered(schema: &Value) -> bool {
    fn mentions(value: &Value, word: &str) -> bool {
        match value {
            Value::String(text) => text == word,
            Value::Array(items) => items.iter().any(|v| mentions(v, word)),
            Value::Object(map) => map.values().any(|v| mentions(v, word)),
            _ => false,
        }
    }
    match schema {
        Value::Object(map) => {
            let here = map
                .get("properties")
                .and_then(Value::as_object)
                .is_some_and(|props| {
                    props.contains_key("token_endpoint")
                        && props
                            .get("type")
                            .is_some_and(|t| mentions(t, "client_credentials"))
                        && props.contains_key("read_by")
                });
            here || map.values().any(owner_reads_offered)
        }
        Value::Array(items) => items.iter().any(owner_reads_offered),
        _ => false,
    }
}

/// What connect's list says of the Tailscale service: `None` when it does not list it.
fn listed_owner(listed: &Value) -> Option<Option<String>> {
    listed
        .get("services")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|service| service.get("id").and_then(Value::as_str) == Some("tailscale"))
        .map(|service| {
            service
                .get("read_by_owner")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
}

/// Registers `description`; a refusal's first line, shortened, is all that is kept of it.
async fn send(engine: &EngineCall, description: Value) -> Result<(), String> {
    engine(REGISTER_FN.to_string(), description)
        .await
        .map(|_| ())
        .map_err(|error| {
            error
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect()
        })
}

/// One attempt: registers the description when connect serves registrations, as a row that
/// can be connected only where connect reads the tokens to this worker alone.
pub async fn register(engine: &EngineCall) -> Row {
    match engine(
        "engine::functions::list".to_string(),
        json!({ "prefix": "connect::" }),
    )
    .await
    {
        Ok(listed) if lists_function(&listed, REGISTER_FN) => {}
        // Cannot tell, or not there: no registration is sent.
        _ => return Row::Absent,
    }
    let offered = engine(
        "engine::functions::info".to_string(),
        json!({ "function_id": REGISTER_FN }),
    )
    .await
    .is_ok_and(|info| info.get("request_schema").is_some_and(owner_reads_offered));
    let not_yet = |engine: &EngineCall| {
        let engine = engine.clone();
        async move {
            match send(&engine, description_not_yet()).await {
                Ok(()) => Row::NotYet,
                Err(reason) => {
                    tracing::debug!(connect_reason = %reason, "connect refused the Tailscale row");
                    Row::Refused
                }
            }
        }
    };
    // The row goes up with no form first, in every case: whether connect reads the tokens to
    // this worker depends on `auth` alone, which `not_yet` carries, so the form is shown only
    // once connect's own list says it does.
    let row = not_yet(engine).await;
    if !offered || row == Row::Refused {
        return row;
    }
    match engine(LIST_FN.to_string(), json!({})).await {
        Ok(listed) => match listed_owner(&listed) {
            Some(Some(owner)) if owner == crate::api::WORKER_NAME => {
                match send(engine, description()).await {
                    Ok(()) => Row::Registered,
                    Err(reason) => {
                        // The row stays as it was registered last: with no form.
                        tracing::debug!(connect_reason = %reason, "connect refused the Tailscale form");
                        Row::NotYet
                    }
                }
            }
            // Listed, and its tokens are not read to this worker: no form.
            Some(_) => Row::NotYet,
            None => Row::Unconfirmed,
        },
        Err(_) => Row::Unconfirmed,
    }
}

/// How often the worker looks again for a connect that was not there or not sure yet.
const RECHECK: Duration = Duration::from_secs(60);
/// How often it asks again a connect that refused or cannot read tokens to it yet, which may
/// be upgraded or set up differently meanwhile.
const RECHECK_REFUSED: Duration = Duration::from_secs(5 * 60);

/// Registers at start and keeps the row current: again once a minute while connect is not
/// there or not sure, every five minutes while it refuses or cannot read tokens to the worker.
/// The routes learn each outcome; a change is logged once, never the description.
pub fn spawn(engine: EngineCall, egress: Arc<Egress>) {
    tokio::spawn(async move {
        let mut said = Row::Unknown;
        loop {
            let row = register(&engine).await;
            egress.set_connect_row(row);
            if row != said {
                match row {
                    Row::Registered => tracing::info!(
                        connect_registration = "registered",
                        "Tailscale has a row on the Connections page"
                    ),
                    Row::Refused => tracing::warn!(
                        connect_registration = "refused",
                        "connect did not take the Tailscale service; the settings' OAuth client still works"
                    ),
                    Row::NotYet => tracing::warn!(
                        connect_registration = "not_yet",
                        "connect cannot read Tailscale tokens to this worker yet; its row offers no form, and the settings' OAuth client still works"
                    ),
                    Row::Absent | Row::Unknown | Row::Unconfirmed => {}
                }
                said = row;
            }
            match row {
                Row::Registered => return,
                Row::Refused | Row::NotYet => tokio::time::sleep(RECHECK_REFUSED).await,
                Row::Absent | Row::Unknown | Row::Unconfirmed => {
                    tokio::time::sleep(RECHECK).await;
                }
            }
        }
    });
}
