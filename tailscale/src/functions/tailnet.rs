//! Tailnet-wide administration through the admin API: DNS
//! (`tailscale::dns::config::*`; `dns::status` is this node's view), users
//! (`tailscale::users::*`) and tailnet settings (`tailscale::tailnet::settings::*`).

use std::collections::BTreeMap;
use std::sync::Arc;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::devices::strings;
use super::{FunctionSpec, register_api_fn, spec};
use crate::api::{Api, Request, segment, this_node};

pub const DNS_GET_ID: &str = "tailscale::dns::config::get";
pub const DNS_SET_ID: &str = "tailscale::dns::config::set";
pub const USERS_LIST_ID: &str = "tailscale::users::list";
pub const USERS_GET_ID: &str = "tailscale::users::get";
pub const USERS_APPROVE_ID: &str = "tailscale::users::approve";
pub const USERS_SUSPEND_ID: &str = "tailscale::users::suspend";
pub const USERS_RESTORE_ID: &str = "tailscale::users::restore";
pub const USERS_DELETE_ID: &str = "tailscale::users::delete";
pub const USERS_ROLE_SET_ID: &str = "tailscale::users::role::set";
pub const SETTINGS_GET_ID: &str = "tailscale::tailnet::settings::get";
pub const SETTINGS_SET_ID: &str = "tailscale::tailnet::settings::set";

const DNS_GET_DESC: &str = "The tailnet's DNS configuration from the admin API: global nameservers, split DNS, search paths, MagicDNS and whether it overrides local DNS.";
const DNS_SET_DESC: &str = "Replace the tailnet's whole DNS configuration; every field is required, so start from dns::config::get. Wrong nameservers break name resolution on every device; turning MagicDNS off breaks every device name and Serve link.";
const USERS_LIST_DESC: &str =
    "List the tailnet's users: login, name, role, status, devices and when last seen.";
const USERS_GET_DESC: &str = "One user of the tailnet by id.";
const USERS_APPROVE_DESC: &str = "Approve a user waiting to join the tailnet.";
const USERS_SUSPEND_DESC: &str = "Suspend a user: their devices lose access until restored.";
const USERS_RESTORE_DESC: &str = "Restore a suspended user.";
const USERS_DELETE_DESC: &str = "Delete a user and remove their devices from the tailnet.";
const USERS_ROLE_SET_DESC: &str =
    "Change a user's role (owner, admin, network-admin, it-admin, billing-admin, auditor, member).";
const SETTINGS_GET_DESC: &str = "The tailnet's settings: device and user approval, key duration, auto-updates, HTTPS, flow logging, regional routing.";
const SETTINGS_SET_DESC: &str = "Change the tailnet settings given; others stay. Turning device approval on holds every new device until approved; a short key duration signs devices out sooner.";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Nameserver {
    /// Resolver address (IP, or a DoH URL).
    pub address: String,
    /// Also used while an exit node is in use.
    #[serde(default)]
    pub use_with_exit_node: bool,
}

/// The whole DNS configuration. Every field is required: `dns::config::set` replaces
/// all of it, so a field left out would turn MagicDNS off or drop split DNS.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DnsConfig {
    /// Global nameservers.
    pub nameservers: Vec<Nameserver>,
    /// Split DNS: domain -> nameservers for it.
    pub split_dns: BTreeMap<String, Vec<Nameserver>>,
    /// Search domains.
    pub search_paths: Vec<String>,
    /// MagicDNS on.
    pub magic_dns: bool,
    /// Devices use the global nameservers instead of their local DNS.
    pub override_local_dns: bool,
}

fn nameservers(value: &Value) -> Vec<Nameserver> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| Nameserver {
            address: n
                .get("address")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            use_with_exit_node: n
                .get("useWithExitNode")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
        .collect()
}

fn nameservers_api(list: &[Nameserver]) -> Value {
    Value::Array(
        list.iter()
            .map(|n| json!({ "address": n.address, "useWithExitNode": n.use_with_exit_node }))
            .collect(),
    )
}

