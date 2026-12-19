//! Which egress route each worker's traffic leaves through (`egress.assignments`), and the
//! workers that must never be routed (`egress.unroutable`).
//!
//! The worker writes what the launcher needs into a file of its own ([`file`]) whenever its
//! settings load or change, restarts each worker whose way out changed ([`sync`]), and serves
//! `tailscale::egress::assignments::*` ([`functions`]). The launcher, `tailscale egress-run`,
//! reads that file when Compose starts a worker.
//!
//! An assignment that cannot be followed (its route was removed through `configuration::set`,
//! the worker became unroutable) does not fail the settings: it is kept, listed with its
//! `error`, and written into the file with it, so the launcher refuses that worker alone.

pub mod clock;
pub mod file;
pub mod functions;
pub mod loosened;
pub mod retired;
pub mod sync;
pub mod traffic;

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
    /// Destinations the worker reaches straight from this host instead of through the route,
    /// each exactly `host:port` (an IP address or a name, resolved on this host; no wildcards),
    /// at most 32. Private addresses are allowed: reaching one is what this is for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_direct: Vec<String>,
}

/// The most `allow_direct` entries an assignment takes.
pub const MAX_ALLOW_DIRECT: usize = 32;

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

/// The worker that made the call being served, as the engine names it (its `III_WORKER_NAME`
/// for a worker Compose starts). `None` outside an invocation, or when the engine did not say.
/// The engine takes a worker's word for its name: this tells workers apart, it does not prove
/// which one called.
pub fn caller() -> Option<String> {
    iii_sdk::current_invocation()?
        .caller?
        .worker_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Refuses a change of egress routing (an assignment, a route an assigned worker uses, the exit
/// node a route uses by hand) asked for by a worker that is itself routed: one that could
/// otherwise take its own routing away or move it.
pub fn refuse_routed_caller(config: &EgressConfig) -> Result<Option<String>, String> {
    let caller = caller();
    match &caller {
        Some(name) if config.assignments.contains_key(name) => Err(format!(
            "caller_routed: {name} is routed and may not change egress routing"
        )),
        _ => Ok(caller),
    }
}

/// Checks `egress.unroutable`, the part of the assignments settings that can fail a load.
pub fn validate(config: &EgressConfig) -> Result<(), String> {
    for worker in config.unroutable.keys() {
        if !valid_worker_name(worker) {
            return Err(format!(
                "egress.unroutable: `{worker}` is not a worker name"
            ));
        }
    }
    Ok(())
}

/// Which rule an assignment that cannot be followed breaks: written beside its `error` in the
/// launcher's file (`error_kind`), so the launcher tells them apart without reading the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// The worker's name is not one Compose keys a container by.
    NotAWorkerName,
    /// The worker is this one, which serves the routes.
    ServesTheRoutes,
    /// The worker is listed in `egress.unroutable`: it is meant to run unrouted, and an
    /// `--unrouted` launcher starts it.
    Unroutable,
    /// Its route does not exist.
    NoSuchRoute,
    /// Its route has no HTTP proxy port.
    NoHttpPort,
    /// It is assigned with `on_down: direct` and its route has no fallback gates.
    NoFallbackGates,
    /// An `allow_direct` entry, or how many there are.
    AllowDirect,
    /// Its route is held back from running: a port of the route is still kept for another.
    HeldBack,
    /// A kind this worker does not know, written by a newer one (read after a rollback): the
    /// assignment cannot be followed, and an `--unrouted` launcher refuses it like any other.
    #[serde(other)]
    Unknown,
}

/// Why an assignment cannot be followed: the rule it breaks, and the message that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub message: String,
}

/// Why `worker`'s assignment cannot be followed, if it cannot: checked by
/// `assignments::set` before anything is saved, and kept beside a stored assignment that went
/// wrong since, so the launcher refuses that worker alone.
pub fn problem(config: &EgressConfig, worker: &str, assignment: &Assignment) -> Option<String> {
    diagnose(config, worker, assignment).map(|problem| problem.message)
}

