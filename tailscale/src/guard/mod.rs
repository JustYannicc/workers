//! What this worker may change on the node it runs on, whoever calls.
//!
//! The worker drives the node of the machine it runs on. On a machine whose own services
//! depend on that node (routes it publishes with `tailscale serve`, the tailnet it is reached
//! over, its files), one call could take them away or expose them. Set, the `node_guard`
//! setting is an allow-list: the serve ports the worker may publish on, change or remove, and
//! the node-wide actions it may take. Everything else is refused, for every caller (agents,
//! workers, the console page), unlike approval rules, which only hold agents. Unset, the
//! worker behaves as it always has.
//!
//! A machine that must never run the worker unguarded says so in its environment
//! (`III_TAILSCALE_NODE_GUARD=required`), where no caller of `configuration::set` reaches.
//! Then a missing guard refuses everything, and the guard the worker started with, and the
//! settings it rests on ([`on_reload`]), hold until it restarts, whatever the stored settings
//! say later. A guard that does not read refuses everything too ([`read_guard`]).
//!
//! The worker also keeps a record of the routes it published itself ([`published`]), so
//! `serve::reset` only ever removes those.

pub mod published;

use std::path::{Component, Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::WorkerConfig;

/// The environment variable a machine sets to `required` so the worker never runs unguarded.
pub const REQUIRED_ENV: &str = "III_TAILSCALE_NODE_GUARD";

/// A node-wide change the guard can allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NodeAction {
    /// `serve::reset`: remove the routes this worker published.
    Reset,
    /// Publishing to the internet with Funnel (`share` / `serve::add` with `mode=funnel`).
    Funnel,
    /// Setting or clearing the node's exit node, or offering it as one (`exit-node::set`,
    /// `prefs::set` with `advertise_exit_node` or `exit_node_allow_lan_access`).
    ExitNode,
    /// Shields-up, which refuses every incoming connection (`prefs::set` with `shields_up`).
    Shields,
    /// Any change of the node's preferences (`prefs::set`): host name (and so every MagicDNS
    /// and serve address), SSH, routes, DNS, auto-update and the rest.
    Prefs,
    /// `logout`: expire the node's key and sign it out.
    Logout,
    /// `login`, and `connect` (which signs a node in that needs it): sign the node in again,
    /// possibly as another account.
    Login,
    /// `disconnect` (`tailscale down`).
    Down,
    /// `accounts::switch`.
    AccountSwitch,
    /// `update`: install a new client, which restarts it.
    Update,
    /// Admin-API changes to the device this worker runs on (`devices::*` writes and their
    /// `api::call` paths), suspending or deleting the user who owns it, turning the tailnet's
    /// HTTPS certificates or MagicDNS off, and `api::call` writes to the whole tailnet.
    ThisDevice,
    /// `cert`: write a certificate and its key to files (in the guard's folder).
    Cert,
    /// `file::send`: send files of this machine (from the guard's folder) to a peer.
    FileSend,
    /// `file::receive`: write received files (into the guard's folder).
    FileReceive,
    /// `drive::share` and `drive::unshare`: share a folder (in the guard's folder) with the tailnet.
    Drive,
    /// `bugreport`: send diagnostics about this node to Tailscale.
    Bugreport,
}

impl NodeAction {
    /// Every action, for a guard that allows all but a few.
    pub const ALL: [NodeAction; 16] = [
        Self::Reset,
        Self::Funnel,
        Self::ExitNode,
        Self::Shields,
        Self::Prefs,
        Self::Logout,
        Self::Login,
        Self::Down,
        Self::AccountSwitch,
        Self::Update,
        Self::ThisDevice,
        Self::Cert,
        Self::FileSend,
        Self::FileReceive,
        Self::Drive,
        Self::Bugreport,
    ];

    /// Every action but `these`.
    pub fn all_but(these: &[NodeAction]) -> Vec<NodeAction> {
        Self::ALL
            .into_iter()
            .filter(|a| !these.contains(a))
            .collect()
    }

    fn label(self) -> &'static str {
        match self {
            Self::Reset => "reset",
            Self::Funnel => "funnel",
            Self::ExitNode => "exit-node",
            Self::Shields => "shields",
            Self::Prefs => "prefs",
            Self::Logout => "logout",
            Self::Login => "login",
            Self::Down => "down",
            Self::AccountSwitch => "account-switch",
            Self::Update => "update",
            Self::ThisDevice => "this-device",
            Self::Cert => "cert",
            Self::FileSend => "file-send",
            Self::FileReceive => "file-receive",
            Self::Drive => "drive",
            Self::Bugreport => "bugreport",
        }
    }
}

