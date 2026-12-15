//! `tailscale::egress::routes::*`: the egress routes as a person manages them in iii.
//!
//! A route is a setting of this worker (`egress.routes`), changed while it runs: `set` creates
//! or changes one, `remove` takes one out, and `list` shows every route with its state, for a
//! choice on a page or a row. The worker writes its own settings entry through `configuration`,
//! and picks up the change as it picks up any other. A route's auth key is handed over once, in
//! `set`, and goes straight into the `secrets` worker as `TAILSCALE_EGRESS_<ROUTE>_AUTH_KEY`,
//! readable by this worker only: no file, no environment variable, never in an answer.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::assignments::retired::Role;
use super::config::{OnDown, RouteConfig};
use super::{Egress, RouteState};
use crate::configuration::config_id;

pub const LIST_ID: &str = "tailscale::egress::routes::list";
pub const SET_ID: &str = "tailscale::egress::routes::set";
pub const REMOVE_ID: &str = "tailscale::egress::routes::remove";

pub const LIST_DESC: &str = "Every egress route this worker has, with its exit nodes, its proxy on loopback, whether it has its auth key, and its state (up, why not, the exit node in use). For choosing a route to send a site's traffic through.";
pub const SET_DESC: &str = "Create or change an egress route: a userspace node of its own that sends traffic out through the exit nodes you name, in order, failing closed by default. `auth_key` (a tailnet auth key, `tskey-auth-…`, tagged for egress) is needed once, for the node to join: it is stored in the secrets worker for this worker only and never returned. Ports left out are picked. The route starts within a pass once it has its key.";
pub const REMOVE_DESC: &str = "Take an egress route out: its node stops and its proxy closes. `forget_key` also deletes the route's stored auth key. Refused while a worker is assigned to it.";

