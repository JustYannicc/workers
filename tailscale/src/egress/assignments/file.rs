//! `egress-assignments.json`: what the launcher needs to start a worker, written by the worker
//! whenever its settings load or change (always, even with no assignment), read by
//! `tailscale egress-run --assignments <file>`.
//!
//! ```json
//! {
//!   "written_at": 1765432100,
//!   "state_root": "/srv/iii/data/tailscale-egress",
//!   "routes": {
//!     "home": { "socks5_port": 1055, "http_port": 1056,
//!               "direct": { "socks5_port": 1057, "http_port": 1058 } }
//!   },
//!   "assignments": {
//!     "scraper": { "route": "home", "on_down": "direct", "allow_direct": ["db.internal:5432"] },
//!     "mailer": { "route": "gone", "on_down": "fail",
//!                 "error": "egress.assignments.mailer: egress route `gone` does not exist" }
//!   }
//! }
//! ```
//!
//! `retired_ports` (left out while empty) lists the gate ports an earlier file gave a route and
//! this one no longer does, each with its route, when it was retired and the workers that used
//! it: a launcher started from the earlier file may still relay to it, so no other route or
//! fallback gate is given it until ten minutes have passed and every one of those workers has
//! restarted ([`AssignmentsFile::reserved_ports`]). The launcher ignores it.
//!
//! `direct` is there only for a route some worker uses with `on_down: direct`. `state_root` is
//! where the routes keep their daemons' state and LocalAPI sockets, which the launcher masks in
//! every routed worker's namespace; a file without it is not an assignments file. An assignment
//! with an `error` cannot be followed, and the launcher refuses that worker.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{WhenDown, problem};
use crate::egress::config::EgressConfig;

pub const FILE_NAME: &str = "egress-assignments.json";

/// Names the file in place of `<state dir>/egress-assignments.json`, for the worker and the
/// launcher alike.
pub const PATH_ENV: &str = "III_TAILSCALE_EGRESS_ASSIGNMENTS";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AssignmentsFile {
    /// Unix seconds when the worker wrote the file.
    pub written_at: u64,
    /// Where the routes keep their state, LocalAPI sockets included: masked in every routed
    /// worker's namespace.
    pub state_root: PathBuf,
    pub routes: BTreeMap<String, FileRoute>,
    pub assignments: BTreeMap<String, FileAssignment>,
    /// Gate ports an earlier file gave a route and this one does not; see the module's notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired_ports: Vec<RetiredPort>,
}

/// A gate port taken from a route while launchers started from an earlier file may still use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetiredPort {
    pub port: u16,
    /// The route the earlier file gave it to.
    pub route: String,
    /// Unix seconds when it was retired.
    pub since: u64,
    /// The workers assigned to that route then: the port stays retired until each has restarted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workers: Vec<String>,
}

/// How long a retired port is kept from other routes at the least, in seconds.
pub const RETIRE_SECONDS: u64 = 600;

impl RetiredPort {
    /// Whether it is still kept from other routes at `now`, with `pending` the workers whose
    /// restart has not happened yet.
    pub fn active(&self, now: u64, pending: &[String]) -> bool {
        now.saturating_sub(self.since) < RETIRE_SECONDS
            || self.workers.iter().any(|w| pending.contains(w))
    }
}

