//! `egress-assignments.json`: what the launcher needs to start a worker, written by the worker
//! whenever its settings load or change, read by `tailscale egress-run`.
//!
//! ```json
//! {
//!   "written_at": 1765432100,
//!   "routes": {
//!     "home": { "socks5_port": 1055, "http_port": 1056,
//!               "direct": { "socks5_port": 1057, "http_port": 1058 } }
//!   },
//!   "assignments": { "scraper": { "route": "home", "on_down": "direct" } }
//! }
//! ```
//!
//! `direct` is there only for a route some worker uses with `on_down: direct`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Assignment, WhenDown};
use crate::egress::config::EgressConfig;

pub const FILE_NAME: &str = "egress-assignments.json";

/// Names the file in place of `<state dir>/egress-assignments.json`, for the worker and the
/// launcher alike.
pub const PATH_ENV: &str = "III_TAILSCALE_EGRESS_ASSIGNMENTS";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AssignmentsFile {
    /// Unix seconds when the worker wrote the file.
    pub written_at: u64,
    pub routes: BTreeMap<String, FileRoute>,
    pub assignments: BTreeMap<String, Assignment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRoute {
    pub socks5_port: u16,
    pub http_port: u16,
    /// The route's fallback gates, for workers assigned with `on_down: direct`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<Ports>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ports {
    pub socks5_port: u16,
    pub http_port: u16,
}

/// `$III_TAILSCALE_EGRESS_ASSIGNMENTS`, else `egress-assignments.json` in the worker's state
/// folder (`$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`).
pub fn path() -> PathBuf {
    std::env::var(PATH_ENV)
        .ok()
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::guard::state_dir().join(FILE_NAME))
}

/// The routes whose fallback gates run: those some worker uses with `on_down: direct`.
pub fn direct_routes(config: &EgressConfig) -> BTreeSet<String> {
    config
        .assignments
        .values()
        .filter(|a| a.on_down == WhenDown::Direct)
        .map(|a| a.route.clone())
        .collect()
}

impl AssignmentsFile {
    /// What the settings say, with `written_at` 0.
    pub fn from_settings(config: &EgressConfig) -> Self {
        let direct = direct_routes(config);
        let routes = config
            .routes
            .iter()
            .map(|(name, route)| {
                let fallback = Ports {
                    socks5_port: route.direct_socks5_port,
                    http_port: route.direct_http_port,
                };
                let entry = FileRoute {
                    socks5_port: route.socks5_port,
                    http_port: route.http_port,
                    direct: direct.contains(name).then_some(fallback),
                };
                (name.clone(), entry)
            })
            .collect();
        Self {
            written_at: 0,
            routes,
            assignments: config.assignments.clone(),
        }
    }

    /// The gate ports a worker uses: its assignment, and the route's ports for it. `None` when
    /// the worker has no assignment; `Err` when its route is not in the file.
    pub fn way_out(&self, worker: &str) -> Option<Result<(&Assignment, Ports), String>> {
        let assignment = self.assignments.get(worker)?;
        let Some(route) = self.routes.get(&assignment.route) else {
            return Some(Err(format!(
                "egress route `{}` does not exist; refusing to start {worker} unrouted",
                assignment.route
            )));
        };
        let ports = match assignment.on_down {
            WhenDown::Fail => Ports {
                socks5_port: route.socks5_port,
                http_port: route.http_port,
            },
            WhenDown::Direct => match route.direct {
                Some(ports) => ports,
                None => {
                    return Some(Err(format!(
                        "egress route `{}` has no fallback gates for on_down `direct`; refusing to start {worker} unrouted",
                        assignment.route
                    )));
                }
            },
        };
        if ports.socks5_port == 0 || ports.http_port == 0 {
            return Some(Err(format!(
                "egress route `{}` has no HTTP proxy port; refusing to start {worker} unrouted",
                assignment.route
            )));
        }
        Some(Ok((assignment, ports)))
    }

    /// The workers whose way out differs between `before` and `self`: assigned, unassigned,
    /// moved to another route or `on_down`, or whose route's ports changed.
    pub fn changed_workers(&self, before: Option<&AssignmentsFile>) -> Vec<String> {
        let empty = AssignmentsFile::default();
        let before = before.unwrap_or(&empty);
        let names: BTreeSet<&String> = self
            .assignments
            .keys()
            .chain(before.assignments.keys())
            .collect();
        names
            .into_iter()
            .filter(|worker| {
                // The assignment and the ports it uses: a route's fallback gates appearing
                // moves no worker that does not use them.
                let way = |file: &AssignmentsFile| {
                    file.way_out(worker)
                        .map(|way| way.map(|(a, ports)| (a.clone(), ports)))
                };
                way(self) != way(before)
            })
            .cloned()
            .collect()
    }
}

