//! What this worker refuses to change on the node it runs on, whoever calls.
//!
//! The worker drives the node of the machine it runs on. On a machine whose
//! own services depend on that node (routes it publishes with `tailscale
//! serve`, the tailnet it is reached over), one call could take them away. The
//! `node_guard` setting names what no function may touch: serve ports the
//! worker never publishes on, changes or removes, and node-wide actions it
//! refuses outright. It applies to every caller (agents, workers, the console
//! page), unlike approval rules, which only hold agents.
//!
//! The worker also keeps a record of the routes it published itself
//! ([`published`]), so `serve::reset` only ever removes those.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::WorkerConfig;

/// A node-wide change the worker can be told to refuse.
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
    /// `api::call` paths), and suspending or deleting the user who owns it.
    ThisDevice,
}

impl NodeAction {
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
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct NodeGuard {
    /// HTTPS ports of `tailscale serve` that no function publishes on, changes or removes,
    /// such as the routes the host's own services depend on.
    pub protected_ports: Vec<u16>,
    /// Node-wide changes the worker refuses outright: `reset`, `funnel`, `exit-node`,
    /// `shields`, `prefs`, `logout`, `login`, `down`, `account-switch`, `update`,
    /// `this-device`.
    pub refuse: Vec<NodeAction>,
}

/// Refuses `action` when the settings name it.
pub fn allow(config: &WorkerConfig, action: NodeAction) -> Result<(), String> {
    if config.node_guard.refuse.contains(&action) {
        return Err(format!(
            "refused: this worker's node_guard setting refuses `{}` on this node, whoever calls",
            action.label()
        ));
    }
    Ok(())
}

/// Refuses a serve port the settings protect.
pub fn allow_port(config: &WorkerConfig, port: u16) -> Result<(), String> {
    if config.node_guard.protected_ports.contains(&port) {
        return Err(format!(
            "refused: port {port} is protected by this worker's node_guard setting; it is never published on, changed or removed"
        ));
    }
    Ok(())
}

/// The routes this worker published itself, so `serve::reset` removes those and nothing else.
pub mod published {
    use std::path::PathBuf;

    use serde::{Deserialize, Serialize};

    use crate::functions::share::ShareMode;

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Entry {
        pub mode: ShareMode,
        pub port: u16,
        pub path: String,
        /// What the node listed as the route's target once it was published; empty when not
        /// known. A different target there later means other software replaced the route.
        #[serde(default)]
        pub target: String,
    }

    /// `$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`, else `data/tailscale`.
    fn file() -> PathBuf {
        let dir = std::env::var("III_TAILSCALE_STATE_DIR")
            .ok()
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("III_COMPOSE_DIR")
                    .ok()
                    .filter(|d| !d.trim().is_empty())
                    .map(|d| PathBuf::from(d).join("data/tailscale"))
            })
            .unwrap_or_else(|| PathBuf::from("data/tailscale"));
        dir.join("published.json")
    }

    /// The routes recorded. No file is no routes; a file that cannot be read is an error, never
    /// an empty record that the next write would save over the real one.
    pub fn all() -> Result<Vec<Entry>, String> {
        let path = file();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| {
                format!(
                    "the record of published routes ({}) is unreadable: {e}",
                    path.display()
                )
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!(
                "the record of published routes ({}) is unreadable: {e}",
                path.display()
            )),
        }
    }

    fn save(entries: &[Entry]) -> Result<(), String> {
        let path = file();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("could not keep the published routes: {e}"))?;
        }
        let text = serde_json::to_string_pretty(entries).expect("entries serialize");
        // Written beside it and renamed over it, so a crash never leaves half a record.
        let next = path.with_extension("json.next");
        std::fs::write(&next, text)
            .and_then(|()| std::fs::rename(&next, &path))
            .map_err(|e| format!("could not keep the published routes: {e}"))
    }

    /// One change of the record at a time, so two publishes at once both stay recorded.
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub fn record(entry: Entry) -> Result<(), String> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries: Vec<Entry> = all()?
            .into_iter()
            .filter(|e| !(e.port == entry.port && e.path == entry.path))
            .collect();
        entries.push(entry);
        save(&entries)
    }

    pub fn forget(port: u16, path: &str) -> Result<(), String> {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let entries: Vec<Entry> = all()?
            .into_iter()
            .filter(|e| !(e.port == port && e.path == path))
            .collect();
        save(&entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_refused_by_default() {
        let config = WorkerConfig::default();
        assert!(allow(&config, NodeAction::Down).is_ok());
        assert!(allow_port(&config, 443).is_ok());
    }

    #[test]
    fn named_actions_and_ports_are_refused() {
        let config = WorkerConfig {
            node_guard: NodeGuard {
                protected_ports: vec![443, 8443],
                refuse: vec![NodeAction::Reset, NodeAction::ExitNode],
            },
            ..WorkerConfig::default()
        };
        assert!(
            allow(&config, NodeAction::Reset)
                .unwrap_err()
                .contains("`reset`")
        );
        assert!(allow(&config, NodeAction::Logout).is_ok());
        assert!(allow_port(&config, 8443).unwrap_err().contains("8443"));
        assert!(allow_port(&config, 9443).is_ok());
    }

    #[test]
    fn actions_read_as_kebab_case() {
        let guard: NodeGuard = serde_json::from_value(serde_json::json!({
            "refuse": ["exit-node", "account-switch", "down"]
        }))
        .unwrap();
        assert_eq!(
            guard.refuse,
            vec![
                NodeAction::ExitNode,
                NodeAction::AccountSwitch,
                NodeAction::Down
            ]
        );
    }
}
