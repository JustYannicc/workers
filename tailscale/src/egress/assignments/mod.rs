//! Which egress route each worker's traffic leaves through (`egress.assignments`), and the
//! workers that must never be routed (`egress.unroutable`).
//!
//! The worker writes what the launcher needs into a file of its own ([`file`]) whenever its
//! settings load or change, restarts each worker whose way out changed ([`sync`]), and serves
//! `tailscale::egress::assignments::*` ([`functions`]). The launcher, `tailscale egress-run`,
//! reads that file when Compose starts a worker.

pub mod file;
pub mod functions;
pub mod sync;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::config::EgressConfig;

/// Where a worker's traffic leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Assignment {
    /// The egress route, by name.
    pub route: String,
    /// What the worker's traffic does while the route is down.
    #[serde(default)]
    pub on_down: WhenDown,
}

/// What an assigned worker's traffic does while its route is down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum WhenDown {
    /// It fails: nothing leaves.
    #[default]
    Fail,
    /// It leaves straight from this host, through the route's fallback gates.
    Direct,
}

/// A worker name as Compose keys a container: letters, digits, `.`, `_` and `-`.
pub fn valid_worker_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The names this worker runs under, which serve the routes and so are never routed.
pub fn own_names() -> Vec<String> {
    let mut names = vec![crate::api::WORKER_NAME.to_string()];
    if let Ok(name) = std::env::var("III_WORKER_NAME")
        && !name.trim().is_empty()
        && !names.contains(&name)
    {
        names.push(name.trim().to_string());
    }
    names
}

/// Checks `egress.assignments` and `egress.unroutable` against the routes.
pub fn validate(config: &EgressConfig) -> Result<(), String> {
    for worker in config.unroutable.keys() {
        if !valid_worker_name(worker) {
            return Err(format!(
                "egress.unroutable: `{worker}` is not a worker name"
            ));
        }
    }
    let own = own_names();
    for (worker, assignment) in &config.assignments {
        let at = format!("egress.assignments.{worker}");
        if !valid_worker_name(worker) {
            return Err(format!("{at}: `{worker}` is not a worker name"));
        }
        if own.contains(worker) {
            return Err(format!(
                "{at}: `{worker}` is this worker, which serves the routes; it cannot be routed through one"
            ));
        }
        if let Some(reason) = config.unroutable.get(worker) {
            return Err(format!(
                "{at}: `{worker}` is listed in egress.unroutable ({reason}); it cannot be routed"
            ));
        }
        let Some(route) = config.routes.get(&assignment.route) else {
            return Err(format!(
                "{at}: egress route `{}` does not exist",
                assignment.route
            ));
        };
        if route.http_port == 0 {
            return Err(format!(
                "{at}: egress route `{}` has no http_port; a routed worker needs one, since most runtimes take only an HTTP proxy",
                assignment.route
            ));
        }
        if assignment.on_down == WhenDown::Direct
            && (route.direct_socks5_port == 0 || route.direct_http_port == 0)
        {
            return Err(format!(
                "{at}: on_down `direct` needs egress.routes.{}.direct_socks5_port and direct_http_port",
                assignment.route
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::config::RouteConfig;

    fn route(port: u16) -> RouteConfig {
        RouteConfig {
            exit_nodes: vec!["home".into()],
            socks5_port: port,
            ..RouteConfig::default()
        }
    }

    #[test]
    fn assignments_are_checked() {
        let assign = |route: &str, on_down| Assignment {
            route: route.into(),
            on_down,
        };
        let mut config = EgressConfig::default();
        config.routes.insert("home".into(), route(1055));
        config
            .assignments
            .insert("scraper".into(), assign("home", WhenDown::Fail));
        assert!(config.validate().unwrap_err().contains("no http_port"));
        config.routes.get_mut("home").unwrap().http_port = 1056;
        config.validate().unwrap();

        config
            .assignments
            .insert("scraper".into(), assign("away", WhenDown::Fail));
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("egress route `away` does not exist")
        );

        config
            .assignments
            .insert("scraper".into(), assign("home", WhenDown::Direct));
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("direct_socks5_port")
        );
        let home = config.routes.get_mut("home").unwrap();
        home.direct_socks5_port = 1057;
        home.direct_http_port = 1055;
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("used by another port")
        );
        config.routes.get_mut("home").unwrap().direct_http_port = 1058;
        config.validate().unwrap();

        config
            .unroutable
            .insert("scraper".into(), "serves a port on loopback".into());
        assert!(config.validate().unwrap_err().contains("egress.unroutable"));
        config.unroutable.clear();

        config
            .assignments
            .insert("tailscale".into(), assign("home", WhenDown::Fail));
        assert!(config.validate().unwrap_err().contains("serves the routes"));
    }

    #[test]
    fn on_down_defaults_to_fail() {
        let assignment: Assignment =
            serde_json::from_value(serde_json::json!({"route": "home"})).unwrap();
        assert_eq!(assignment.on_down, WhenDown::Fail);
    }
}