/// [`problem`], with the rule it breaks.
pub fn diagnose(config: &EgressConfig, worker: &str, assignment: &Assignment) -> Option<Problem> {
    let found = |kind, message| Some(Problem { kind, message });
    let at = format!("egress.assignments.{worker}");
    if !valid_worker_name(worker) {
        return found(
            ProblemKind::NotAWorkerName,
            format!("{at}: `{worker}` is not a worker name"),
        );
    }
    if own_names().iter().any(|own| own == worker) {
        return found(
            ProblemKind::ServesTheRoutes,
            format!(
                "{at}: `{worker}` is this worker, which serves the routes; it cannot be routed through one"
            ),
        );
    }
    if let Some(reason) = config.unroutable.get(worker) {
        return found(
            ProblemKind::Unroutable,
            format!(
                "{at}: `{worker}` is listed in egress.unroutable ({reason}); it cannot be routed"
            ),
        );
    }
    let Some(route) = config.routes.get(&assignment.route) else {
        return found(
            ProblemKind::NoSuchRoute,
            format!("{at}: egress route `{}` does not exist", assignment.route),
        );
    };
    if route.http_port == 0 {
        return found(
            ProblemKind::NoHttpPort,
            format!(
                "{at}: egress route `{}` has no http_port; a routed worker needs one, since most runtimes take only an HTTP proxy",
                assignment.route
            ),
        );
    }
    if assignment.on_down == WhenDown::Direct
        && (route.direct_socks5_port == 0 || route.direct_http_port == 0)
    {
        return found(
            ProblemKind::NoFallbackGates,
            format!(
                "{at}: on_down `direct` needs egress.routes.{}.direct_socks5_port and direct_http_port",
                assignment.route
            ),
        );
    }
    if assignment.allow_direct.len() > MAX_ALLOW_DIRECT {
        return found(
            ProblemKind::AllowDirect,
            format!(
                "{at}.allow_direct: {} entries, at most {MAX_ALLOW_DIRECT}",
                assignment.allow_direct.len()
            ),
        );
    }
    for entry in &assignment.allow_direct {
        if let Err(reason) = crate::egress::proxy::Target::parse(entry) {
            return found(
                ProblemKind::AllowDirect,
                format!("{at}.allow_direct: {reason}"),
            );
        }
    }
    None
}

/// Every assignment that cannot be followed, with why, in worker order.
pub fn problems(config: &EgressConfig) -> Vec<(String, String)> {
    config
        .assignments
        .iter()
        .filter_map(|(worker, a)| problem(config, worker, a).map(|why| (worker.clone(), why)))
        .collect()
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
            allow_direct: Vec::new(),
        };
        // Checked as `assignments::set` checks one; a load keeps it whatever it says.
        let check = |config: &EgressConfig| -> Result<(), String> {
            config.validate()?;
            match problems(config).into_iter().next() {
                Some((_, why)) => Err(why),
                None => Ok(()),
            }
        };
        let mut config = EgressConfig::default();
        config.routes.insert("home".into(), route(1055));
        config
            .assignments
            .insert("scraper".into(), assign("home", WhenDown::Fail));
        assert!(check(&config).unwrap_err().contains("no http_port"));
        config.routes.get_mut("home").unwrap().http_port = 1056;
        check(&config).unwrap();

        config
            .assignments
            .insert("scraper".into(), assign("away", WhenDown::Fail));
        assert!(
            check(&config)
                .unwrap_err()
                .contains("egress route `away` does not exist")
        );

        config
            .assignments
            .insert("scraper".into(), assign("home", WhenDown::Direct));
        assert!(check(&config).unwrap_err().contains("direct_socks5_port"));
        let home = config.routes.get_mut("home").unwrap();
        home.direct_socks5_port = 1057;
        home.direct_http_port = 1055;
        assert!(check(&config).unwrap_err().contains("used by another port"));
        config.routes.get_mut("home").unwrap().direct_http_port = 1058;
        check(&config).unwrap();

        config
            .unroutable
            .insert("scraper".into(), "serves a port on loopback".into());
        assert!(check(&config).unwrap_err().contains("egress.unroutable"));
        config.unroutable.clear();

        config
            .assignments
            .insert("tailscale".into(), assign("home", WhenDown::Fail));
        assert!(check(&config).unwrap_err().contains("serves the routes"));
        config.assignments.remove("tailscale");

        let mut allowed = assign("home", WhenDown::Direct);
        allowed.allow_direct = vec!["db.internal:5432".into(), "10.0.0.5:22".into()];
        config.assignments.insert("scraper".into(), allowed.clone());
        check(&config).unwrap();
        allowed.allow_direct.push("*.example.com:443".into());
        config.assignments.insert("scraper".into(), allowed.clone());
        assert!(check(&config).unwrap_err().contains("no wildcards"));
        allowed.allow_direct = (0..33).map(|n| format!("10.0.0.{n}:80")).collect();
        config.assignments.insert("scraper".into(), allowed);
        assert!(check(&config).unwrap_err().contains("at most 32"));
    }

    #[test]
    fn a_dangling_assignment_does_not_fail_the_load() {
        let mut config = EgressConfig::default();
        config.assignments.insert(
            "scraper".into(),
            Assignment {
                route: "gone".into(),
                on_down: WhenDown::Fail,
                allow_direct: Vec::new(),
            },
        );
        config.validate().unwrap();
        assert_eq!(
            problems(&config),
            vec![(
                "scraper".to_string(),
                "egress.assignments.scraper: egress route `gone` does not exist".to_string()
            )]
        );
    }

    #[test]
    fn on_down_defaults_to_fail() {
        let assignment: Assignment =
            serde_json::from_value(serde_json::json!({"route": "home"})).unwrap();
        assert_eq!(assignment.on_down, WhenDown::Fail);
    }
}
