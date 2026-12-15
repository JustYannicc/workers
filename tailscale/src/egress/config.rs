//! Settings for egress routes: named ways out to the internet through a
//! chosen exit node, each served by a userspace `tailscaled` of its own.

use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct EgressConfig {
    /// Routes by name (lowercase letters, digits and `-`). Empty runs nothing.
    pub routes: BTreeMap<String, RouteConfig>,
    /// `tailscaled` executable name or absolute path.
    pub tailscaled_binary: String,
    /// Where each route keeps its node state. Empty: `$III_COMPOSE_DIR/data/tailscale-egress`,
    /// else `./data/tailscale-egress`.
    pub state_dir: String,
    /// Seconds between reading each route's daemon.
    pub check_seconds: u64,
    /// A page that answers with the caller's public address, fetched by `egress::verify`.
    pub check_url: String,
    /// Which route each worker's traffic leaves through, by worker name (its Compose container
    /// key). A worker started through `tailscale egress-run` reaches only the engine and its
    /// route's gates; one not listed here starts as it would without the launcher.
    pub assignments: BTreeMap<String, super::assignments::Assignment>,
    /// Workers that must never be routed, by name, each with why (one that listens on the host's
    /// loopback for others, an engine's in-process worker). An assignment for one is refused.
    pub unroutable: BTreeMap<String, String>,
    /// How long `compose::restart` of a worker whose way out changed may take, in seconds:
    /// Compose stops the worker and waits for it before starting it again.
    pub restart_timeout_seconds: u64,
}