impl DnsConfig {
    fn from_api(value: &Value) -> Self {
        let split_dns = value
            .get("splitDNS")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(domain, list)| (domain.clone(), nameservers(list)))
            .collect();
        let preference = |field: &str| {
            value
                .pointer(&format!("/preferences/{field}"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            nameservers: nameservers(value.get("nameservers").unwrap_or(&Value::Null)),
            split_dns,
            search_paths: strings(value, "searchPaths"),
            magic_dns: preference("magicDNS"),
            override_local_dns: preference("overrideLocalDNS"),
        }
    }

    fn to_api(&self) -> Value {
        let split: Map<String, Value> = self
            .split_dns
            .iter()
            .map(|(domain, list)| (domain.clone(), nameservers_api(list)))
            .collect();
        json!({
            "nameservers": nameservers_api(&self.nameservers),
            "splitDNS": split,
            "searchPaths": self.search_paths,
            "preferences": { "magicDNS": self.magic_dns, "overrideLocalDNS": self.override_local_dns },
        })
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct EmptyInput {}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DnsSetInput {
    /// The whole new configuration.
    pub config: DnsConfig,
}

#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct User {
    /// User id; pass it as `user` to the other functions.
    pub id: String,
    /// Login name.
    pub login_name: String,
    /// Display name.
    pub display_name: String,
    /// `owner`, `admin`, `network-admin`, `it-admin`, `billing-admin`, `auditor` or `member`.
    pub role: String,
    /// `active`, `idle`, `suspended`, `needs-approval` or `over-billing-limit`.
    pub status: String,
    /// `member` or `shared`.
    pub kind: String,
    /// Devices the user owns.
    pub device_count: u64,
    /// Whether any of their devices is connected now.
    pub currently_connected: bool,
    /// When last seen (RFC 3339).
    pub last_seen: Option<String>,
    /// When they joined (RFC 3339).
    pub created: Option<String>,
}

impl User {
    fn from_api(value: &Value) -> Self {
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
        Self {
            id: text("id"),
            login_name: text("loginName"),
            display_name: text("displayName"),
            role: text("role"),
            status: text("status"),
            kind: text("type"),
            device_count: value
                .get("deviceCount")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            currently_connected: value
                .get("currentlyConnected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            last_seen: opt("lastSeen"),
            created: opt("created"),
        }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct UsersListInput {
    /// `member`, `shared` or `all` (default: the API's, members).
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    /// Only users with this role, or `all`.
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UsersListOutput {
    /// Users of the tailnet.
    pub users: Vec<User>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UserInput {
    /// User id from users::list.
    pub user: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RoleInput {
    /// User id from users::list.
    pub user: String,
    /// New role.
    pub role: String,
}

const ROLES: &[&str] = &[
    "owner",
    "admin",
    "network-admin",
    "it-admin",
    "billing-admin",
    "auditor",
    "member",
];

/// Tailnet settings; in `settings::set`, only fields given change.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct TailnetSettings {
    /// New devices wait for an admin's approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices_approval_on: Option<bool>,
    /// Clients update themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices_auto_updates_on: Option<bool>,
    /// Days until a device's key expires (1–180).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices_key_duration_days: Option<u64>,
    /// New users wait for an admin's approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users_approval_on: Option<bool>,
    /// Who may join other tailnets: `none`, `admin` or `member`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users_role_allowed_to_join_external_tailnets: Option<String>,
    /// Network flow logs are recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_flow_logging_on: Option<bool>,
    /// Regional routing for subnet routers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regional_routing_on: Option<bool>,
    /// Device posture identity collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posture_identity_collection_on: Option<bool>,
    /// HTTPS certificates for MagicDNS names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub https_enabled: Option<bool>,
    /// The policy is managed outside the admin console (GitOps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acls_externally_managed_on: Option<bool>,
}

/// (our field, the API's field)
const SETTINGS_FIELDS: &[(&str, &str)] = &[
    ("devices_approval_on", "devicesApprovalOn"),
    ("devices_auto_updates_on", "devicesAutoUpdatesOn"),
    ("devices_key_duration_days", "devicesKeyDurationDays"),
    ("users_approval_on", "usersApprovalOn"),
    (
        "users_role_allowed_to_join_external_tailnets",
        "usersRoleAllowedToJoinExternalTailnets",
    ),
    ("network_flow_logging_on", "networkFlowLoggingOn"),
    ("regional_routing_on", "regionalRoutingOn"),
    (
        "posture_identity_collection_on",
        "postureIdentityCollectionOn",
    ),
    ("https_enabled", "httpsEnabled"),
    ("acls_externally_managed_on", "aclsExternallyManagedOn"),
];

fn rename(value: &Value, from_api: bool) -> Value {
    let mut out = Map::new();
    for (ours, theirs) in SETTINGS_FIELDS {
        let (from, to) = if from_api {
            (theirs, ours)
        } else {
            (ours, theirs)
        };
        if let Some(field) = value.get(*from).filter(|v| !v.is_null()) {
            out.insert((*to).to_string(), field.clone());
        }
    }
    Value::Object(out)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SettingsSetInput {
    /// The settings to change.
    pub settings: TailnetSettings,
}

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<EmptyInput, DnsConfig>(DNS_GET_ID, DNS_GET_DESC),
        spec::<DnsSetInput, DnsConfig>(DNS_SET_ID, DNS_SET_DESC),
        spec::<UsersListInput, UsersListOutput>(USERS_LIST_ID, USERS_LIST_DESC),
        spec::<UserInput, User>(USERS_GET_ID, USERS_GET_DESC),
        spec::<UserInput, User>(USERS_APPROVE_ID, USERS_APPROVE_DESC),
        spec::<UserInput, User>(USERS_SUSPEND_ID, USERS_SUSPEND_DESC),
        spec::<UserInput, User>(USERS_RESTORE_ID, USERS_RESTORE_DESC),
        spec::<UserInput, UserDeleteOutput>(USERS_DELETE_ID, USERS_DELETE_DESC),
        spec::<RoleInput, User>(USERS_ROLE_SET_ID, USERS_ROLE_SET_DESC),
        spec::<EmptyInput, TailnetSettings>(SETTINGS_GET_ID, SETTINGS_GET_DESC),
        spec::<SettingsSetInput, TailnetSettings>(SETTINGS_SET_ID, SETTINGS_SET_DESC),
    ]
}

/// The answer of users::delete.
#[derive(Debug, Serialize, JsonSchema)]
pub struct UserDeleteOutput {
    /// User id that was deleted.
    pub user: String,
    /// Always true when the call succeeds.
    pub deleted: bool,
}

pub fn register(iii: &IIIClient, api: &Arc<Api>) {
    register_api_fn!(iii, api, DNS_GET_ID, DNS_GET_DESC, EmptyInput, dns_get);
    register_api_fn!(iii, api, DNS_SET_ID, DNS_SET_DESC, DnsSetInput, dns_set);
    register_api_fn!(
        iii,
        api,
        USERS_LIST_ID,
        USERS_LIST_DESC,
        UsersListInput,
        users_list
    );
    register_api_fn!(iii, api, USERS_GET_ID, USERS_GET_DESC, UserInput, users_get);
    register_api_fn!(
        iii,
        api,
        USERS_APPROVE_ID,
        USERS_APPROVE_DESC,
        UserInput,
        users_approve
    );
    register_api_fn!(
        iii,
        api,
        USERS_SUSPEND_ID,
        USERS_SUSPEND_DESC,
        UserInput,
        users_suspend
    );
    register_api_fn!(
        iii,
        api,
        USERS_RESTORE_ID,
        USERS_RESTORE_DESC,
        UserInput,
        users_restore
    );
    register_api_fn!(
        iii,
        api,
        USERS_DELETE_ID,
        USERS_DELETE_DESC,
        UserInput,
        users_delete
    );
    register_api_fn!(
        iii,
        api,
        USERS_ROLE_SET_ID,
        USERS_ROLE_SET_DESC,
        RoleInput,
        users_role_set
    );
    register_api_fn!(
        iii,
        api,
        SETTINGS_GET_ID,
        SETTINGS_GET_DESC,
        EmptyInput,
        settings_get
    );
    register_api_fn!(
        iii,
        api,
        SETTINGS_SET_ID,
        SETTINGS_SET_DESC,
        SettingsSetInput,
        settings_set
    );
}

pub async fn dns_get(api: &Api, _: EmptyInput) -> Result<DnsConfig, String> {
    let response = api
        .send(Request::get(api.tailnet_path("/dns/configuration")))
        .await?;
    Ok(DnsConfig::from_api(&response.body))
}

pub async fn dns_set(api: &Api, input: DnsSetInput) -> Result<DnsConfig, String> {
    this_node::allow_tailnet_change(
        api,
        this_node::TailnetChange {
            magic_dns_off: !input.config.magic_dns,
            ..Default::default()
        },
    )?;
    let path = api.tailnet_path("/dns/configuration");
    api.send(Request::post(path, input.config.to_api())).await?;
    dns_get(api, EmptyInput {}).await
}

pub async fn users_list(api: &Api, input: UsersListInput) -> Result<UsersListOutput, String> {
    let mut request = Request::get(api.tailnet_path("/users"));
    if let Some(kind) = input.kind {
        request = request.query("type", kind);
    }
    if let Some(role) = input.role {
        request = request.query("role", role);
    }
    let response = api.send(request).await?;
    let users = response
        .body
        .get("users")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(User::from_api)
        .collect();
    Ok(UsersListOutput { users })
}

fn user_path(user: &str, rest: &str) -> Result<String, String> {
    Ok(format!("/users/{}{rest}", segment("user", user)?))
}

pub async fn users_get(api: &Api, input: UserInput) -> Result<User, String> {
    let response = api.send(Request::get(user_path(&input.user, "")?)).await?;
    Ok(User::from_api(&response.body))
}

async fn user_action(api: &Api, user: &str, action: &str, body: Value) -> Result<User, String> {
    api.send(Request::post(user_path(user, action)?, body))
        .await?;
    users_get(
        api,
        UserInput {
            user: user.to_string(),
        },
    )
    .await
}

pub async fn users_approve(api: &Api, input: UserInput) -> Result<User, String> {
    user_action(api, &input.user, "/approve", json!({})).await
}

pub async fn users_suspend(api: &Api, input: UserInput) -> Result<User, String> {
    this_node::allow_user(api, &input.user).await?;
    user_action(api, &input.user, "/suspend", json!({})).await
}

pub async fn users_restore(api: &Api, input: UserInput) -> Result<User, String> {
    user_action(api, &input.user, "/restore", json!({})).await
}

pub async fn users_delete(api: &Api, input: UserInput) -> Result<UserDeleteOutput, String> {
    this_node::allow_user(api, &input.user).await?;
    api.send(Request::post(user_path(&input.user, "/delete")?, json!({})))
        .await?;
    Ok(UserDeleteOutput {
        user: input.user,
        deleted: true,
    })
}

pub async fn users_role_set(api: &Api, input: RoleInput) -> Result<User, String> {
    if !ROLES.contains(&input.role.as_str()) {
        return Err(format!(
            "invalid_request: `{}` is not a role ({})",
            input.role,
            ROLES.join(", ")
        ));
    }
    user_action(api, &input.user, "/role", json!({ "role": input.role })).await
}

pub async fn settings_get(api: &Api, _: EmptyInput) -> Result<TailnetSettings, String> {
    let response = api
        .send(Request::get(api.tailnet_path("/settings")))
        .await?;
    serde_json::from_value(rename(&response.body, true))
        .map_err(|error| format!("api_error: unexpected settings answer: {error}"))
}

pub async fn settings_set(api: &Api, input: SettingsSetInput) -> Result<TailnetSettings, String> {
    this_node::allow_tailnet_change(
        api,
        this_node::TailnetChange {
            https_off: input.settings.https_enabled == Some(false),
            ..Default::default()
        },
    )?;
    let body = rename(
        &serde_json::to_value(&input.settings).expect("settings serialize"),
        false,
    );
    if body.as_object().is_none_or(Map::is_empty) {
        return Err("invalid_request: give at least one setting to change".to_string());
    }
    let request = Request::new(reqwest::Method::PATCH, api.tailnet_path("/settings")).json(body);
    api.send(request).await?;
    settings_get(api, EmptyInput {}).await
}