/// A worker's assignment as the launcher follows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileAssignment {
    pub route: String,
    #[serde(default)]
    pub on_down: WhenDown,
    /// Destinations its proxy front dials straight from the host, each `host:port`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_direct: Vec<String>,
    /// Why it cannot be followed; the launcher refuses the worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// How an assigned worker leaves: its route, the gate ports it uses, its direct allowances.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayOut {
    pub route: String,
    pub on_down: WhenDown,
    pub ports: Ports,
    pub allow_direct: Vec<String>,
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
    /// What the settings say, with `written_at` 0 and the routes' state under `state_root`.
    pub fn from_settings(config: &EgressConfig, state_root: PathBuf) -> Self {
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
        let assignments = config
            .assignments
            .iter()
            .map(|(worker, a)| {
                let entry = FileAssignment {
                    route: a.route.clone(),
                    on_down: a.on_down,
                    allow_direct: a.allow_direct.clone(),
                    error: problem(config, worker, a),
                };
                (worker.clone(), entry)
            })
            .collect();
        Self {
            written_at: 0,
            state_root,
            routes,
            assignments,
            retired_ports: Vec::new(),
        }
    }

    /// Every gate port the file gives a route (its own gates, and its fallback gates when they
    /// are written), with the route.
    pub fn ports(&self) -> Vec<(u16, &str)> {
        let mut ports = Vec::new();
        for (name, route) in &self.routes {
            let fallback = route.direct.map(|d| [d.socks5_port, d.http_port]);
            for port in [route.socks5_port, route.http_port]
                .into_iter()
                .chain(fallback.into_iter().flatten())
                .filter(|p| *p != 0)
            {
                ports.push((port, name.as_str()));
            }
        }
        ports
    }

    /// The retired ports to write into `self`, the file replacing `before`: those of `before`
    /// still active, and every port `before` gave a route that `self` no longer gives it, retired
    /// at `now` with the workers `before` assigned to that route. A port given back to its own
    /// route is no longer retired.
    pub fn retire_from(
        &self,
        before: &AssignmentsFile,
        now: u64,
        pending: &[String],
    ) -> Vec<RetiredPort> {
        let kept = self.ports();
        let holds = |port: u16, route: &str| kept.iter().any(|(p, r)| *p == port && *r == route);
        let mut retired: Vec<RetiredPort> = before
            .retired_ports
            .iter()
            .filter(|r| r.active(now, pending) && !holds(r.port, &r.route))
            .cloned()
            .collect();
        for (port, route) in before.ports() {
            if holds(port, route) || retired.iter().any(|r| r.port == port && r.route == route) {
                continue;
            }
            let workers = before
                .assignments
                .iter()
                .filter(|(_, a)| a.route == route)
                .map(|(worker, _)| worker.clone())
                .collect();
            retired.push(RetiredPort {
                port,
                route: route.to_string(),
                since: now,
                workers,
            });
        }
        retired.sort_by_key(|r| r.port);
        retired
    }

    /// The ports no route but `route` may be given now: every port the file gives another route,
    /// and every retired port of another route still active at `now`.
    pub fn reserved_ports(&self, route: &str, now: u64, pending: &[String]) -> BTreeSet<u16> {
        self.ports()
            .into_iter()
            .filter(|(_, r)| *r != route)
            .map(|(port, _)| port)
            .chain(
                self.retired_ports
                    .iter()
                    .filter(|r| r.route != route && r.active(now, pending))
                    .map(|r| r.port),
            )
            .collect()
    }

    /// How `worker` leaves. `None` when it has no assignment; `Err` when its assignment cannot
    /// be followed, saying why.
    pub fn way_out(&self, worker: &str) -> Option<Result<WayOut, String>> {
        let assignment = self.assignments.get(worker)?;
        let refuse = |why: String| Some(Err(format!("{why}; refusing to start {worker} unrouted")));
        if let Some(error) = &assignment.error {
            return refuse(error.clone());
        }
        let Some(route) = self.routes.get(&assignment.route) else {
            return refuse(format!(
                "egress route `{}` does not exist",
                assignment.route
            ));
        };
        let ports = match assignment.on_down {
            WhenDown::Fail => Ports {
                socks5_port: route.socks5_port,
                http_port: route.http_port,
            },
            WhenDown::Direct => match route.direct {
                Some(ports) => ports,
                None => {
                    return refuse(format!(
                        "egress route `{}` has no fallback gates for on_down `direct`",
                        assignment.route
                    ));
                }
            },
        };
        if ports.socks5_port == 0 || ports.http_port == 0 {
            return refuse(format!(
                "egress route `{}` has no HTTP proxy port",
                assignment.route
            ));
        }
        Some(Ok(WayOut {
            route: assignment.route.clone(),
            on_down: assignment.on_down,
            ports,
            allow_direct: assignment.allow_direct.clone(),
        }))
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
                // The way out it is started with: a route's fallback gates appearing moves no
                // worker that does not use them; a moved state root moves every routed worker.
                let way = |file: &AssignmentsFile| {
                    let way = file.way_out(worker);
                    let routed = matches!(way, Some(Ok(_)));
                    (way, routed.then(|| file.state_root.clone()))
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
    write_private_json(path, file)
}

/// Writes `value` as JSON at `path` in one step, readable by this user only.
pub fn write_private_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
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
        let mut text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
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
    use crate::egress::assignments::Assignment;
    use crate::egress::config::RouteConfig;

    fn settings() -> EgressConfig {
        let mut config = EgressConfig::default();
        config.routes.insert(
            "home".into(),
            RouteConfig {
                exit_nodes: vec!["exit-1".into()],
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
            allow_direct: Vec::new(),
        };
        config
            .assignments
            .insert("scraper".into(), assign(WhenDown::Direct));
        config
            .assignments
            .insert("mailer".into(), assign(WhenDown::Fail));
        config
    }

    fn from(config: &EgressConfig) -> AssignmentsFile {
        AssignmentsFile::from_settings(config, PathBuf::from("/state"))
    }

    #[test]
    fn a_worker_gets_its_routes_ports_or_its_fallback_gates() {
        let file = from(&settings());
        let ports = file.way_out("mailer").unwrap().unwrap().ports;
        assert_eq!((ports.socks5_port, ports.http_port), (1055, 1056));
        let ports = file.way_out("scraper").unwrap().unwrap().ports;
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
    fn a_dangling_assignment_is_written_with_its_error() {
        let mut config = settings();
        config.routes.clear();
        let file = from(&config);
        let text = serde_json::to_value(&file).unwrap();
        assert_eq!(
            text["assignments"]["mailer"]["error"],
            "egress.assignments.mailer: egress route `home` does not exist"
        );
        assert_eq!(text["state_root"], "/state");
        let error = file.way_out("mailer").unwrap().unwrap_err();
        assert!(
            error.ends_with("refusing to start mailer unrouted"),
            "{error}"
        );
        // A file from before the state root was written into it is not an assignments file.
        let mut old = text.clone();
        old.as_object_mut().unwrap().remove("state_root");
        assert!(serde_json::from_value::<AssignmentsFile>(old).is_err());
    }

    #[test]
    fn fallback_ports_are_written_only_for_a_route_used_with_direct() {
        let mut config = settings();
        config.assignments.remove("scraper");
        let file = from(&config);
        assert_eq!(file.routes["home"].direct, None);
        let text = serde_json::to_value(&file).unwrap();
        assert!(text["routes"]["home"].get("direct").is_none());
    }

    #[test]
    fn changes_name_each_worker_whose_way_out_moved() {
        let before = from(&settings());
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
                allow_direct: Vec::new(),
            },
        );
        config.assignments.get_mut("scraper").unwrap().on_down = WhenDown::Fail;
        let after = from(&config);
        assert_eq!(
            after.changed_workers(Some(&before)),
            vec!["fetcher", "mailer", "scraper"]
        );
        // A route's port moved: every worker on it.
        config.routes.get_mut("home").unwrap().http_port = 1059;
        let moved = from(&config);
        assert_eq!(
            moved.changed_workers(Some(&after)),
            vec!["fetcher", "scraper"]
        );
        assert!(moved.changed_workers(Some(&moved)).is_empty());
        // A direct allowance changed: that worker.
        config.assignments.get_mut("scraper").unwrap().allow_direct = vec!["10.0.0.5:22".into()];
        let allowed = from(&config);
        assert_eq!(allowed.changed_workers(Some(&moved)), vec!["scraper"]);
    }

    #[test]
    fn a_port_a_route_lets_go_of_stays_retired_until_its_workers_restarted_and_ten_minutes_passed()
    {
        let before = from(&settings());
        let mut config = settings();
        config.routes.get_mut("home").unwrap().socks5_port = 1060;
        let after = from(&config);
        let retired = after.retire_from(&before, 1_000, &[]);
        assert_eq!(
            retired,
            vec![RetiredPort {
                port: 1055,
                route: "home".into(),
                since: 1_000,
                workers: vec!["mailer".into(), "scraper".into()],
            }]
        );
        let mut after = after;
        after.retired_ports = retired;
        // Kept from every other route, not from its own.
        let reserved = after.reserved_ports("away", 1_000, &[]);
        assert!(
            reserved.contains(&1055) && reserved.contains(&1060),
            "{reserved:?}"
        );
        assert!(!after.reserved_ports("home", 1_000, &[]).contains(&1055));
        // Ten minutes on, with a worker still waiting for its restart: still retired.
        let later = 1_000 + RETIRE_SECONDS;
        assert!(
            after
                .reserved_ports("away", later, &["scraper".into()])
                .contains(&1055)
        );
        // Ten minutes on and every worker restarted: free.
        assert!(!after.reserved_ports("away", later, &[]).contains(&1055));
        // A later file carries what is still active and drops what is not.
        let next = after.clone();
        assert_eq!(next.retire_from(&after, 1_100, &[]).len(), 1);
        assert!(next.retire_from(&after, later, &[]).is_empty());
        // Given back to its route: no longer retired (and the port it moved to is, in turn).
        let back = from(&settings());
        let ports: Vec<u16> = back
            .retire_from(&after, 1_100, &[])
            .iter()
            .map(|r| r.port)
            .collect();
        assert_eq!(ports, [1060]);
        // Written only while there is something retired.
        let text = serde_json::to_value(&back).unwrap();
        assert!(text.get("retired_ports").is_none());
    }

    #[test]
    fn the_file_is_written_whole_and_private() {
        let dir = std::env::temp_dir().join(format!("ts-assign-file-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let mut file = from(&settings());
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
