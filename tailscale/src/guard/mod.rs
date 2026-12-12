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
//! Then a missing or unreadable guard refuses everything, and the guard the worker started
//! with (with `default_https_port` and `allow_funnel`) holds until it restarts, whatever the
//! stored settings say later.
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NodeGuard {
    /// HTTPS ports of `tailscale serve` the worker may publish on, change or remove. Every
    /// other port is refused, so a port the machine gains later is out of reach unasked.
    pub ports: Vec<u16>,
    /// Node-wide changes the worker may make: `reset`, `funnel`, `exit-node`, `shields`,
    /// `prefs`, `logout`, `login`, `down`, `account-switch`, `update`, `this-device`, `cert`,
    /// `file-send`, `file-receive`, `drive`, `bugreport`. Every other is refused.
    pub allow: Vec<NodeAction>,
}

/// Whether this machine's environment requires a guard.
pub fn required() -> bool {
    std::env::var(REQUIRED_ENV).is_ok_and(|v| v.trim() == "required")
}

/// The configuration the worker starts with: when a guard is required and none is set, one
/// that allows nothing.
pub fn at_start(mut config: WorkerConfig) -> WorkerConfig {
    if required() && config.node_guard.is_none() {
        tracing::error!(
            "{REQUIRED_ENV}=required but no node_guard is set: every node write is refused"
        );
        config.node_guard = Some(NodeGuard::default());
    }
    config
}

/// A configuration read later: when a guard is required, the guard the worker started with
/// stays, with `default_https_port` and `allow_funnel`; changing them takes a restart.
pub fn on_reload(started: &WorkerConfig, mut next: WorkerConfig) -> WorkerConfig {
    if required() {
        if next.node_guard != started.node_guard
            || next.default_https_port != started.default_https_port
            || next.allow_funnel != started.allow_funnel
        {
            tracing::warn!(
                "the node guard, default_https_port and allow_funnel hold until the worker restarts; the new values wait"
            );
        }
        next.node_guard = started.node_guard.clone();
        next.default_https_port = started.default_https_port;
        next.allow_funnel = started.allow_funnel;
    }
    next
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
    let existing = path
        .ancestors()
        .find(|a| a.exists())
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
    fn a_required_guard_allows_nothing_when_unset() {
        // SAFETY: only this test sets the variable, and it reads it back at once.
        unsafe { std::env::set_var(REQUIRED_ENV, "required") };
        let config = at_start(WorkerConfig::default());
        assert_eq!(config.node_guard, Some(NodeGuard::default()));
        // A later reload cannot switch it off or widen it.
        let mut next = config.clone();
        next.node_guard = None;
        next.allow_funnel = true;
        let next = on_reload(&config, next);
        assert_eq!(next.node_guard, Some(NodeGuard::default()));
        assert!(!next.allow_funnel);
        unsafe { std::env::remove_var(REQUIRED_ENV) };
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
        // A guard written for the old deny-list shape must not read as an empty allow-list
        // silently: it is refused, and a required guard then allows nothing.
        assert!(
            serde_json::from_value::<NodeGuard>(serde_json::json!({"refuse": ["down"]})).is_err()
        );
    }
}