/// What the worker may change on its node. Everything it does not name is refused.
/// Keys it does not know are ignored: in an allow-list a stray key can only fail to grant, so a
/// guard merged over an older shape (`protected_ports`, `refuse`) still reads, and still allows
/// only what `ports` and `allow` name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct NodeGuard {
    /// HTTPS ports of `tailscale serve` the worker may publish on, change or remove. Every
    /// other port is refused, so a port the machine gains later is out of reach unasked.
    pub ports: Vec<u16>,
    /// Node-wide changes the worker may make: `reset`, `funnel`, `exit-node`, `shields`,
    /// `prefs`, `logout`, `login`, `down`, `account-switch`, `update`, `this-device`, `cert`,
    /// `file-send`, `file-receive`, `drive`, `bugreport`. Every other is refused.
    pub allow: Vec<NodeAction>,
}

/// Reads `node_guard`: absent or `null` is no guard; anything else that does not read as a
/// guard (an old deny-list shape, a misspelt field, an unknown action) is a guard that allows
/// nothing, so a mistake fails closed and the worker still starts.
pub fn read_guard<'de, D>(deserializer: D) -> Result<Option<NodeGuard>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_value(value).unwrap_or_else(
        |error| {
            tracing::error!(%error, "node_guard does not read: every node write is refused");
            NodeGuard::default()
        },
    )))
}

/// Whether this machine's environment requires a guard.
pub fn required() -> bool {
    std::env::var(REQUIRED_ENV).is_ok_and(|v| v.trim() == "required")
}

/// The configuration the worker starts with: when a guard is required and none is set, one
/// that allows nothing.
pub fn at_start(config: WorkerConfig) -> WorkerConfig {
    settle(config, required())
}

fn settle(mut config: WorkerConfig, required: bool) -> WorkerConfig {
    if required && config.node_guard.is_none() {
        tracing::error!(
            "{REQUIRED_ENV}=required but no node_guard is set: every node write is refused"
        );
        config.node_guard = Some(NodeGuard::default());
    }
    config
}

/// A configuration read later: when a guard is required, what the guard rests on stays as the
/// worker started with it until it restarts. That is the guard, `default_https_port`,
/// `allow_funnel`, the programs it runs (`tailscale_binary`, `egress.tailscaled_binary`), the
/// folder its routes write in (`egress.state_dir`), and what limits the admin API
/// (`api.policy_required_tests`, `api.body_secrets`): a runtime change to any of them would undo
/// the guard (run another program, write elsewhere, drop the lockout tests). An egress
/// route that is `locked` in `running` stays as it is there, with or without a guard.
///
/// # Errors
/// Settings that do not fit beside a locked route (another route on its port).
pub fn on_reload(
    started: &WorkerConfig,
    running: &WorkerConfig,
    next: WorkerConfig,
) -> Result<WorkerConfig, String> {
    hold(started, running, next, required())
}

fn hold(
    started: &WorkerConfig,
    running: &WorkerConfig,
    mut next: WorkerConfig,
    required: bool,
) -> Result<WorkerConfig, String> {
    for (name, route) in running.egress.routes.iter().filter(|(_, r)| r.locked) {
        if next
            .egress
            .routes
            .insert(name.clone(), route.clone())
            .as_ref()
            != Some(route)
        {
            tracing::warn!(route = %name, "the route is locked: it stays as it is until the worker restarts");
        }
    }
    next.validate()?;
    if !required {
        return Ok(next);
    }
    let held = |c: &WorkerConfig| {
        (
            c.node_guard.clone(),
            c.default_https_port,
            c.allow_funnel,
            c.tailscale_binary.clone(),
            c.egress.tailscaled_binary.clone(),
            c.egress.state_dir.clone(),
            c.api.policy_required_tests.clone(),
            c.api.body_secrets.clone(),
        )
    };
    if held(&next) != held(started) {
        tracing::warn!(
            "the node guard and the settings it rests on hold until the worker restarts; the new values wait"
        );
    }
    next.node_guard = started.node_guard.clone();
    next.default_https_port = started.default_https_port;
    next.allow_funnel = started.allow_funnel;
    next.tailscale_binary = started.tailscale_binary.clone();
    next.egress.tailscaled_binary = started.egress.tailscaled_binary.clone();
    next.egress.state_dir = started.egress.state_dir.clone();
    next.api.policy_required_tests = started.api.policy_required_tests.clone();
    next.api.body_secrets = started.api.body_secrets.clone();
    Ok(next)
}

fn refused(what: String) -> String {
    format!("refused: {what}; this worker's node_guard setting does not allow it, whoever calls")
}

/// Refuses `action` unless the guard allows it.
pub fn allow(config: &WorkerConfig, action: NodeAction) -> Result<(), String> {
    match &config.node_guard {
        Some(guard) if !guard.allow.contains(&action) => {
            Err(refused(format!("`{}` on this node", action.label())))
        }
        _ => Ok(()),
    }
}