/// The first loopback port a route's proxies are given, and the first WireGuard port.
pub(super) const FIRST_PROXY_PORT: u16 = 1055;
const FIRST_WIREGUARD_PORT: u16 = 41642;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListOutput {
    /// Every route, in name order.
    pub routes: Vec<RouteSummary>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RouteSummary {
    /// Route name.
    pub route: String,
    /// Exit nodes in order of preference.
    pub exit_nodes: Vec<String>,
    /// What the route does while its exit node is down.
    pub on_down: OnDown,
    /// The route's SOCKS5 proxy on loopback (`socks5h`).
    pub proxy: String,
    /// The route's HTTP proxy on loopback, when it has one.
    pub http_proxy: Option<String>,
    /// The UDP port its node takes for WireGuard; 0: one the system picks.
    pub wireguard_port: u16,
    /// Its auth key is stored (`auth_key` names a secret).
    pub has_key: bool,
    /// Its node has joined the tailnet (it keeps its identity, the key is not needed again).
    pub joined: bool,
    /// The route's state; none until the worker has read it once.
    pub state: Option<RouteState>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetInput {
    /// Route name: lowercase letters, digits and `-`, starting with a letter.
    pub route: String,
    /// Exit nodes in order of preference, by host name, MagicDNS name or Tailscale IP.
    pub exit_nodes: Vec<String>,
    /// `fail-closed` (default) or `fail-over`.
    #[serde(default)]
    pub on_down: Option<OnDown>,
    /// Loopback port of its SOCKS5 proxy; left out: the route's own, else one picked.
    #[serde(default)]
    pub socks5_port: Option<u16>,
    /// Loopback port of its HTTP proxy; 0: none; left out: the route's own.
    #[serde(default)]
    pub http_port: Option<u16>,
    /// UDP port for WireGuard; left out: the route's own, else one picked.
    #[serde(default)]
    pub wireguard_port: Option<u16>,
    /// Host name of its node; left out: the route's own (empty: `iii-egress-<route>`).
    #[serde(default)]
    pub hostname: Option<String>,
    /// The node's auth key (`tskey-auth-…`), once; left out: the key the route has.
    #[serde(default)]
    pub auth_key: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveInput {
    /// Route name.
    pub route: String,
    /// Also delete the route's stored auth key.
    #[serde(default)]
    pub forget_key: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RemoveOutput {
    /// Route name.
    pub route: String,
    /// The route is out of the worker's settings.
    pub removed: bool,
    /// Its stored auth key was deleted too.
    pub key_forgotten: bool,
}

/// The secret a route's auth key is kept under.
pub fn key_secret(route: &str) -> String {
    format!(
        "TAILSCALE_EGRESS_{}_AUTH_KEY",
        route.to_ascii_uppercase().replace('-', "_")
    )
}

fn valid_route_name(route: &str) -> bool {
    let mut chars = route.chars();
    matches!(chars.next(), Some('a'..='z'))
        && route.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn summary(egress: &Egress, name: &str, route: &RouteConfig) -> RouteSummary {
    let settings = egress.settings();
    RouteSummary {
        route: name.to_string(),
        exit_nodes: route.exit_nodes.clone(),
        on_down: route.on_down,
        proxy: format!("socks5h://127.0.0.1:{}", route.socks5_port),
        http_proxy: (route.http_port != 0).then(|| format!("http://127.0.0.1:{}", route.http_port)),
        wireguard_port: route.wireguard_port,
        has_key: route.auth_key.starts_with("secret://"),
        joined: settings
            .egress
            .state_root()
            .join(name)
            .join("tailscaled.state")
            .exists(),
        state: egress.state(name),
    }
}

pub fn list(egress: &Egress, _: ListInput) -> ListOutput {
    let settings = egress.settings();
    ListOutput {
        routes: settings
            .egress
            .routes
            .iter()
            .map(|(name, route)| summary(egress, name, route))
            .collect(),
    }
}

/// Every loopback port a route's gates take; 0 for one it does not have.
pub(super) fn proxy_ports_of(route: &RouteConfig) -> [u16; 4] {
    [
        route.socks5_port,
        route.http_port,
        route.direct_socks5_port,
        route.direct_http_port,
    ]
}

/// The first port from `first` up that `taken` does not hold. Callers put in `taken` every port
/// a route holds and [`Egress::reserved_ports`] for the route and gate being given one: those the
/// assignments file names for another route or gate, those retired from one and still kept,
/// and those a running launcher relays to for another.
pub(super) fn free_from(first: u16, taken: &HashSet<u16>) -> u16 {
    (first..=u16::MAX)
        .find(|p| !taken.contains(p))
        .unwrap_or(first)
}

/// The worker's own settings entry as the configuration worker holds it.
pub(super) async fn stored(egress: &Egress) -> Result<Value, String> {
    let answer = (egress.engine())(
        "configuration::get".to_string(),
        json!({ "id": config_id() }),
    )
    .await
    .map_err(|e| format!("unavailable: this worker's settings could not be read: {e}"))?;
    Ok(answer
        .get("value")
        .cloned()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({})))
}

pub(super) async fn store_settings(egress: &Egress, value: Value) -> Result<(), String> {
    (egress.engine())(
        "configuration::set".to_string(),
        json!({ "id": config_id(), "value": value }),
    )
    .await
    .map(|_| ())
    .map_err(|e| format!("unavailable: this worker's settings could not be saved: {e}"))
}

pub async fn set(egress: &Egress, input: SetInput) -> Result<RouteSummary, String> {
    let name = input.route.trim().to_string();
    if !valid_route_name(&name) {
        return Err(format!(
            "invalid_request: `{name}` is not a route name (lowercase letters, digits and `-`, starting with a letter, 32 at most)"
        ));
    }
    let exit_nodes: Vec<String> = input
        .exit_nodes
        .iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    if exit_nodes.is_empty() {
        return Err("invalid_request: name at least one exit node".to_string());
    }
    if let Some(key) = &input.auth_key
        && (!key.trim().starts_with("tskey-") || key.trim().contains(char::is_whitespace))
    {
        return Err(
            "invalid_request: auth_key is a tailnet auth key (`tskey-auth-…`); nothing was changed"
                .to_string(),
        );
    }
    let settings = egress.settings();
    // A change of a route assigned workers use changes their way out.
    if settings
        .egress
        .assignments
        .values()
        .any(|a| a.route == name)
    {
        super::assignments::refuse_routed_caller(&settings.egress)?;
    }
    let mut route = settings
        .egress
        .routes
        .get(&name)
        .cloned()
        .unwrap_or_default();
    let others = settings.egress.routes.iter().filter(|(n, _)| **n != name);
    let mut proxy_ports = HashSet::new();
    let mut wireguard_ports = HashSet::new();
    for (_, other) in others {
        proxy_ports.extend(proxy_ports_of(other));
        wireguard_ports.insert(other.wireguard_port);
    }
    proxy_ports.insert(route.direct_socks5_port);
    proxy_ports.insert(route.direct_http_port);
    // A port the route does not have yet, asked for or picked, must not be one a launcher may
    // still relay to for another route or gate ([`Egress::reserved_ports`]); a port it keeps is
    // not looked up, so a change of anything else never waits on that.
    let unavailable = |error: String| format!("unavailable: {error}; nothing was changed");
    for (role, asked, current) in [
        (Role::Socks5, input.socks5_port, route.socks5_port),
        (Role::Http, input.http_port, route.http_port),
    ] {
        let Some(port) = asked.filter(|p| *p != 0 && *p != current) else {
            continue;
        };
        if egress
            .reserved_ports(&name, role)
            .map_err(unavailable)?
            .contains(&port)
        {
            return Err(format!(
                "invalid_request: {} {port} belongs to another route or gate, or did until recently and a worker started from then may still use it; pick another; nothing was changed",
                role.field()
            ));
        }
    }
    route.exit_nodes = exit_nodes;
    if let Some(on_down) = input.on_down {
        route.on_down = on_down;
    }
    if let Some(port) = input.http_port {
        route.http_port = port;
    }
    proxy_ports.insert(route.http_port);
    route.socks5_port = match input.socks5_port {
        Some(port) => port,
        None if route.socks5_port != 0 => route.socks5_port,
        None => {
            proxy_ports.extend(
                egress
                    .reserved_ports(&name, Role::Socks5)
                    .map_err(unavailable)?,
            );
            free_from(FIRST_PROXY_PORT, &proxy_ports)
        }
    };
    route.wireguard_port = match input.wireguard_port {
        Some(port) => port,
        None if route.wireguard_port != 0 => route.wireguard_port,
        None => free_from(FIRST_WIREGUARD_PORT, &wireguard_ports),
    };
    if let Some(hostname) = input.hostname {
        route.hostname = hostname.trim().to_string();
    }
    // Checked as a whole before anything is stored: no key goes in for a route that would not.
    let mut next = settings.clone();
    next.egress.routes.insert(name.clone(), route.clone());
    // Nor a change that leaves a worker assigned to the route with a way out it cannot follow.
    if let Some((worker, reason)) = super::assignments::problems(&next.egress)
        .into_iter()
        .find(|(worker, _)| next.egress.assignments[worker].route == name)
    {
        return Err(format!(
            "invalid_request: {reason}; change or remove {worker}'s assignment first; nothing was changed"
        ));
    }
    if let Some(key) = &input.auth_key {
        route.auth_key = format!("secret://{}", key_secret(&name));
        next.egress.routes.insert(name.clone(), route.clone());
        next.validate()?;
        (egress.engine())(
            "secrets::set".to_string(),
            json!({
                "name": key_secret(&name),
                "value": key.trim(),
                "consumers": [crate::api::WORKER_NAME],
                "description": format!("Auth key of the tailscale worker's egress route `{name}`"),
            }),
        )
        .await
        .map_err(|e| {
            format!(
                "secret_unavailable: the route's key could not be stored ({}); nothing was changed",
                crate::api::secrets::scrub(&e)
            )
        })?;
    } else {
        next.validate()?;
    }
    let mut value = stored(egress).await?;
    value["egress"]["routes"][&name] = serde_json::to_value(&route).expect("a route serializes");
    store_settings(egress, value).await?;
    Ok(summary(egress, &name, &route))
}

pub async fn remove(egress: &Egress, input: RemoveInput) -> Result<RemoveOutput, String> {
    let name = input.route.trim().to_string();
    let settings = egress.settings();
    let Some(route) = settings.egress.routes.get(&name).cloned() else {
        return Err(format!("unknown_route: no egress route `{name}`"));
    };
    let users: Vec<&str> = settings
        .egress
        .assignments
        .iter()
        .filter(|(_, a)| a.route == name)
        .map(|(worker, _)| worker.as_str())
        .collect();
    if !users.is_empty() {
        return Err(format!(
            "route_in_use: egress route `{name}` is used by {}; remove their assignments first (tailscale::egress::assignments::remove)",
            users.join(", ")
        ));
    }
    let mut value = stored(egress).await?;
    if let Some(routes) = value["egress"]["routes"].as_object_mut() {
        routes.remove(&name);
    }
    store_settings(egress, value).await?;
    let mut key_forgotten = false;
    if input.forget_key && route.auth_key == format!("secret://{}", key_secret(&name)) {
        (egress.engine())(
            "secrets::delete".to_string(),
            json!({ "name": key_secret(&name) }),
        )
        .await
        .map_err(|e| {
            format!("secret_unavailable: the route is out, but its key was not deleted: {e}")
        })?;
        key_forgotten = true;
    }
    Ok(RemoveOutput {
        route: name,
        removed: true,
        key_forgotten,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_names_and_their_secrets() {
        assert!(valid_route_name("home"));
        assert!(valid_route_name("zurich-2"));
        assert!(!valid_route_name("Home"));
        assert!(!valid_route_name("2home"));
        assert!(!valid_route_name("a/b"));
        assert_eq!(key_secret("zurich-2"), "TAILSCALE_EGRESS_ZURICH_2_AUTH_KEY");
    }

    #[test]
    fn ports_are_picked_past_those_taken() {
        let taken: HashSet<u16> = [1055, 1056, 0].into_iter().collect();
        assert_eq!(free_from(1055, &taken), 1057);
        assert_eq!(free_from(41642, &HashSet::new()), 41642);
    }
}