impl Default for EgressConfig {
    fn default() -> Self {
        Self {
            routes: BTreeMap::new(),
            tailscaled_binary: "tailscaled".to_string(),
            state_dir: String::new(),
            check_seconds: 5,
            check_url: "https://api.ipify.org".to_string(),
            assignments: BTreeMap::new(),
            unroutable: BTreeMap::new(),
            restart_timeout_seconds: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OnDown {
    /// Keep the first exit node; while it is down, traffic through the route fails.
    #[default]
    FailClosed,
    /// Move to the next exit node in the list that is online, and back once an earlier one has
    /// been online for `switch_back_minutes`.
    FailOver,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct RouteConfig {
    /// Exit nodes in order of preference, by host name, MagicDNS name or Tailscale IP.
    pub exit_nodes: Vec<String>,
    /// What to do while the exit node in use is down.
    pub on_down: OnDown,
    /// With `fail-over`: how long an earlier exit node must be back before the route returns to it.
    pub switch_back_minutes: u64,
    /// Loopback port of the route's SOCKS5 proxy. Each route needs its own.
    pub socks5_port: u16,
    /// Loopback port of the route's HTTP proxy (CONNECT and plain HTTP); 0: none.
    pub http_port: u16,
    /// UDP port the route's `tailscaled` takes for WireGuard, on every interface, as any
    /// Tailscale node does; 0: one the system picks. A fixed one lets a firewall, or a check of
    /// the machine's listening ports, tell it from anything else.
    pub wireguard_port: u16,
    /// Seconds between probes that fetch `check_url` through the route, to catch an exit node
    /// that looks online but passes no traffic; 0: off. With probes on, the route is up only
    /// after a probe through its exit node has passed.
    pub probe_seconds: u64,
    /// Probes that must fail in a row before the exit node in use counts as down.
    pub probe_failures: u32,
    /// Auth key for the route's node, as `secret://NAME`; used once, when the node first joins.
    pub auth_key: String,
    /// Host name of the route's node on the tailnet. Empty: `iii-egress-<route>`.
    pub hostname: String,
    /// Addresses `egress::verify` must see. Empty: the check page must see one of the exit
    /// node's public endpoints, as the route's own node reports them.
    pub expect_addresses: Vec<String>,
    /// Loopback port of the route's fallback SOCKS5 gate, for workers assigned to it with
    /// `on_down: direct`: through the route while it is up, straight out while it is down;
    /// 0: none.
    pub direct_socks5_port: u16,
    /// Loopback port of the route's fallback HTTP proxy gate, like `direct_socks5_port`; 0: none.
    pub direct_http_port: u16,
}

impl Default for RouteConfig {
    fn default() -> Self {
        Self {
            exit_nodes: Vec::new(),
            on_down: OnDown::FailClosed,
            switch_back_minutes: 10,
            socks5_port: 0,
            http_port: 0,
            wireguard_port: 0,
            probe_seconds: 0,
            probe_failures: 2,
            auth_key: String::new(),
            hostname: String::new(),
            expect_addresses: Vec::new(),
            direct_socks5_port: 0,
            direct_http_port: 0,
        }
    }
}

impl RouteConfig {
    /// The route as its daemon and gates see it: a change of its fallback gates restarts nothing.
    pub fn daemon_view(&self) -> RouteConfig {
        RouteConfig {
            direct_socks5_port: 0,
            direct_http_port: 0,
            ..self.clone()
        }
    }
}

pub fn valid_route_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

impl EgressConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.tailscaled_binary.trim().is_empty() {
            return Err("egress.tailscaled_binary must not be empty".to_string());
        }
        if self.check_seconds == 0 {
            return Err("egress.check_seconds must be greater than zero".to_string());
        }
        if !(1..=3600).contains(&self.restart_timeout_seconds) {
            return Err("egress.restart_timeout_seconds is 1 to 3600".to_string());
        }
        if !self.check_url.is_empty() {
            let url = url::Url::parse(&self.check_url)
                .map_err(|error| format!("egress.check_url is not a URL: {error}"))?;
            let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
                && std::env::var(crate::config::LOOPBACK_ENV).is_ok_and(|v| v == "1");
            if url.scheme() != "https" && !loopback {
                return Err("egress.check_url must be https".to_string());
            }
        }
        let mut ports = std::collections::HashSet::new();
        let mut wireguard = std::collections::HashSet::new();
        for (name, route) in &self.routes {
            let at = format!("egress.routes.{name}");
            if !valid_route_name(name) {
                return Err(format!(
                    "{at}: a route name is lowercase letters, digits and `-`"
                ));
            }
            if route.exit_nodes.is_empty() || route.exit_nodes.iter().any(|n| n.trim().is_empty()) {
                return Err(format!("{at}.exit_nodes must name at least one exit node"));
            }
            if route.socks5_port == 0 {
                return Err(format!("{at}.socks5_port must be set"));
            }
            if !ports.insert(route.socks5_port) {
                return Err(format!("{at}.socks5_port is used by another route"));
            }
            if route.wireguard_port != 0 && !wireguard.insert(route.wireguard_port) {
                return Err(format!("{at}.wireguard_port is used by another route"));
            }
            if route.http_port != 0 && !ports.insert(route.http_port) {
                return Err(format!("{at}.http_port is used by another port of a route"));
            }
            for (field, port) in [
                ("direct_socks5_port", route.direct_socks5_port),
                ("direct_http_port", route.direct_http_port),
            ] {
                if port != 0 && !ports.insert(port) {
                    return Err(format!("{at}.{field} is used by another port of a route"));
                }
            }
            if route.probe_failures == 0 {
                return Err(format!("{at}.probe_failures must be at least 1"));
            }
            if route.probe_seconds > 0 && self.check_url.is_empty() {
                return Err(format!("{at}.probe_seconds needs egress.check_url"));
            }
            if !route.auth_key.is_empty()
                && crate::api::secrets::reference(&route.auth_key).is_none()
            {
                return Err(format!(
                    "{at}.auth_key must be a reference (secret://NAME or env://NAME), never the key"
                ));
            }
            if !route.hostname.is_empty() && !valid_hostname(&route.hostname) {
                return Err(format!("{at}.hostname must be a DNS label"));
            }
        }
        super::assignments::validate(self)
    }

    pub fn state_root(&self) -> PathBuf {
        if !self.state_dir.trim().is_empty() {
            return PathBuf::from(self.state_dir.trim());
        }
        match std::env::var("III_COMPOSE_DIR") {
            Ok(dir) if !dir.trim().is_empty() => PathBuf::from(dir).join("data/tailscale-egress"),
            _ => PathBuf::from("data/tailscale-egress"),
        }
    }
}

fn valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_routes_cannot_share_a_wireguard_port() {
        let route = |socks5_port| RouteConfig {
            exit_nodes: vec!["home".into()],
            socks5_port,
            wireguard_port: 41642,
            ..RouteConfig::default()
        };
        let mut config = EgressConfig::default();
        config.routes.insert("a".into(), route(1055));
        config.routes.insert("b".into(), route(1057));
        assert!(config.validate().unwrap_err().contains("wireguard_port"));
    }

    fn route(port: u16) -> RouteConfig {
        RouteConfig {
            exit_nodes: vec!["home".into()],
            socks5_port: port,
            ..RouteConfig::default()
        }
    }

    #[test]
    fn routes_are_checked() {
        let mut config = EgressConfig::default();
        config.routes.insert("home".into(), route(1055));
        config.validate().unwrap();

        config.routes.insert("Bad Name".into(), route(1056));
        assert!(config.validate().is_err());
        config.routes.remove("Bad Name");

        config.routes.insert("other".into(), route(1055));
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("used by another route")
        );
        config.routes.remove("other");

        config.routes.get_mut("home").unwrap().auth_key = "tskey-auth-x".into();
        assert!(config.validate().unwrap_err().contains("never the key"));
        config.routes.get_mut("home").unwrap().auth_key = "secret://HOME_EGRESS_KEY".into();
        config.validate().unwrap();

        config.routes.get_mut("home").unwrap().exit_nodes.clear();
        assert!(config.validate().is_err());
    }

    #[test]
    fn on_down_is_kebab_case() {
        let route: RouteConfig =
            serde_json::from_value(serde_json::json!({"on_down": "fail-over"})).unwrap();
        assert_eq!(route.on_down, OnDown::FailOver);
    }

    #[test]
    fn fallback_ports_restart_nothing() {
        let mut changed = route(1055);
        changed.direct_socks5_port = 1060;
        assert_eq!(changed.daemon_view(), route(1055).daemon_view());
    }
}