/// Refuses a serve port the guard does not name.
pub fn allow_port(config: &WorkerConfig, port: u16) -> Result<(), String> {
    match &config.node_guard {
        Some(guard) if !guard.ports.contains(&port) => Err(refused(format!(
            "port {port} is not one of the serve ports this worker may publish on, change or remove"
        ))),
        _ => Ok(()),
    }
}

/// Whether a guard is set that does not allow `action`.
pub fn refuses(config: &WorkerConfig, action: NodeAction) -> bool {
    allow(config, action).is_err()
}

/// `$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`, else `data/tailscale`.
pub fn state_dir() -> PathBuf {
    std::env::var("III_TAILSCALE_STATE_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("III_COMPOSE_DIR")
                .ok()
                .filter(|d| !d.trim().is_empty())
                .map(|d| PathBuf::from(d).join("data/tailscale"))
        })
        .unwrap_or_else(|| PathBuf::from("data/tailscale"))
}

/// The one folder a guarded worker reads files from and writes them to.
pub fn files_dir() -> PathBuf {
    state_dir().join("files")
}

/// With a guard set, refuses a path outside [`files_dir`]: no `..`, and the nearest folder
/// that exists, links followed, lies inside it.
pub fn allow_path(config: &WorkerConfig, path: &str) -> Result<(), String> {
    if config.node_guard.is_none() {
        return Ok(());
    }
    inside(&files_dir(), path)
}