/// Reads the file; `Ok(None)` when there is none.
pub fn read(path: &Path) -> Result<Option<AssignmentsFile>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} cannot be read: {error}", path.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| format!("{} is not an assignments file: {error}", path.display()))
}

/// Writes the file in one step: a temporary file beside it, readable by this user only, renamed
/// over it, so a launcher never reads half of it.
pub fn write(path: &Path, file: &AssignmentsFile) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = (|| {
        let mut out = options.open(&temp)?;
        // A file left from an earlier run keeps its mode through `open`; set it again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        let mut text = serde_json::to_string_pretty(file).map_err(std::io::Error::other)?;
        text.push('\n');
        out.write_all(text.as_bytes())?;
        out.sync_all()?;
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::config::RouteConfig;

    fn settings() -> EgressConfig {
        let mut config = EgressConfig::default();
        config.routes.insert(
            "home".into(),
            RouteConfig {
                exit_nodes: vec!["sk1".into()],
                socks5_port: 1055,
                http_port: 1056,
                direct_socks5_port: 1057,
                direct_http_port: 1058,
                ..RouteConfig::default()
            },
        );
        let assign = |on_down| Assignment {
            route: "home".into(),
            on_down,
        };
        config
            .assignments
            .insert("scraper".into(), assign(WhenDown::Direct));
        config
            .assignments
            .insert("mailer".into(), assign(WhenDown::Fail));
        config
    }

    #[test]
    fn a_worker_gets_its_routes_ports_or_its_fallback_gates() {
        let file = AssignmentsFile::from_settings(&settings());
        let (_, ports) = file.way_out("mailer").unwrap().unwrap();
        assert_eq!((ports.socks5_port, ports.http_port), (1055, 1056));
        let (_, ports) = file.way_out("scraper").unwrap().unwrap();
        assert_eq!((ports.socks5_port, ports.http_port), (1057, 1058));
        assert!(file.way_out("other").is_none());

        let mut gone = file.clone();
        gone.routes.clear();
        let error = gone.way_out("mailer").unwrap().unwrap_err();
        assert_eq!(
            error,
            "egress route `home` does not exist; refusing to start mailer unrouted"
        );
    }

    #[test]
    fn fallback_ports_are_written_only_for_a_route_used_with_direct() {
        let mut config = settings();
        config.assignments.remove("scraper");
        let file = AssignmentsFile::from_settings(&config);
        assert_eq!(file.routes["home"].direct, None);
        let text = serde_json::to_value(&file).unwrap();
        assert!(text["routes"]["home"].get("direct").is_none());
    }

    #[test]
    fn changes_name_each_worker_whose_way_out_moved() {
        let before = AssignmentsFile::from_settings(&settings());
        assert_eq!(
            before.changed_workers(None),
            vec!["mailer".to_string(), "scraper".to_string()]
        );
        let mut config = settings();
        config.assignments.remove("mailer");
        config.assignments.insert(
            "fetcher".into(),
            Assignment {
                route: "home".into(),
                on_down: WhenDown::Fail,
            },
        );
        config.assignments.get_mut("scraper").unwrap().on_down = WhenDown::Fail;
        let after = AssignmentsFile::from_settings(&config);
        assert_eq!(
            after.changed_workers(Some(&before)),
            vec!["fetcher", "mailer", "scraper"]
        );
        // A route's port moved: every worker on it.
        config.routes.get_mut("home").unwrap().http_port = 1059;
        let moved = AssignmentsFile::from_settings(&config);
        assert_eq!(
            moved.changed_workers(Some(&after)),
            vec!["fetcher", "scraper"]
        );
        assert!(moved.changed_workers(Some(&moved)).is_empty());
    }

    #[test]
    fn the_file_is_written_whole_and_private() {
        let dir = std::env::temp_dir().join(format!("ts-assign-file-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let mut file = AssignmentsFile::from_settings(&settings());
        file.written_at = 42;
        write(&path, &file).unwrap();
        assert_eq!(read(&path).unwrap(), Some(file));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temporary file is left");
        assert_eq!(read(&dir.join("absent.json")).unwrap(), None);
        std::fs::write(&path, "{").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
