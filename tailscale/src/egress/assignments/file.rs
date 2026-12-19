//! `egress-assignments.json`: what the launcher needs to start a worker, written by the worker
//! whenever its settings load or change (always, even with no assignment), read by
//! `tailscale egress-run --assignments <file>`.
//!
//! ```json
//! {
//!   "written_at": 1765432100,
//!   "state_root": "/srv/iii/data/tailscale-egress",
//!   "state_root_id": { "dev": 2049, "ino": 1310722 },
//!   "routes": {
//!     "home": { "socks5_port": 1055, "http_port": 1056,
//!               "direct": { "socks5_port": 1057, "http_port": 1058 } }
//!   },
//!   "assignments": {
//!     "scraper": { "route": "home", "on_down": "direct", "allow_direct": ["db.internal:5432"] },
//!     "mailer": { "route": "gone", "on_down": "fail",
//!                 "error": "egress.assignments.mailer: egress route `gone` does not exist",
//!                 "error_kind": "no_such_route" }
//!   }
//! }
//! ```
//!
//! `retired_ports` (left out while empty) lists the gate ports an earlier file gave a route in a
//! role (`socks5`, `http`, `direct_socks5`, `direct_http`) and this one no longer does, each with
//! when it was retired and the workers that used it: a launcher started from the earlier file
//! may still relay to it, so it goes to no other route or role until it is free
//! ([`super::retired`]). `previous_unknown_since` (left out while unset) says when the file this
//! one replaced could not be read. The launcher ignores both.
//!
//! `direct` is there only for a route some worker uses with `on_down: direct`. `state_root` is
//! where the routes keep their daemons' state and LocalAPI sockets, which the launcher masks in
//! every routed worker's namespace; a file without it is not an assignments file.
//! `state_root_id` is that folder's device and inode as the worker found it: when the folder
//! there now is another, or the file does not say, the launcher of a routed worker waits for a
//! file that does, as for a missing file, and a change of it restarts every routed worker. An
//! assignment with an `error` cannot be followed, and the launcher refuses that worker;
//! `error_kind` says which rule it breaks ([`ProblemKind`]), so a launcher started with
//! `--unrouted` tells a worker listed in `egress.unroutable` (which it starts) from every other
//! (which it refuses) without reading the message.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use super::retired::RetiredPort;
use super::{ProblemKind, WhenDown, diagnose};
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
    /// The device and inode of `state_root` when the worker wrote the file; the launcher
    /// refuses a routed worker when the folder there now is another. Left out by a worker
    /// before it was recorded, which the launcher refuses for a routed worker too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_root_id: Option<FileId>,
    pub routes: BTreeMap<String, FileRoute>,
    pub assignments: BTreeMap<String, FileAssignment>,
    /// Gate ports an earlier file gave a route and this one does not; see the module's notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired_ports: Vec<RetiredPort>,
    /// Unix seconds when the file this one replaced could not be read: for ten minutes after,
    /// no port is handed out, since which ports launchers may still use is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_unknown_since: Option<u64>,
}

/// A file's device and inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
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
    /// Which rule `error` says it breaks. Left out with no `error`, and by a worker from before
    /// it was written, whose errors an `--unrouted` launcher refuses all alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<ProblemKind>,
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
                let problem = diagnose(config, worker, a);
                let entry = FileAssignment {
                    route: a.route.clone(),
                    on_down: a.on_down,
                    allow_direct: a.allow_direct.clone(),
                    error_kind: problem.as_ref().map(|p| p.kind),
                    error: problem.map(|p| p.message),
                };
                (worker.clone(), entry)
            })
            .collect();
        Self {
            written_at: 0,
            state_root,
            state_root_id: None,
            routes,
            assignments,
            retired_ports: Vec::new(),
            previous_unknown_since: None,
        }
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

    /// Whether `worker`'s assignment cannot be followed because it is listed in
    /// `egress.unroutable`: the one assignment a launcher started with `--unrouted` starts.
    pub fn listed_unroutable(&self, worker: &str) -> bool {
        self.assignments
            .get(worker)
            .is_some_and(|a| a.error.is_some() && a.error_kind == Some(ProblemKind::Unroutable))
    }

    /// The workers whose way out differs between `before` and `self`: assigned, unassigned,
    /// moved to another route or `on_down`, whose route's ports changed, whose error's kind
    /// changed (an `--unrouted` launcher starts only `unroutable`), or, for a routed one, whose
    /// routes' state folder moved or is recorded as another (`state_root_id`), since its launcher
    /// waits for a file that records the folder it finds.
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
                // worker that does not use them; a moved or newly recorded state root moves
                // every routed worker; and a kind written beside an error (one an older worker
                // left out) changes what an `--unrouted` launcher does with it.
                let way = |file: &AssignmentsFile| {
                    let way = file.way_out(worker);
                    let routed = matches!(way, Some(Ok(_)));
                    let kind = file.assignments.get(*worker).and_then(|a| a.error_kind);
                    (
                        way,
                        kind,
                        routed.then(|| (file.state_root.clone(), file.state_root_id)),
                    )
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
    parse(path, &text).map(Some)
}

/// The assignments file `text`, read from `path`.
pub fn parse(path: &Path, text: &str) -> Result<AssignmentsFile, String> {
    serde_json::from_str(text)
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
        assert_eq!(text["assignments"]["mailer"]["error_kind"], "no_such_route");
        assert!(!file.listed_unroutable("mailer"));
        config
            .unroutable
            .insert("mailer".into(), "serves loopback".into());
        let listed = from(&config);
        assert!(listed.listed_unroutable("mailer"));
        assert_eq!(
            serde_json::to_value(&listed).unwrap()["assignments"]["mailer"]["error_kind"],
            "unroutable"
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
        // The state folder recorded for the first time, or as another: every routed worker.
        let mut recorded = allowed.clone();
        recorded.state_root_id = Some(FileId { dev: 1, ino: 2 });
        assert_eq!(
            recorded.changed_workers(Some(&allowed)),
            vec!["fetcher", "scraper"]
        );
        let mut another = recorded.clone();
        another.state_root_id = Some(FileId { dev: 3, ino: 2 });
        assert_eq!(
            another.changed_workers(Some(&recorded)),
            vec!["fetcher", "scraper"]
        );
        // An error the same but for its kind, as an older worker wrote it without one.
        config
            .unroutable
            .insert("scraper".into(), "serves loopback".into());
        let kinded = from(&config);
        let mut unkinded = kinded.clone();
        unkinded.assignments.get_mut("scraper").unwrap().error_kind = None;
        assert_eq!(kinded.changed_workers(Some(&unkinded)), vec!["scraper"]);
    }

    #[test]
    fn a_kind_from_a_newer_worker_is_read_as_unknown() {
        let file: AssignmentsFile = serde_json::from_value(serde_json::json!({
            "written_at": 1,
            "state_root": "/state",
            "routes": {},
            "assignments": {
                "cache": { "route": "home", "error": "from later", "error_kind": "from_a_later_worker" }
            }
        }))
        .unwrap();
        assert_eq!(
            file.assignments["cache"].error_kind,
            Some(ProblemKind::Unknown)
        );
        assert!(!file.listed_unroutable("cache"));
        assert!(file.way_out("cache").unwrap().is_err());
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