fn inside(root: &Path, path: &str) -> Result<(), String> {
    let outside = || {
        refused(format!(
            "`{path}` is outside {}, the only folder this worker reads and writes files in",
            root.display()
        ))
    };
    let path = Path::new(path.trim());
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(outside());
    }
    std::fs::create_dir_all(root).map_err(|e| format!("could not make {}: {e}", root.display()))?;
    let root = root
        .canonicalize()
        .map_err(|e| format!("could not read {}: {e}", root.display()))?;
    // The nearest part that is there at all, a dangling link included: canonicalising a
    // dangling link fails, and so does the check.
    let existing = path
        .ancestors()
        .find(|a| a.symlink_metadata().is_ok())
        .and_then(|a| a.canonicalize().ok())
        .ok_or_else(outside)?;
    if existing.starts_with(&root) {
        Ok(())
    } else {
        Err(outside())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guarded(guard: NodeGuard) -> WorkerConfig {
        WorkerConfig {
            node_guard: Some(guard),
            ..WorkerConfig::default()
        }
    }

    #[test]
    fn without_a_guard_nothing_is_refused() {
        let config = WorkerConfig::default();
        assert!(allow(&config, NodeAction::Down).is_ok());
        assert!(allow_port(&config, 443).is_ok());
        assert!(allow_path(&config, "/etc/passwd").is_ok());
    }

    #[test]
    fn a_required_guard_allows_nothing_when_unset_and_holds_until_restart() {
        let config = settle(WorkerConfig::default(), true);
        assert_eq!(config.node_guard, Some(NodeGuard::default()));
        // A later reload cannot switch it off, widen it, or change what it rests on.
        let mut next = config.clone();
        next.node_guard = None;
        next.allow_funnel = true;
        next.tailscale_binary = "/bin/rm".into();
        next.egress.state_dir = "/home".into();
        next.api.body_secrets = vec!["secret://OTHER".into()];
        next.command_timeout_ms = 5000;
        let next = hold(&config, &config, next, true).unwrap();
        assert_eq!(next.node_guard, Some(NodeGuard::default()));
        assert!(!next.allow_funnel);
        assert_eq!(next.tailscale_binary, "tailscale");
        assert_eq!(next.egress.state_dir, "");
        assert!(next.api.body_secrets.is_empty());
        assert_eq!(next.command_timeout_ms, 5000, "the rest still reloads");
        // Not required: a reload is a reload.
        let free = WorkerConfig {
            allow_funnel: true,
            ..WorkerConfig::default()
        };
        let start = WorkerConfig::default();
        let free = hold(&start, &start, free, false).unwrap();
        assert!(free.allow_funnel);
    }

    fn with_route(name: &str, exit_node: &str, port: u16, locked: bool) -> WorkerConfig {
        let mut config = WorkerConfig::default();
        config.egress.routes.insert(
            name.into(),
            crate::egress::config::RouteConfig {
                exit_nodes: vec![exit_node.into()],
                socks5_port: port,
                locked,
                ..Default::default()
            },
        );
        config
    }

    #[test]
    fn a_locked_route_stays_as_it_is_whatever_is_stored() {
        let locked = with_route("home", "home-router", 1055, true);
        // Locked at the start, or by a save since. Guard required or not: the route asks for it.
        for started in [locked.clone(), with_route("home", "server", 1055, false)] {
            for required in [true, false] {
                let hold = |next| hold(&started, &locked, next, required);
                // Another exit node, and the lock taken off with it.
                let held = hold(with_route("home", "server", 1055, false)).unwrap();
                assert_eq!(held.egress.routes, locked.egress.routes);
                // Taken out altogether.
                let held = hold(WorkerConfig::default()).unwrap();
                assert_eq!(held.egress.routes, locked.egress.routes);
                // Another route may come beside it.
                let held = hold(with_route("office", "router", 1057, false)).unwrap();
                assert_eq!(held.egress.routes["home"], locked.egress.routes["home"]);
                assert_eq!(held.egress.routes["office"].exit_nodes, ["router"]);
                // Not on its port: such settings are not taken.
                assert!(hold(with_route("office", "server", 1055, false)).is_err());
            }
        }
    }

    #[test]
    fn a_route_that_is_not_locked_reloads_and_takes_a_lock() {
        let running = with_route("home", "home-router", 1055, false);
        let next = with_route("home", "server", 1055, true);
        let held = hold(&running, &running, next.clone(), true).unwrap();
        assert_eq!(held.egress.routes, next.egress.routes);
    }

    #[test]
    fn a_guard_that_does_not_read_allows_nothing() {
        let config = WorkerConfig::from_json(&serde_json::json!({
            "node_guard": {"protected_ports": [443], "refuse": ["down"]}
        }))
        .unwrap();
        assert_eq!(config.node_guard, Some(NodeGuard::default()));
        let config = WorkerConfig::from_json(&serde_json::json!({"node_guard": ["down"]})).unwrap();
        assert_eq!(config.node_guard, Some(NodeGuard::default()));
        let config = WorkerConfig::from_json(&serde_json::json!({
            "node_guard": {"ports": [], "allow": ["everything"]}
        }))
        .unwrap();
        assert_eq!(config.node_guard, Some(NodeGuard::default()));
        let config = WorkerConfig::from_json(&serde_json::json!({"node_guard": null})).unwrap();
        assert_eq!(config.node_guard, None);
        assert_eq!(
            WorkerConfig::from_json(&serde_json::json!({}))
                .unwrap()
                .node_guard,
            None
        );
    }

    #[test]
    fn a_guard_allows_only_what_it_names() {
        let config = guarded(NodeGuard {
            ports: vec![10000],
            allow: vec![NodeAction::Reset],
        });
        assert!(allow(&config, NodeAction::Reset).is_ok());
        assert!(
            allow(&config, NodeAction::Logout)
                .unwrap_err()
                .contains("`logout`")
        );
        assert!(allow_port(&config, 10000).is_ok());
        // A port nobody thought of, such as one the machine gained later, is refused.
        assert!(allow_port(&config, 3111).unwrap_err().contains("3111"));
        // An empty guard refuses everything.
        let locked = guarded(NodeGuard::default());
        assert!(allow(&locked, NodeAction::Cert).is_err());
        assert!(allow_port(&locked, 443).is_err());
    }

    #[test]
    fn guarded_paths_stay_in_the_files_folder() {
        let root = std::env::temp_dir().join(format!("ts-guard-files-{}", std::process::id()));
        let file = root.join("cert.pem");
        assert!(inside(&root, file.to_str().unwrap()).is_ok());
        assert!(inside(&root, "/etc/ssl/key.pem").is_err());
        let sneaky = format!("{}/../../etc/passwd", root.display());
        assert!(inside(&root, &sneaky).is_err());
        assert!(inside(&root, "relative/path").is_err());
        // A link inside that points out is followed, and refused.
        #[cfg(unix)]
        {
            let link = root.join("out");
            let _ = std::os::unix::fs::symlink("/etc", &link);
            assert!(inside(&root, link.join("passwd").to_str().unwrap()).is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn actions_read_as_kebab_case_and_unknown_fields_are_refused() {
        let guard: NodeGuard = serde_json::from_value(serde_json::json!({
            "allow": ["exit-node", "account-switch", "file-receive"]
        }))
        .unwrap();
        assert_eq!(
            guard.allow,
            vec![
                NodeAction::ExitNode,
                NodeAction::AccountSwitch,
                NodeAction::FileReceive
            ]
        );
        // The old deny-list shape, alone or merged under the new one, grants nothing.
        let old: NodeGuard = serde_json::from_value(serde_json::json!({
            "protected_ports": [443], "refuse": ["down"], "ports": [], "allow": []
        }))
        .unwrap();
        assert_eq!(old, NodeGuard::default());
    }
}
